#include "ConvertPage.hpp"

#include <QApplication>
#include <QButtonGroup>
#include <QCheckBox>
#include <QClipboard>
#include <QComboBox>
#include <QDir>
#include <QFile>
#include <QFileDialog>
#include <QGridLayout>
#include <QInputDialog>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QScrollArea>
#include <QSplitter>
#include <QVBoxLayout>

#include "Library.hpp"
#include "Theme.hpp"
#include "Widgets.hpp"

using selection::File;

namespace {

constexpr int kRecent = 10;

QString shown(const QString& path) {
    const QString home = QDir::homePath();
    if (path == home) return "~";
    return path.startsWith(home + '/') ? "~" + path.mid(home.size()) : QDir::toNativeSeparators(path);
}

QString plural(qsizetype n, const char* one, const char* many) { return QString("%1 %2").arg(n).arg(QLatin1String(n == 1 ? one : many)); }

}  // namespace

// ── The four panels ───────────────────────────────────────────────────────

ConvertPage::ConvertPage(QWidget* parent) : QWidget(parent) {
    setObjectName("central");
    setAttribute(Qt::WA_StyledBackground);

    columns_ = new QSplitter(Qt::Horizontal);
    columns_->setHandleWidth(12);
    columns_->setChildrenCollapsible(false);
    columns_->addWidget(sourcePanel());
    columns_->addWidget(converterPanel());
    columns_->addWidget(targetPanel());
    columns_->setStretchFactor(0, 1);
    columns_->setStretchFactor(1, 0);
    columns_->setStretchFactor(2, 1);
    columns_->setSizes({460, 330, 420});

    rows_ = new QSplitter(Qt::Vertical);
    rows_->setHandleWidth(10);
    rows_->setChildrenCollapsible(false);
    rows_->addWidget(columns_);
    rows_->addWidget(planPanel());
    rows_->setStretchFactor(0, 1);
    rows_->setStretchFactor(1, 0);
    rows_->setSizes({640, 118});

    auto* all = new QVBoxLayout(this);
    all->setContentsMargins(14, 10, 14, 10);
    all->addWidget(rows_);

    typing_.setSingleShot(true);
    typing_.setInterval(250);
    connect(&typing_, &QTimer::timeout, this, &ConvertPage::plan);
    connect(source_, &FileTree::chosenChanged, this, &ConvertPage::look);
    connect(source_, &FileTree::filesChanged, this, &ConvertPage::showCounts);
    connect(target_, &FileTree::filesChanged, this, [this] {
        showCounts();
        // A file that came or went there changes what is new; not the files just written.
        if (ready_) plan();
    });
    look();
}

// A location: Folder or Floppy image, the recent folders, and a button to choose another.
QWidget* ConvertPage::location(Side& side, const QString& what) {
    auto* w = new QWidget;
    auto* h = new QHBoxLayout(w);
    h->setContentsMargins(0, 0, 0, 0);
    h->setSpacing(6);
    auto* kind = new QHBoxLayout;
    kind->setSpacing(0);
    QPushButton* folder = button("Folder", "left");
    QPushButton* floppy = button("Floppy image", "right");
    folder->setCheckable(true);
    folder->setChecked(true);
    folder->setAutoExclusive(true);
    if (&side == &from_) folder->setProperty("side", "source");
    floppy->setEnabled(false);
    floppy->setToolTip("Floppy images are not built yet");
    for (QPushButton* b : {folder, floppy}) {
        QFont f = theme::body(12, QFont::DemiBold);
        b->setFont(f);
        kind->addWidget(b);
    }
    h->addLayout(kind);
    side.folders = new QComboBox;
    side.folders->setAccessibleName(what + " folder");
    side.folders->setFont(theme::mono(12));
    side.folders->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
    side.folders->setMinimumWidth(90);
    h->addWidget(side.folders, 1);
    QPushButton* browse = button("…");
    browse->setAccessibleName("Choose the " + what.toLower() + " folder");
    browse->setToolTip(browse->accessibleName());
    browse->setFixedWidth(34);
    h->addWidget(browse);
    const bool isSource = &side == &from_;
    connect(browse, &QPushButton::clicked, this, isSource ? &ConvertPage::chooseSource : &ConvertPage::chooseTarget);
    connect(side.folders, &QComboBox::activated, this, [this, isSource](int i) {
        Side& s = isSource ? from_ : to_;
        setFolder(s, s.folders->itemData(i).toString());
    });
    return w;
}

Panel* ConvertPage::sourcePanel() {
    auto* p = new Panel("Source");
    p->setMinimumWidth(330);
    auto* v = new QVBoxLayout(p);
    v->setContentsMargins(10, 12, 10, 8);
    v->setSpacing(8);
    v->addWidget(location(from_, "Source"));
    source_ = from_.tree = new FileTree(FileTree::Source);
    v->addWidget(source_, 1);
    auto* foot = new QHBoxLayout;
    from_.count = label("small", theme::body(12));
    QLabel* rule = label("small", theme::body(12));
    rule->setText("Read by their content");
    rule->setWordWrap(false);
    foot->addWidget(from_.count, 1);
    foot->addWidget(rule);
    v->addLayout(foot);
    return p;
}

Panel* ConvertPage::converterPanel() {
    auto* p = new Panel("Converter");
    p->setMinimumWidth(310);
    p->setMaximumWidth(420);
    QPushButton* sw = button("⇄ Swap");
    sw->setStyleSheet("min-height: 20px; padding: 0 8px;");
    sw->setToolTip("Swap source and target");
    connect(sw, &QPushButton::clicked, this, &ConvertPage::swap);
    p->setCorner(sw);

    auto* v = new QVBoxLayout(p);
    v->setContentsMargins(10, 14, 10, 10);
    v->setSpacing(8);

    auto* formats = new QHBoxLayout;
    formats->setSpacing(6);
    formatFrom_ = label("pill", theme::body(12, QFont::DemiBold));
    formatTo_ = label("pill", theme::body(12, QFont::DemiBold));
    for (QLabel* l : {formatFrom_, formatTo_}) {
        l->setAlignment(Qt::AlignCenter);
        l->setFixedHeight(42);   // always two lines: "PC-1360 machine code, CE-140F header"
        l->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
    }
    auto* arrow = new QLabel("→");
    formats->addWidget(formatFrom_, 1);
    formats->addWidget(arrow);
    formats->addWidget(formatTo_, 1);
    v->addLayout(formats);

    // The cards scroll, so that nothing below them moves.
    auto* area = new QScrollArea;
    area->setObjectName("offers");
    area->setFrameShape(QFrame::NoFrame);
    area->setWidgetResizable(true);
    area->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    area->setMinimumHeight(92);
    area->setFocusPolicy(Qt::NoFocus);
    auto* list = new QWidget;
    list->setAccessibleName("Conversion");
    auto* lv = new QVBoxLayout(list);
    lv->setContentsMargins(0, 0, 0, 0);
    lv->setSpacing(4);
    cards_ = new QVBoxLayout;
    cards_->setSpacing(4);
    lv->addLayout(cards_);
    note_ = label("small", theme::body(12));
    lv->addWidget(note_);
    lv->addStretch(1);
    area->setWidget(list);
    v->addWidget(area, 1);
    cardGroup_ = new QButtonGroup(this);
    connect(cardGroup_, &QButtonGroup::buttonToggled, this, [this](QAbstractButton* b, bool on) {
        if (!on) return;
        conversion_ = b->property("conversion").toString();
        showAddresses();
        plan();
    });

    auto* machine = new Panel("Pocket computer", Panel::Nested);
    machineState_ = new QLabel;
    machineState_->setFont(theme::body(11));
    machineState_->setObjectName("state");
    machine->setCorner(machineState_);
    auto* m = new QVBoxLayout(machine);
    m->setContentsMargins(8, 10, 8, 8);
    m->setSpacing(6);
    plates_ = new Faceplates;
    m->addWidget(plates_);
    auto* pick = new QHBoxLayout;
    machine_ = new QComboBox;
    machine_->setAccessibleName("Pocket computer");
    pick->addWidget(machine_, 1);
    m->addLayout(pick);
    machineWhy_ = label("small", theme::body(12));
    machineWhy_->setMinimumHeight(32);
    machineWhy_->setAlignment(Qt::AlignTop | Qt::AlignLeft);
    m->addWidget(machineWhy_);
    v->addWidget(machine);
    connect(machine_, &QComboBox::activated, this, [this](int i) {
        chosenMachine_ = machine_->itemData(i).toString();
        look();
    });

    auto* grid = new QGridLayout;
    grid->setHorizontalSpacing(8);
    grid->setVerticalSpacing(6);
    load_ = new QLineEdit;
    run_ = new QLineEdit;
    int row = 0;
    for (const auto& [field, name] : {std::pair{load_, "&Load address"}, std::pair{run_, "&Run address"}}) {
        auto* l = new QLabel(name);
        l->setBuddy(field);
        field->setFont(theme::mono(13));
        field->setMaxLength(10);
        grid->addWidget(l, row, 0);
        grid->addWidget(field, row++, 1);
        field->setMinimumHeight(field->sizeHint().height());   // the same without its frame
        connect(field, &QLineEdit::textEdited, this, [this] {
            typedLoad_ = load_->text();
            typedRun_ = run_->text();
            ready_ = false;
            showButton();
            typing_.start();
        });
    }
    grid->setColumnMinimumWidth(0, 90);
    addressNote_ = label("small", theme::body(12));
    addressNote_->setMinimumHeight(32);
    addressNote_->setAlignment(Qt::AlignTop | Qt::AlignLeft);
    grid->addWidget(addressNote_, row, 0, 1, 2);
    v->addLayout(grid);

    replace_ = new QCheckBox("Replace existing files");
    connect(replace_, &QCheckBox::toggled, this, &ConvertPage::plan);
    v->addWidget(replace_);
    go_ = button("Convert", "primary");
    connect(go_, &QPushButton::clicked, this, &ConvertPage::convert);
    v->addWidget(go_);
    return p;
}

Panel* ConvertPage::targetPanel() {
    auto* p = new Panel("Target", Panel::Target);
    p->setMinimumWidth(330);
    auto* v = new QVBoxLayout(p);
    v->setContentsMargins(10, 12, 10, 8);
    v->setSpacing(8);
    v->addWidget(location(to_, "Target"));
    auto* host = new QCheckBox("Host drive rules");
    host->setEnabled(false);
    host->setToolTip("Host drives are not built yet");
    v->addWidget(host);
    QLabel* form = label("lcd", theme::mono(12));
    form->setText("Your computer’s form: listings and text in UTF-8 with your line ends, programs with their header.");
    v->addWidget(form);
    target_ = to_.tree = new FileTree(FileTree::Target);
    v->addWidget(target_, 1);
    to_.count = label("small", theme::body(12));
    v->addWidget(to_.count);
    return p;
}

Panel* ConvertPage::planPanel() {
    plan_ = new Panel("What will happen");
    auto* v = new QVBoxLayout(plan_);
    v->setContentsMargins(10, 12, 10, 10);
    v->setSpacing(8);
    lcd_ = new QPlainTextEdit;
    lcd_->setObjectName("lcd");
    lcd_->setAccessibleName("What will happen");
    lcd_->setReadOnly(true);
    lcd_->setTabChangesFocus(true);
    lcd_->setFont(theme::mono(12));
    lcd_->setLineWrapMode(QPlainTextEdit::NoWrap);
    lcd_->setMinimumHeight(50);
    v->addWidget(lcd_, 1);
    auto* h = new QHBoxLayout;
    auto* same = new QLabel("Same as");
    command_ = new QLineEdit;
    command_->setAccessibleName("The same as a command of sde");
    command_->setReadOnly(true);
    command_->setFont(theme::mono(12));
    copy_ = button("Copy");
    copy_->setToolTip("Copy the command");
    connect(copy_, &QPushButton::clicked, this, &ConvertPage::copyCommand);
    h->addWidget(same);
    h->addWidget(command_, 1);
    h->addWidget(copy_);
    v->addLayout(h);
    return plan_;
}

// ── Folders ───────────────────────────────────────────────────────────────

void ConvertPage::setFolder(Side& side, const QString& folder) {
    const QString path = QDir::cleanPath(folder);
    const int at = side.folders->findData(path);
    if (at >= 0) side.folders->removeItem(at);
    side.folders->insertItem(0, shown(path), path);
    side.folders->setItemData(0, path, Qt::ToolTipRole);
    while (side.folders->count() > kRecent) side.folders->removeItem(side.folders->count() - 1);
    side.folders->setCurrentIndex(0);
    side.folders->setToolTip(path);
    side.tree->setFolder(path);
    showCounts();
    if (&side == &to_) plan();
}

void ConvertPage::setSource(const QString& folder) { setFolder(from_, folder); }
void ConvertPage::setTarget(const QString& folder) { setFolder(to_, folder); }

void ConvertPage::chooseSource() {
    const QString d = QFileDialog::getExistingDirectory(this, "Source folder", source_->folder());
    if (!d.isEmpty()) setSource(d);
}

void ConvertPage::chooseTarget() {
    const QString d = QFileDialog::getExistingDirectory(this, "Target folder", target_->folder());
    if (!d.isEmpty()) setTarget(d);
}

void ConvertPage::swap() {
    if (running_.busy()) return;
    const QString a = source_->folder(), b = target_->folder();
    setSource(b);
    setTarget(a);
}

void ConvertPage::restore(const QSettings& s) {
    for (Side* side : {&from_, &to_}) {
        QStringList recent = s.value(side == &from_ ? "convert/source" : "convert/target").toStringList();
        recent.removeIf([](const QString& d) { return !QDir(d).exists(); });
        if (recent.isEmpty()) recent.append(QDir::homePath());
        for (qsizetype i = recent.size() - 1; i > 0; --i) side->folders->insertItem(0, shown(recent[i]), recent[i]);
        setFolder(*side, recent.first());
    }
    columns_->restoreState(s.value("convert/columns").toByteArray());
    rows_->restoreState(s.value("convert/rows").toByteArray());
}

void ConvertPage::save(QSettings& s) const {
    for (const Side* side : {&from_, &to_}) {
        QStringList recent;
        for (int i = 0; i < side->folders->count(); ++i) recent.append(side->folders->itemData(i).toString());
        s.setValue(side == &from_ ? "convert/source" : "convert/target", recent);
    }
    s.setValue("convert/columns", columns_->saveState());
    s.setValue("convert/rows", rows_->saveState());
}

// A message without the folders, which the lists show.
QString ConvertPage::brief(QString text) const {
    for (const FileTree* t : {source_, target_})
        if (!t->folder().isEmpty()) text.remove(t->folder() + '/');
    return text;
}

// ── From the selection to the preview ─────────────────────────────────────

void ConvertPage::look() {
    ready_ = false;
    planning_.cancel();
    typing_.stop();
    showCounts();
    QList<File> files;
    for (const FileRow& r : source_->chosen()) files.append({r.name, r.path, {}});
    if (files.isEmpty()) {
        looking_.cancel();
        files_.clear();
        computers_ = {};
        showChoices();
        return;
    }
    emit status(QString("Looking at %1…").arg(plural(files.size(), "file", "files")));
    showButton();
    looking_.start([this, files, chosen = chosenMachine_](const Jobs::Task& task) mutable {
        const auto examine = [&](File& f, const QString& device) {
            QJsonObject r{{"input", f.path}};
            if (!device.isEmpty()) r["device"] = device;
            library::Log log;
            f.examined = library::examine(r, task.canceller(), &log);
            f.examined.insert("log", QJsonArray::fromStringList(log.lines));
        };
        for (File& f : files) {
            if (task.cancelled()) return;
            examine(f, {});
        }
        // Where several computers fit, what can be done depends on the one that is taken.
        const selection::Computers c = selection::computers(files, chosen);
        for (qsizetype i = 0; i < files.size(); ++i) {
            if (task.cancelled()) return;
            if (!c.wanted[i].isEmpty() && files[i].examined["device"].toString() != c.wanted[i]) examine(files[i], c.wanted[i]);
        }
        task.post([this, files, c] {
            files_ = files;
            computers_ = c;
            showChoices();
        });
    });
}

// The conversions, the pocket computer and the addresses of the files examined.
void ConvertPage::showChoices() {
    const QSignalBlocker quiet(cardGroup_);
    const bool hadFocus = cardGroup_->checkedButton() && cardGroup_->checkedButton()->hasFocus();
    for (QAbstractButton* b : cardGroup_->buttons()) {
        cardGroup_->removeButton(b);
        delete b;
    }
    const QList<selection::Offer> offers = selection::offers(files_);
    int on = 0;
    for (int i = 0; i < offers.size(); ++i)
        if (offers[i].conversion == conversion_) on = i;
    for (int i = 0; i < offers.size(); ++i) {
        const selection::Offer& o = offers[i];
        auto* card = new OfferCard(o.title, o.about, o.result);
        card->setProperty("conversion", o.conversion);
        card->setProperty("what", o.what);
        cards_->addWidget(card);
        cardGroup_->addButton(card);
        if (i == on) {
            card->setChecked(true);
            if (hadFocus) card->setFocus();
        }
    }
    if (files_.isEmpty()) {
        note_->setText("Select one or more files in the source.");
        formatFrom_->setText("—");
    } else {
        QStringList kinds, problems;
        for (const File& f : std::as_const(files_)) {
            if (!kinds.contains(f.kind())) kinds.append(f.kind());
            const QJsonValue why = f.examined["ok"].toBool() ? f.examined["problem"] : f.examined["error"];
            if (why.isObject()) problems.append(brief(library::sentence(why)) + '.');
        }
        formatFrom_->setText(kinds.size() == 1 ? kinds.first() : plural(kinds.size(), "kind", "kinds of file"));
        if (problems.size() > 2) problems = problems.mid(0, 2) + QStringList("…");
        note_->setText(!problems.isEmpty() ? problems.join(' ')
                       : kinds.size() > 1  ? "Different kinds of file: only what fits all of them is offered."
                                           : "Pick what the target file should hold.");
    }
    showMachine();
    showAddresses();
    plan();
}

void ConvertPage::showMachine() {
    QList<Faceplates::Plate> plates;
    QStringList perFile;
    for (const File& f : std::as_const(files_)) {
        const QString key = f.examined["device"].toString();
        QString name;
        for (const auto& d : f.devices())
            if (d.key == key) name = d.name;
        if (name.isEmpty()) continue;
        perFile.append(f.name + " → " + name);
        if (std::none_of(plates.begin(), plates.end(), [&](const auto& p) { return p.key == key; })) plates.append({key, name});
    }
    plates_->show(plates);
    machine_->clear();
    const bool several = plates.size() > 1;
    if (computers_.canChoose()) {
        for (const auto& d : std::as_const(computers_.choice)) machine_->addItem(d.name, d.key);
        if (!plates.isEmpty()) machine_->setCurrentIndex(machine_->findData(plates.first().key));
    } else {
        QStringList names;
        for (const auto& p : std::as_const(plates)) names.append(p.name);
        machine_->addItem(plates.isEmpty() ? "—" : (several ? "Per file: " : "") + names.join(", "));
    }
    machine_->setEnabled(computers_.canChoose());
    machine_->setToolTip(computers_.canChoose() ? "The files fit several pocket computers" : "The files decide the pocket computer");
    machineState_->setText(plates.isEmpty() ? "" : several ? "" : computers_.canChoose() ? "you can choose" : "fixed by the file");

    QString why;
    if (files_.isEmpty()) why = "Shown when files are selected.";
    else if (several) why = perFile.join(", ") + '.';
    else if (!plates.isEmpty()) {
        const File& first = files_.first();
        why = first.name + ": " + library::text(first.examined["device_why"]) + '.';
        if (!computers_.followed.isEmpty()) why = "The other files follow " + computers_.followed + '.';
    } else why = "No pocket computer is needed to copy it.";
    machineWhy_->setText(why);
    machineWhy_->setToolTip(perFile.join('\n'));
}

void ConvertPage::showAddresses() {
    addresses_ = selection::addresses(files_, conversion_);
    if (const QAbstractButton* b = cardGroup_->checkedButton())
        addresses_ = selection::addresses(files_, b->property("conversion").toString());
    const selection::Addresses& a = addresses_;
    // What was typed stays while the same file is selected.
    const QString of = a.load ? a.name + '\n' + a.loadDefault + '\n' + a.runDefault : QString();
    if (a.load && of != addressesOf_) {
        typedLoad_ = a.loadDefault;
        typedRun_ = a.runDefault;
        addressesOf_ = of;
    }
    // A field to type into, the file's own address to read, or nothing.
    const auto show = [](QLineEdit* f, bool open, const QString& typed, const QString& own) {
        const QString text = open ? typed : own;
        if (f->text() != text) f->setText(text);
        f->setEnabled(open || !own.isEmpty());
        f->setReadOnly(!open);
        f->setStyleSheet(open ? QString() : "QLineEdit { background: transparent; border: 0; }");
    };
    show(load_, a.load, typedLoad_, a.ownLoad);
    show(run_, a.run, typedRun_, a.ownRun);
    load_->setPlaceholderText(a.load ? "required, hex" : "—");
    run_->setPlaceholderText(a.run ? "none (no auto-start)" : a.ownLoad.isEmpty() ? "—" : "none");
    load_->setToolTip(a.load ? "Where the bytes load" : a.why);
    run_->setToolTip(a.run ? "Where the program starts" : a.why);
}

selection::Choice ConvertPage::choice() const {
    const QAbstractButton* b = cardGroup_->checkedButton();
    return {b ? b->property("conversion").toString() : QString(), load_->text(), run_->text()};
}

// What is wrong with the address fields.
QString ConvertPage::addressError() const {
    const auto bad = [](const QLineEdit* f) { return !f->text().trimmed().isEmpty() && !selection::parseAddress(f->text()); };
    if (addresses_.load && bad(load_)) return "The load address is not a hexadecimal number.";
    if (addresses_.run && bad(run_)) return "The run address is not a hexadecimal number.";
    if (addresses_.required && load_->text().trimmed().isEmpty()) return addresses_.name + " has no header: give its load address.";
    return {};
}

void ConvertPage::plan() {
    ready_ = false;
    typing_.stop();
    planning_.cancel();
    const selection::Addresses& a = addresses_;
    const selection::Choice ch = choice();

    // The note under the fields; a value that differs from the source's stands out (D12).
    bool overridden = false;
    const QString error = files_.isEmpty() ? QString() : addressError();
    if (!error.isEmpty()) {
        addressNote_->setText(error);
    } else if (a.fromSource) {
        const bool l = !ch.load.trimmed().isEmpty() && selection::parseAddress(ch.load) != selection::parseAddress(a.loadDefault);
        const bool r = a.run && !ch.run.trimmed().isEmpty() && selection::parseAddress(ch.run) != selection::parseAddress(a.runDefault);
        overridden = l || r;
        QString own = ".org &" + a.loadDefault;
        if (a.run && !a.runDefault.isEmpty()) own += ", .entry &" + a.runDefault;
        addressNote_->setText((overridden ? "Overrides " + a.name + " (" + own + "). Only the header changes."
                                          : "From " + a.name + ": " + own + ". Type to override.")
                              + (a.run ? "" : " " + a.why + '.'));
    } else {
        addressNote_->setText(a.why.isEmpty() && !a.load ? "" : a.load ? "Bytes without a header." + (a.run ? QString() : " " + a.why + '.') : a.why + '.');
    }
    const bool alarm = overridden || (!error.isEmpty());
    addressNote_->setStyleSheet(alarm ? "color: " + theme::colours().legend.name() : QString());

    formatTo_->setText(cardGroup_->checkedButton() ? cardGroup_->checkedButton()->property("what").toString() : "—");
    if (files_.isEmpty() || ch.conversion.isEmpty() || !error.isEmpty() || target_->folder().isEmpty()) {
        showPreview({});
        if (!error.isEmpty()) lcd_->setPlainText(error);
        return;
    }
    QList<QJsonObject> requests;
    for (qsizetype i = 0; i < files_.size(); ++i)
        requests.append(selection::request(files_[i], computers_.wanted[i], ch, a, target_->folder()));
    showButton();
    planning_.start([this, requests](const Jobs::Task& task) {
        QList<Preview> previews;
        for (const QJsonObject& r : requests) {
            if (task.cancelled()) return;
            library::Log log;
            Preview p;
            p.request = r;
            p.answer = library::plan(r, task.canceller(), &log);
            p.log = log.lines;
            previews.append(p);
        }
        task.post([this, previews] { showPreview(previews); });
    });
}

void ConvertPage::showPreview(const QList<Preview>& previews) {
    previews_ = previews;
    QList<Result> results;
    QStringList lines;
    QList<QJsonObject> accepted;
    QHash<QString, QString> claimed;   // a file to write, and which input makes it
    const QString title = cardGroup_->checkedButton() ? cardGroup_->checkedButton()->text().toLower() : QString();
    for (qsizetype i = 0; i < previews_.size(); ++i) {
        Preview& p = previews_[i];
        const File& f = files_[i];
        const QString start = f.name + ": " + f.kind();
        if (!p.answer.value("ok").toBool()) {
            p.refused = true;
            lines.append(start + " → " + title + ": refused, " + brief(library::text(p.answer.value("error"))));
            for (const QString& l : std::as_const(p.log)) lines.append("    " + brief(l));
            continue;
        }
        const QJsonArray writes = p.answer.value("writes").toArray();
        QString why;
        for (const QJsonValue& w : writes) {
            const QString name = QFileInfo(w["path"].toString()).fileName();
            // File names differ by more than case, as macOS and Windows want it.
            if (const QString by = claimed.value(name.toCaseFolded()); !by.isEmpty()) why = by + " already makes " + name;
            else if (w["replaces"].toBool() && !replace_->isChecked()) why = name + " exists";
            if (!why.isEmpty()) break;
        }
        p.refused = !why.isEmpty();
        QStringList names;
        for (const QJsonValue& w : writes) {
            Result r;
            r.name = QFileInfo(w["path"].toString()).fileName();
            r.holds = library::sentence(w["what"]);
            r.holdsCode = w["what"]["code"].toString();
            if (p.request.value("copy").toBool()) {
                r.holds = f.kind();
                r.holdsCode = f.examined["kind"]["code"].toString();
            }
            r.size = qint64(w["size"].toDouble());
            r.state = p.refused ? FileRow::Refused : w["replaces"].toBool() ? FileRow::Replaces : FileRow::New;
            if (p.refused) r.tip = "Not written: " + why + ". Turn on “Replace existing files” to replace a file that is there.";
            names.append(r.name);
            if (!p.refused) claimed.insert(r.name.toCaseFolded(), f.name);
            // A name claimed by another input is already in the list.
            if (std::none_of(results.begin(), results.end(), [&](const Result& o) { return o.name == r.name; })) results.append(r);
        }
        QString line = start;
        if (p.answer.value("device_why").isObject()) line += " → " + library::text(p.answer.value("device_why"));
        else if (f.examined["device_why"].isObject() && !p.request.value("copy").toBool()) line += " → " + library::text(f.examined["device_why"]);
        line += " → " + title + " → " + names.join(", ");
        if (p.refused) line += ": refused, " + why;
        lines.append(line);
        if (const QJsonObject rename = p.answer.value("rename").toObject(); !rename.isEmpty())
            lines.append("    " + f.name + " is renamed to " + QFileInfo(rename["to"].toString()).fileName() + " first");
        if (p.answer.value("incomplete").isObject()) lines.append("    then stops: " + brief(library::text(p.answer.value("incomplete"))));
        for (const QString& l : std::as_const(p.log)) lines.append("    " + brief(l));
        if (!p.refused) accepted.append(p.request);
    }
    // Why the conversion one expects is not offered: an assembly source's mistakes.
    for (const File& f : std::as_const(files_)) {
        if (!f.examined["problem"].isObject()) continue;
        const QJsonArray log = f.examined["log"].toArray();
        for (const QJsonValue& l : log) lines.append("    " + brief(l.toString()));
    }
    if (files_.isEmpty()) lines.append("Nothing selected: select files in the source.");
    lcd_->setPlainText(lines.join('\n'));
    const QString command = selection::command(accepted, target_->folder());
    command_->setText(command);
    command_->setCursorPosition(0);
    command_->setPlaceholderText(accepted.isEmpty() ? "" : "a plain copy needs no sde");
    copy_->setEnabled(!command.isEmpty());
    ready_ = true;
    target_->setResults(results);
    showCounts();
    showButton();
    emit status(files_.isEmpty() ? QString("Ready")
                                 : QString("%1 selected · %2 → %3").arg(files_.size()).arg(title, shown(target_->folder())));
}

void ConvertPage::showButton() {
    qsizetype n = 0;
    for (const Preview& p : std::as_const(previews_)) n += !p.refused;
    const bool copy = choice().conversion == "copy";
    const QString verb = copy ? "Copy" : "Convert";
    go_->setText(n && ready_ ? verb + ' ' + plural(n, "file", "files") + " →" : verb);
    const bool can = ready_ && n > 0 && !running_.busy();
    go_->setEnabled(can);
    emit canConvert(can);
}

void ConvertPage::showCounts() {
    from_.count->setText(QString("%1 of %2 selected").arg(source_->chosen().size()).arg(source_->fileCount()));
    qsizetype n = 0, refused = 0;
    if (ready_)
        for (const Preview& p : std::as_const(previews_))
            (p.refused ? refused : n) += p.refused ? 1 : p.answer.value("writes").toArray().size();
    QString t = plural(target_->fileCount(), "file", "files");
    if (n) t += QString(" · %1 new or replaced").arg(n);
    if (refused) t += QString(" · %1 refused").arg(refused);
    to_.count->setText(t);
}

// ── Converting ────────────────────────────────────────────────────────────

void ConvertPage::convert() {
    if (!ready_ || running_.busy()) return;
    QList<QJsonObject> requests;
    for (const Preview& p : std::as_const(previews_))
        if (!p.refused) requests.append(p.request);
    if (requests.isEmpty()) return;
    const bool replace = replace_->isChecked();
    running_.start([this, requests, replace](const Jobs::Task& task) {
        struct Outcome {
            QJsonObject plan, answer;
            QStringList log;
        };
        QList<Outcome> outcomes;
        for (const QJsonObject& r : requests) {
            if (task.cancelled()) return;
            library::Log log;
            Outcome o;
            o.plan = library::plan(r, task.canceller());
            o.answer = library::convert(r, replace, task.canceller(), &log);
            o.log = log.lines;
            outcomes.append(o);
        }
        task.post([this, outcomes] {
            QStringList lines;
            QList<Result> written;
            int failed = 0;
            for (const Outcome& o : outcomes) {
                const bool ok = o.answer.value("ok").toBool();
                if (ok)
                    for (const QJsonValue& m : o.answer.value("report").toArray()) lines.append(brief(library::text(m)));
                else {
                    lines.append("Failed: " + brief(library::text(o.answer.value("error"))));
                    ++failed;
                }
                for (const QString& l : o.log) lines.append("    " + brief(l));
                if (!ok) continue;
                for (const QJsonValue& w : o.plan.value("writes").toArray()) {
                    Result r;
                    r.name = QFileInfo(w["path"].toString()).fileName();
                    r.holds = library::sentence(w["what"]);
                    r.holdsCode = w["what"]["code"].toString();
                    r.size = qint64(w["size"].toDouble());
                    r.state = FileRow::Written;
                    written.append(r);
                }
            }
            // The report stays until something is selected or chosen: no preview over it.
            ready_ = false;
            previews_.clear();
            target_->setResults(written);
            target_->reload();
            source_->reload();
            if (!looking_.busy()) {
                lcd_->setPlainText(lines.join('\n'));
                emit status(failed ? plural(failed, "file", "files") + " failed"
                                   : plural(written.size(), "file", "files") + " written to " + shown(target_->folder()));
            }
        });
    });
    connect(&running_, &Jobs::finished, this, &ConvertPage::showButton, Qt::UniqueConnection);
    ready_ = false;
    showButton();
    emit status("Converting…");
}

void ConvertPage::copyCommand() {
    if (!command_->text().isEmpty()) QApplication::clipboard()->setText(command_->text());
}

void ConvertPage::showPlan(bool on) { plan_->setVisible(on); }

// ── Files ─────────────────────────────────────────────────────────────────

FileTree* ConvertPage::active() const { return target_->hasFocus() ? target_ : source_; }

void ConvertPage::selectAll() { source_->selectAll(); }

void ConvertPage::info() {
    const QList<FileRow> f = active()->chosen();
    if (f.size() != 1) return;
    library::Log log;
    const QJsonObject x = library::examine({{"input", f[0].path}, {"brief", true}}, nullptr, &log);
    const File file{f[0].name, f[0].path, x};
    QStringList t{f[0].path, QString(), file.kind(), FileTree::sizeText(f[0].size)};
    QStringList fits;
    for (const auto& d : file.devices()) fits.append(d.name);
    if (!fits.isEmpty()) t.append("Fits " + fits.join(", "));
    if (x["device_why"].isObject()) t.append("Converted for " + library::text(x["device_why"]));
    if (!x["load"].isNull() && x.contains("load")) t.append("Load address &" + selection::formatAddress(quint32(x["load"].toDouble())));
    if (!x["run"].isNull() && x.contains("run")) t.append("Run address &" + selection::formatAddress(quint32(x["run"].toDouble())));
    const QJsonValue problem = x["ok"].toBool() ? x["problem"] : x["error"];
    if (problem.isObject()) t.append(library::sentence(problem));
    QMessageBox box(QMessageBox::NoIcon, f[0].name, f[0].name, QMessageBox::Ok, this);
    box.setInformativeText(t.join('\n').trimmed());
    if (!log.lines.isEmpty()) box.setDetailedText(log.lines.join('\n'));
    box.exec();
}

void ConvertPage::rename() {
    FileTree* tree = active();
    const QList<FileRow> f = tree->chosen();
    if (f.size() != 1) return;
    bool ok = false;
    const QString name = QInputDialog::getText(this, "Rename", "New name of " + f[0].name, QLineEdit::Normal, f[0].name, &ok).trimmed();
    if (!ok || name.isEmpty() || name == f[0].name) return;
    const QDir dir(tree->folder());
    // Another case of the same name is the same file on macOS and Windows.
    const bool sameButCase = !name.compare(f[0].name, Qt::CaseInsensitive);
    QString why;
    if (name.contains('/') || name.contains('\\')) why = "A file name has no slashes.";
    else if (dir.exists(name) && !sameButCase) why = name + " already exists.";
    else if (!QFile::rename(f[0].path, dir.filePath(name))) why = "The system refused the name " + name + '.';
    if (!why.isEmpty()) {
        QMessageBox::warning(this, "Rename", f[0].name + " was not renamed. " + why);
        return;
    }
    tree->reload();
    tree->choose({name});
}

void ConvertPage::remove() {
    FileTree* tree = active();
    QStringList failed;
    const QList<FileRow> files = tree->chosen();
    for (const FileRow& f : files)
        if (!QFile::moveToTrash(f.path)) failed.append(f.name);
    tree->reload();
    if (!failed.isEmpty()) QMessageBox::warning(this, "Delete", "Not moved to the trash: " + failed.join(", "));
    else if (!files.isEmpty()) emit status(plural(files.size(), "file", "files") + " moved to the trash");
}
