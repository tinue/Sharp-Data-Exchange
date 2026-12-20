#include "TransferPage.hpp"

#include <QButtonGroup>
#include <QCheckBox>
#include <QClipboard>
#include <QComboBox>
#include <QDir>
#include <QDragEnterEvent>
#include <QElapsedTimer>
#include <QFileDialog>
#include <QFileInfo>
#include <QGridLayout>
#include <QGuiApplication>
#include <QLabel>
#include <QLineEdit>
#include <QLocale>
#include <QMessageBox>
#include <QMimeData>
#include <QPainter>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QScrollArea>
#include <QStackedWidget>
#include <QStyle>
#include <QTemporaryDir>
#include <QRegularExpressionValidator>
#include <QUrl>
#include <QVBoxLayout>

#include "FileTree.hpp"
#include "Library.hpp"
#include "Links.hpp"
#include "Place.hpp"
#include "Selection.hpp"
#include "Theme.hpp"
#include "Widgets.hpp"

namespace {


QString number(qint64 n) { return QLocale(QLocale::English).toString(n); }
QString bytes(qint64 n) { return number(n) + (n == 1 ? " byte" : " bytes"); }

// Text that keeps the height of `lines`, so that nothing below it moves.
QLabel* note(int lines) {
    QLabel* l = label("small", theme::body(12));
    l->setMinimumHeight(16 * lines);
    l->setAlignment(Qt::AlignTop | Qt::AlignLeft);
    return l;
}

// One line, with … in the middle when there is no room.
class Elided : public QLabel {
public:
    explicit Elided(const char* style, const QFont& font) {
        setObjectName(QLatin1String(style));
        setFont(font);
        setTextFormat(Qt::PlainText);
        setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
    }

protected:
    void paintEvent(QPaintEvent*) override {
        QPainter p(this);
        p.setPen(palette().color(isEnabled() ? QPalette::Active : QPalette::Disabled, QPalette::WindowText));
        p.drawText(rect(), Qt::AlignLeft | Qt::AlignVCenter, fontMetrics().elidedText(text(), Qt::ElideMiddle, width()));
    }
};

}  // namespace

// ── The four panels ───────────────────────────────────────────────────────

TransferPage::TransferPage(Direction direction, Links* links, QWidget* parent)
    : QWidget(parent), direction_(direction), links_(links) {
    setObjectName("central");
    setAttribute(Qt::WA_StyledBackground);
    setAcceptDrops(true);
    typing_.setSingleShot(true);
    typing_.setInterval(400);
    connect(&typing_, &QTimer::timeout, this, &TransferPage::look);

    auto* v = new QVBoxLayout(this);
    v->setContentsMargins(14, 8, 14, 8);
    v->setSpacing(6);
    auto* above = new QHBoxLayout;
    above->setSpacing(12);
    choices_ = {filePanel(), channelPanel(), computerPanel()};
    above->addWidget(choices_[0], 13);
    above->addWidget(choices_[1], 10);
    above->addWidget(choices_[2], 12);
    v->addLayout(above, 1);
    v->addWidget(transferPanel());

    connect(links_, &Links::changed, this, [this] {
        showPorts();
        if (running()) return;
        if (state_ == Idle) look();
        else showChannels();   // the outcome stays in view
    });
    showPorts();
    reset();
    look();
}

Panel* TransferPage::filePanel() {
    const bool put = direction_ == Put;
    auto* p = new Panel(put ? "File to send" : "Save to");
    p->setMinimumWidth(330);
    auto* v = new QVBoxLayout(p);
    v->setContentsMargins(10, 14, 10, 10);
    v->setSpacing(8);

    auto* h = new QHBoxLayout;
    h->setSpacing(6);
    folderBox_ = new QComboBox;
    folderBox_->setAccessibleName("Folder");
    folderBox_->setFont(theme::mono(12));
    folderBox_->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
    connect(folderBox_, &QComboBox::activated, this, [this](int i) { setFolder(folderBox_->itemData(i).toString()); });
    QPushButton* browse = button("…");
    browse->setAccessibleName("Choose the folder");
    browse->setToolTip(browse->accessibleName());
    browse->setFixedWidth(34);
    connect(browse, &QPushButton::clicked, this, &TransferPage::chooseFolder);
    h->addWidget(folderBox_, 1);
    h->addWidget(browse);
    v->addLayout(h);

    tree_ = new FileTree(put ? FileTree::Pick : FileTree::Target);
    v->addWidget(tree_, 1);
    if (put) {
        tree_->setAccessibleName("Files to send");
        connect(tree_, &FileTree::chosenChanged, this, &TransferPage::picked);
    } else {
        tree_->setAccessibleName("Files in the folder");
        tree_->setSelectionMode(QAbstractItemView::NoSelection);
        auto* n = new QHBoxLayout;
        auto* l = new QLabel("File name");
        name_ = new QLineEdit;
        name_->setAccessibleName("File name");
        name_->setFont(theme::mono(13));
        name_->setPlaceholderText("from the header, e.g. LANDER.bas");
        name_->setValidator(new QRegularExpressionValidator(QRegularExpression("[^/\\\\:]*"), name_));
        l->setBuddy(name_);
        n->addWidget(l);
        n->addWidget(name_, 1);
        v->addLayout(n);
        connect(name_, &QLineEdit::textEdited, this, [this] {
            ready_ = false;
            showArriving();
            showButtons();
            typing_.start();
        });
    }
    about_ = label("small", theme::body(12));
    about_->setWordWrap(false);
    about_->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
    v->addWidget(about_);
    return p;
}

Panel* TransferPage::channelPanel() {
    const bool put = direction_ == Put;
    auto* p = new Panel("Channel");
    p->setMinimumWidth(310);
    auto* v = new QVBoxLayout(p);
    v->setContentsMargins(10, 14, 10, 10);
    v->setSpacing(6);

    // What goes where.
    auto* ends = new QHBoxLayout;
    ends->setSpacing(6);
    from_ = label("pill", theme::body(12, QFont::DemiBold));
    to_ = label("pill", theme::body(12, QFont::DemiBold));
    for (QLabel* l : {from_, to_}) {
        l->setAlignment(Qt::AlignCenter);
        l->setWordWrap(false);
        l->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
    }
    from_->setAccessibleName("From");
    to_->setAccessibleName("To");
    QLabel* arrow = label("arrow", theme::keycap(12));
    arrow->setText(put ? "→" : "←");
    arrow->setWordWrap(false);
    ends->addWidget(from_, 1);
    ends->addWidget(arrow);
    ends->addWidget(to_, 1);
    v->addLayout(ends);

    // The links, two by two, and the settings of the one in use.
    auto* grid = new QGridLayout;
    grid->setSpacing(4);
    channelGroup_ = new QButtonGroup(this);
    settings_ = new QStackedWidget;
    settings_->setFixedHeight(38);   // the same for each channel
    int at = 0;
    for (const auto& [key, title] : {std::pair{"serial", "Serial cable"}, std::pair{"emulator", "Calc-U-1600"},
                                     std::pair{"audio", "Cassette (audio)"}, std::pair{"interface", "Disk drive X:"}}) {
        Channel c;
        c.key = key;
        c.card = new LinkCard(title);
        channelGroup_->addButton(c.card);
        grid->addWidget(c.card, at / 2, at % 2);
        ++at;
        connect(c.card, &QAbstractButton::clicked, this, [this, k = c.key] {
            link_ = k;
            // The last choice wins: another computer if this one doesn't have the link.
            if (!device_.isEmpty() && !has(links_->computer(device_), k)) device_.clear();
            look();
        });

        auto* page = new QWidget;
        auto* h = new QHBoxLayout(page);
        h->setContentsMargins(0, 4, 0, 0);
        if (c.key == "emulator") {
            socket_ = new Elided("small", theme::body(12));
            h->addWidget(socket_, 1);
        } else {
            const QString what = c.key == "serial" ? "Port" : c.key == "interface" ? "Interface" : put ? "Output" : "Input";
            c.port = new QComboBox;
            c.port->setAccessibleName(what);
            c.port->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
            if (c.key == "audio") {   // a serial port's name needs the room
                auto* l = new QLabel(what);
                l->setBuddy(c.port);
                h->addWidget(l);
            }
            h->addWidget(c.port, 1);
            connect(c.port, &QComboBox::activated, this, [this, k = c.key](int i) {
                if (i > 0) link_ = k;   // a port belongs to its channel
                look();
            });
            if (c.key == "serial") {
                flowBox_ = new QCheckBox("RTS/CTS");
                h->addWidget(flowBox_);
                connect(flowBox_, &QCheckBox::clicked, this, [this](bool on) {
                    flow_ = on;
                    look();
                });
            }
        }
        settings_->addWidget(page);
        channels_.append(c);
    }
    v->addLayout(grid);
    v->addWidget(settings_);

    // The form.
    QLabel* title = label("step", theme::heading(11));
    title->setText(put ? "Send as" : "Write as");
    v->addWidget(title);
    formGroup_ = new QButtonGroup(this);
    forms_ = new QVBoxLayout;
    forms_->setSpacing(4);
    v->addLayout(forms_);

    addresses_ = new QWidget;
    auto* g = new QGridLayout(addresses_);
    g->setContentsMargins(0, 2, 0, 0);
    g->setHorizontalSpacing(8);
    g->setVerticalSpacing(4);
    int row = 0;
    for (const auto& [field, name] : {std::pair{&loadField_, "Load address"}, std::pair{&runField_, "Run address"}}) {
        auto* l = new QLabel(name);
        *field = new QLineEdit;
        (*field)->setAccessibleName(name);
        (*field)->setFont(theme::mono(13));
        (*field)->setMaxLength(10);
        l->setBuddy(*field);
        g->addWidget(l, row, 0);
        g->addWidget(*field, row++, 1);
        connect(*field, &QLineEdit::textEdited, this, [this] {
            load_ = loadField_->text();
            run_ = runField_->text();
            ready_ = false;
            showButtons();
            typing_.start();
        });
    }
    addressNote_ = label("small", theme::body(12));
    g->addWidget(addressNote_, row, 0, 1, 2);
    v->addWidget(addresses_);
    v->addStretch(1);
    return p;
}

Panel* TransferPage::computerPanel() {
    auto* p = new Panel("Pocket computer", Panel::Target);
    p->setMinimumWidth(330);
    fixed_ = label("state", theme::body(11));
    fixed_->setWordWrap(false);
    p->setCorner(fixed_);
    auto* v = new QVBoxLayout(p);
    v->setContentsMargins(10, 14, 6, 8);
    v->setSpacing(6);
    plates_ = new Faceplates;
    plates_->setMinimumHeight(100);
    plates_->setMaximumHeight(190);
    plates_->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Expanding);
    v->addWidget(plates_, 2);
    computer_ = new QComboBox;
    computer_->setAccessibleName("Pocket computer");
    v->addWidget(computer_);
    connect(computer_, &QComboBox::activated, this, [this](int i) {
        device_ = computer_->itemData(i).toString();
        if (!link_.isEmpty() && !has(links_->computer(device_), link_)) link_.clear();
        look();
    });
    why_ = note(2);
    v->addWidget(why_);
    auto* rule = new QFrame;
    rule->setObjectName("rule");
    rule->setFixedHeight(1);
    v->addWidget(rule);
    stepsTitle_ = label("legend", theme::heading(11));
    v->addWidget(stepsTitle_);

    auto* area = new QScrollArea;
    area->setObjectName("steps");
    area->setFrameShape(QFrame::NoFrame);
    area->setWidgetResizable(true);
    area->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    area->setMinimumHeight(80);
    auto* list = new QWidget;
    auto* lv = new QVBoxLayout(list);
    lv->setContentsMargins(0, 0, 4, 0);
    rows_ = new QVBoxLayout;
    rows_->setSpacing(6);
    lv->addLayout(rows_);
    lv->addStretch(1);
    area->setWidget(list);
    v->addWidget(area, 3);
    return p;
}

// The log at the left; at the right the progress, the outcome and the buttons.
Panel* TransferPage::transferPanel() {
    auto* p = new Panel("Transfer");
    p->setMinimumHeight(180);   // most outcomes fit: the panels above stay as they are
    auto* h = new QHBoxLayout(p);
    h->setContentsMargins(10, 14, 10, 10);
    h->setSpacing(12);
    lcd_ = new QPlainTextEdit;
    lcd_->setObjectName("lcd");
    lcd_->setAccessibleName("Transfer log");
    lcd_->setReadOnly(true);
    lcd_->setTabChangesFocus(true);
    lcd_->setFont(theme::mono(12));
    lcd_->setMinimumHeight(60);
    lcd_->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Ignored);
    h->addWidget(lcd_, 10);
    auto* v = new QVBoxLayout;
    v->setSpacing(6);
    h->addLayout(v, 11);

    tape_ = new QWidget;
    auto* t = new QVBoxLayout(tape_);
    t->setContentsMargins(0, 0, 0, 0);
    t->setSpacing(6);
    auto* phases = new QHBoxLayout;
    for (const auto& [l, name] : {std::pair{&leadIn_, "Lead-in"}, std::pair{&header_, "Header"}, std::pair{&data_, "Data"}}) {
        *l = label("phase", theme::body(12));
        (*l)->setAccessibleName(name);
        (*l)->setWordWrap(false);
        (*l)->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
        phases->addWidget(*l, 1);
    }
    t->addLayout(phases);
    auto* lv = new QHBoxLayout;
    auto* l = label("step", theme::body(12));
    l->setText("Input level");
    l->setWordWrap(false);
    level_ = new Meter(10);
    level_->setAccessibleName("Input level");
    level_->setRange(-60, 0);
    level_->setLook(Meter::Good);
    levelText_ = new QLabel;
    levelText_->setFont(theme::mono(12));
    levelText_->setMinimumWidth(64);
    levelText_->setAlignment(Qt::AlignRight);
    lv->addWidget(l);
    lv->addWidget(level_, 1);
    lv->addWidget(levelText_);
    t->addLayout(lv);
    v->addWidget(tape_);

    auto* line = new QHBoxLayout;
    line->setSpacing(10);
    what_ = label("step", theme::body(12));
    what_->setWordWrap(false);
    count_ = new QLabel;
    count_->setFont(theme::mono(12));
    bar_ = new Meter(14);
    bar_->setAccessibleName("Progress");
    line->addWidget(what_);
    line->addWidget(bar_, 1);
    line->addWidget(count_);
    v->addLayout(line);
    result_ = new ResultBox;
    v->addWidget(result_);
    v->addStretch(1);

    auto* b = new QHBoxLayout;
    go_ = button(startText(), "primary");
    connect(go_, &QPushButton::clicked, this, [this] { running() ? cancel() : start(); });
    b->addWidget(go_, 1);
    if (direction_ == Put) {
        dryRun_ = button("Dry run");
        dryRun_->setToolTip("Do everything but send");
        connect(dryRun_, &QPushButton::clicked, this, &TransferPage::dryRun);
        b->addWidget(dryRun_);
    }
    command_ = button("Show command");
    command_->setToolTip("The command of sde that does the same; it is copied too");
    connect(command_, &QPushButton::clicked, this, &TransferPage::showCommand);
    b->addWidget(command_);
    v->addLayout(b);
    return p;
}

// ── Choices ───────────────────────────────────────────────────────────────

void TransferPage::setFolder(const QString& folder) {
    if (running()) return;
    folder_ = QDir::cleanPath(folder);
    recent_.removeAll(folder_);
    recent_.prepend(folder_);
    while (recent_.size() > keep_) recent_.removeLast();
    showFolder();
    tree_->setPlace(Place::in(folder_));
    if (direction_ == Get) look();
}

void TransferPage::setFile(const QString& path) {
    if (running()) return;
    const QFileInfo f(path);
    setFolder(f.absolutePath());
    tree_->choose({f.fileName()});
    picked();
}

void TransferPage::picked() {
    if (running()) return;
    const QList<FileRow> rows = tree_->chosen();
    const QString now = rows.isEmpty() ? QString() : rows.first().path;
    if (now != file_) {
        load_.reset();
        run_.reset();
    }
    file_ = now;
    examined_ = {};
    look();
}

void TransferPage::choose() {
    if (direction_ == Get) return chooseFolder();
    if (running()) return;
    const QString f = QFileDialog::getOpenFileName(this, "Choose the file to send", folder_.isEmpty() ? QDir::homePath() : folder_);
    if (!f.isEmpty()) setFile(f);
}

void TransferPage::chooseFolder() {
    if (running()) return;
    const QString d = QFileDialog::getExistingDirectory(
        this, direction_ == Put ? "Choose the folder of the file to send" : "Choose the folder to save to", folder_);
    if (!d.isEmpty()) setFolder(d);
}

// What was dropped: one folder, or for a Put one file.
static QString dropped(const QMimeData* data, bool put) {
    const QList<QUrl> urls = data->urls();
    if (urls.size() != 1 || !urls.first().isLocalFile()) return {};
    const QFileInfo f(urls.first().toLocalFile());
    return f.isDir() || (put && f.isFile()) ? f.filePath() : QString();
}

void TransferPage::dragEnterEvent(QDragEnterEvent* e) {
    if (!running() && !dropped(e->mimeData(), direction_ == Put).isEmpty()) e->acceptProposedAction();
}

void TransferPage::dropEvent(QDropEvent* e) {
    const QString path = dropped(e->mimeData(), direction_ == Put);
    if (path.isEmpty()) return;
    e->acceptProposedAction();
    if (QFileInfo(path).isDir()) setFolder(path);
    else setFile(path);
}

void TransferPage::setRecent(int keep, bool forget) {
    keep_ = keep;
    while (recent_.size() > (forget ? 1 : keep)) recent_.removeLast();
    showFolder();
}

void TransferPage::restore(const QSettings& s) {
    recent_ = s.value(direction_ == Put ? "put/folders" : "get/recent").toStringList();
    recent_.removeIf([](const QString& f) { return !QFileInfo(f).isDir(); });
    setFolder(recent_.value(0, QDir::homePath()));   // a file to send is picked each time
}

void TransferPage::save(QSettings& s) const { s.setValue(direction_ == Put ? "put/folders" : "get/recent", recent_); }

TransferPage::Channel* TransferPage::channel(const QString& key) {
    for (Channel& c : channels_)
        if (c.key == key) return &c;
    return nullptr;
}

bool TransferPage::has(const QJsonValue& computer, const QString& link) const {
    return computer["links"].toArray().contains(link);
}

QString TransferPage::nameOf(const QString& computer) const { return links_->computer(computer)["name"].toString(); }

QString TransferPage::link() const { return link_.isEmpty() ? plan_.value("link").toString() : link_; }

// Put: those the file fits. Get, and before a file is chosen: all.
QJsonArray TransferPage::fits() const {
    const QJsonArray all = links_->now()["computers"].toArray();
    const QJsonArray of = examined_.value("devices").toArray();
    if (of.isEmpty()) return all;
    QJsonArray some;
    for (const QJsonValue& c : all)
        for (const QJsonValue& d : of)
            if (c["key"] == d["key"]) some.append(c);
    return some;
}

// Those the library offers for the file, the computer and the link.
QJsonArray TransferPage::forms() const {
    if (direction_ == Put) return plan_.value("forms").toArray();
    const auto form = [](const char* format, const char* title, const char* about) {
        return QJsonObject{{"form", format}, {"format", format}, {"title", title}, {"about", about}};
    };
    return {form("ascii", "Listing you can edit", "Machine code keeps its header"),
            form("binary", "As received, with header", "Can be sent back unchanged"),
            form("wav", "Cassette recording", "A clean tape of what arrived")};
}

QJsonObject TransferPage::form() const {
    const QString key = plan_.value(direction_ == Put ? "form" : "format").toString();
    const QJsonArray all = forms();
    for (const QJsonValue& f : all)
        if (f["form"] == key) return f.toObject();
    return {};
}

QJsonObject TransferPage::request() const {
    QJsonObject r;
    if (direction_ == Put) r["put"] = file_;
    else r["get"] = name_->text().trimmed().isEmpty() ? folder_ : QDir(folder_).filePath(name_->text().trimmed());
    if (!device_.isEmpty()) r["device"] = device_;
    if (!link_.isEmpty()) r["link"] = link_;
    for (const Channel& c : channels_) {
        if (c.port && c.port->currentIndex() > 0 && c.key == link_) r["port"] = c.port->currentData().toString();
    }
    if (flow_ && link() == "serial") r["flow_control"] = *flow_;
    const QJsonObject chosen = chosenForm_.value(file_);
    if (chosen.value("format").isString()) r["format"] = chosen.value("format");
    if (chosen.value("raw").toBool()) r["raw"] = true;
    // Both, if one is not the file's own: a new header has no other source for them.
    const auto load = selection::parseAddress(load_.value_or(QString())), run = selection::parseAddress(run_.value_or(QString()));
    if (load && !r.contains("raw") && (*load_ != ownLoad_ || *run_ != ownRun_)) {
        r["start_address"] = qint64(*load);
        if (run) r["run_address"] = qint64(*run);
    }
    return r;
}

// What is wrong with the address fields.
QString TransferPage::addressError() const {
    const QJsonObject f = form();
    if (f.value("addresses").toString("none") == "none") return {};
    const auto bad = [](const std::optional<QString>& t) { return t && !t->trimmed().isEmpty() && !selection::parseAddress(*t); };
    if (bad(load_)) return "The load address is not a hexadecimal number.";
    if (bad(run_)) return "The run address is not a hexadecimal number.";
    if (load_.value_or(QString()).trimmed().isEmpty()) {
        if (f.value("needs_load").toBool()) return "The file has no header: give its load address under Channel.";
        if (load_ && !run_->trimmed().isEmpty() && *run_ != ownRun_) return "A run address needs a load address.";
    }
    return {};
}

QString TransferPage::fileName() const { return QFileInfo(file_).fileName(); }

// ── From the choices to the plan ──────────────────────────────────────────

bool TransferPage::dropMisfits() {
    const QJsonArray those = fits();
    const auto any = [&](auto test) { return std::any_of(those.begin(), those.end(), test); };
    const bool device = !device_.isEmpty() && !any([&](const QJsonValue& c) { return c["key"] == device_; });
    const bool link = !link_.isEmpty() && !any([&](const QJsonValue& c) { return has(c, link_); });
    // Only the PC-1600 has RTS/CTS.
    const QString now = plan_.value("device").toString();
    const bool flow = flow_ && !now.isEmpty() && !links_->computer(now)["flow_control"].isBool();
    if (device) device_.clear();
    if (link) link_.clear();
    if (flow) flow_.reset();
    return device || link || flow;
}

QString TransferPage::brief(const QJsonValue& message) const {
    QString s = library::sentence(message);
    for (const QString& near : {QFileInfo(file_).path(), QFileInfo(plan_.value("port").toString()).path()})
        if (near.size() > 1) s.remove(near + '/');
    return s;
}

void TransferPage::look() {
    if (running()) return;
    typing_.stop();
    ready_ = false;
    reset();

    if (links_->now().isEmpty() || (direction_ == Put && file_.isEmpty()) || (direction_ == Get && folder_.isEmpty())) {
        looking_.cancel();
        planned({}, {}, {}, {});
        return;
    }
    QJsonObject r = asked_ = request();
    const bool put = direction_ == Put;
    if (put) r["dry_run"] = true;
    const bool known = !examined_.isEmpty();
    looking_.start([this, r, put, known, examined = examined_](const Jobs::Task& task) {
        QJsonObject x = examined;
        if (put && !known) x = library::examine({{"input", r["put"]}, {"brief", true}}, task.canceller());
        QStringList log;
        const auto keep = [&](const QJsonObject& e) {
            const QString name = e["event"].toString();
            if (name == "diagnostics") log += e["text"].toString().trimmed().split('\n');
            else if (name == "status" || name == "warning") log += library::sentence(e["message"]);
        };
        // A Put is tried as a dry run, so that what can't be sent shows now. A Get is only planned.
        const library::Transfer t = library::transfer(r, !put, task.canceller(), keep, keep);
        task.post([=, this] { planned(x, t.plan, t.run, log); });
    });
    showButtons();
}

void TransferPage::planned(const QJsonObject& examined, const QJsonObject& plan, const QJsonObject& run, const QStringList& log) {
    examined_ = examined;
    plan_ = plan["ok"].toBool() ? plan : QJsonObject();
    dry_ = run;
    // The folders are shown already: the file's, and the emulator's.
    lines_ = log;
    for (const QString& near : {QFileInfo(file_).path(), QFileInfo(plan_.value("port").toString()).path()})
        if (near.size() > 1) lines_.replaceInStrings(near + '/', "");
    // What was asked may depend on the answer: RTS/CTS is only for a serial cable.
    if (!plan.isEmpty() && (dropMisfits() || request() != asked_)) return look();

    QJsonObject error;
    if (plan.contains("error")) error = plan["error"].toObject();
    else if (run.contains("error")) error = run["error"].toObject();
    // Raw bytes can't go onto a tape: back to the usual form.
    if (error.value("code") == "put.not-for-tape" && chosenForm_.remove(file_)) return look();

    if (!plan_.isEmpty()) {
        if (chosenForm_.value(file_).isEmpty()) usualForm_ = form().value("form").toString();
        if (!asked_.contains("start_address")) {
            const auto own = [&](const char* key) {
                return plan_.value(key).isDouble() ? selection::formatAddress(quint32(plan_.value(key).toInteger())) : QString();
            };
            ownLoad_ = own("load");
            ownRun_ = own("run");
        }
    }
    const QString bad = addressError();
    const bool unreachable = error.isEmpty() && plan_.value("unreachable").isObject();
    if (unreachable) error = plan_.value("unreachable").toObject();
    ready_ = !plan_.isEmpty() && error.isEmpty() && bad.isEmpty();
    if (direction_ == Get && ready_)
        lines_ = {QString("%1 → %2 → %3 → %4").arg(plan_.value("port_name").toString(), computerName(),
                                                  form().value("title").toString().toLower(), shownPath(asked_["get"].toString()))};
    showFile();
    showChannels();
    showForms();
    showAddresses();
    showComputer();
    showSteps();
    reset();
    const QString text = library::sentence(error);
    if (!bad.isEmpty()) result_->show(ResultBox::Warning, "An address is needed", bad);
    else if (unreachable) result_->show(ResultBox::Warning, "Not connected", text + '.');
    else if (!error.isEmpty())
        result_->show(ResultBox::Error, direction_ == Put ? "This can't be sent" : "This can't be received", text + '.');
    if (!bad.isEmpty() || !error.isEmpty()) {
        what_->setText("Not ready");
        lines_.removeAll(text);   // said at the right
        lcd_->setPlainText(lines_.join('\n'));
    }
    showButtons();
    QString s;
    if (direction_ == Put && file_.isEmpty()) s = "Pick a file to send";
    else if (ready_) s = direction_ == Put ? "Ready to send " + fileName() + " to the " + computerName()
                                           : "Ready to receive from the " + computerName();
    else if (result_->isVisibleTo(this)) s = result_->title();
    emit status(s);
}

void TransferPage::showFolder() {
    folderBox_->clear();
    for (const QString& r : std::as_const(recent_)) folderBox_->addItem(shownPath(r), r);
    folderBox_->setCurrentIndex(0);
    folderBox_->setToolTip(folder_);
}

void TransferPage::showFile() {
    if (direction_ == Get) {
        about_->setText(name_->text().trimmed().isEmpty() ? "The file gets the name in its header, or “unnamed”." : "");
        from_->setText(computerName().isEmpty() ? "—" : computerName());
        to_->setText(plan_.isEmpty() ? "—" : form().value("title").toString());
        return;
    }
    const QString kind = library::sentence(examined_.value("kind"));
    from_->setText(file_.isEmpty() ? "No file" : kind.isEmpty() ? "Other file" : kind);
    from_->setToolTip(from_->text());
    to_->setText(computerName().isEmpty() ? "—" : computerName());
    about_->setText(file_.isEmpty() ? "Pick the file to send, or drop it here."
                                    : QString("%1 · %2, %3").arg(fileName(), from_->text(), FileTree::sizeText(QFileInfo(file_).size())));
}

void TransferPage::showArriving(const QString& name) {
    if (direction_ == Put) return;
    const QString typed = name_->text().trimmed();
    Result r;
    r.name = !name.isEmpty() ? name : typed.isEmpty() ? "(from header)" : typed;
    r.state = FileRow::Arriving;
    r.tip = "The file that is received next";
    tree_->setResults({r});
}

void TransferPage::showPorts() {
    const QJsonObject& now = links_->now();
    const auto fill = [](QComboBox* box, const QString& first, const QList<std::pair<QString, QString>>& names) {
        const QString was = box->currentIndex() > 0 ? box->currentData().toString() : QString();
        box->clear();
        box->addItem(first);
        for (const auto& [text, data] : names) box->addItem(text, data);
        // One that is gone falls back to the settings' choice.
        box->setCurrentIndex(was.isEmpty() ? 0 : qMax(0, box->findData(was)));
    };
    QList<std::pair<QString, QString>> ports, devices;
    for (const QJsonValue& p : now["ports"].toArray()) {
        QStringList owners;
        for (const QJsonValue& c : p["computers"].toArray()) owners.append(c.toString());
        ports.append({p["name"].toString() + (owners.isEmpty() ? "" : " (" + owners.join(", ") + ")"), p["port"].toString()});
    }
    fill(channel("serial")->port, "Automatic", ports);
    const bool put = direction_ == Put;
    for (const QJsonValue& d : now[put ? "outputs" : "inputs"].toArray()) devices.append({d["name"].toString(), d["name"].toString()});
    const QString set = now[put ? "output" : "input"].toString();
    fill(channel("audio")->port, set.isEmpty() ? "System default" : set + " (settings)", devices);
    QList<std::pair<QString, QString>> interfaces;
    for (const QJsonValue& i : now["interfaces"].toArray()) interfaces.append({i["name"].toString(), i["port"].toString()});
    fill(channel("interface")->port, "Automatic", interfaces);
    showChannels();
}

void TransferPage::showChannels() {
    const QJsonArray those = fits();
    const QJsonObject& now = links_->now();
    const QString used = link();
    const bool put = direction_ == Put;
    for (Channel& c : channels_) {
        // For the computer in use, else the first one this link reaches now, else one that has it.
        QJsonObject k = links_->computer(plan_.value("device").toString());
        if (!has(k, c.key)) {
            k = {};
            for (const QJsonValue& d : those) {
                if (!has(d, c.key)) continue;
                const bool there = c.key == "serial" ? d["port"].isString() : c.key != "emulator" || d["emulator"].toBool();
                if (there || k.isEmpty()) k = d.toObject();
                if (there) break;
            }
        }
        c.card->setEnabled(!k.isEmpty());
        const QString name = k.value("name").toString();
        const bool own = plan_.value("link") == c.key && plan_.value("device") == k.value("key");
        if (k.isEmpty()) {
            c.card->show("", false, "", now.isEmpty() ? "" : "Not for a pocket computer this file fits");
        } else if (c.key == "serial") {
            const QString port = own ? plan_.value("port_name").toString() : k.value("port_name").toString();
            const QString detail = QString("%1%2 baud").arg(port.isEmpty() ? "" : port + " · ").arg(k.value("baud").toInt());
            const bool flow = flow_.value_or(k.value("flow_control").toBool());
            const QString about = "For the " + name + (k.value("flow_control").isNull() ? "" : flow ? " · RTS/CTS" : " · without RTS/CTS");
            if (!port.isEmpty()) c.card->show("Plugged in", true, detail, about);
            else if (k.value("port_problem").isObject()) c.card->show("Choose a port", false, detail, library::sentence(k.value("port_problem")));
            else c.card->show("Not plugged in", false, detail, about);
        } else if (c.key == "emulator") {
            const bool there = k.value("emulator").toBool();
            const QString what = k.value("key") == "pc1500" ? "with its CE-158 powered" : "with the " + name;
            c.card->show(there ? "Running" : "Not running", there, shownPath(k.value("socket").toString()),
                         there ? "Connected as the " + name : "Start the emulator " + what + " to use it");
        } else if (c.key == "interface") {
            const QJsonArray all = now["interfaces"].toArray();
            const QString port = own ? plan_.value("port_name").toString() : all.first()["name"].toString();
            c.card->show(all.isEmpty() ? "Not plugged in" : "Plugged in", !all.isEmpty(), port,
                         "Needs the Sharp Pocket Interface on the " + name + "'s 11-pin port");
        } else {
            QString device = own ? plan_.value("port_name").toString() : QString();
            const QJsonArray all = now[put ? "outputs" : "inputs"].toArray();
            const QString set = now[put ? "output" : "input"].toString();
            bool there = !device.isEmpty();
            for (const QJsonValue& d : all) {
                const QString n = d["name"].toString();
                if (device.isEmpty() && (set.isEmpty() ? d["default"].toBool() : n.contains(set, Qt::CaseInsensitive))) device = n;
                there = there || n == device;
            }
            c.card->show(there ? "Available" : "Not connected", there,
                         (put ? "Output: " : "Input: ") + (device.isEmpty() ? set.isEmpty() ? "none" : set : device),
                         "Needs the " + k.value("cassette").toString() + " cassette interface");
        }
        if (c.key == used) {
            c.card->setChecked(true);
            // What "automatic" comes to.
            const QString port = plan_.value("port_name").toString();
            if (c.port && c.port->currentIndex() == 0)
                c.port->setItemText(0, !port.isEmpty() ? port + " (auto)" : c.key == "serial" ? "No port plugged in" : c.key == "interface" ? "Not plugged in" : "No device");
            settings_->setCurrentIndex(int(&c - channels_.data()));
        }
        if (c.key == "serial") {
            const bool can = k.value("flow_control").isBool();
            flowBox_->setEnabled(can);
            flowBox_->setChecked(can && flow_.value_or(k.value("flow_control").toBool()));
            flowBox_->setToolTip(can ? "The pocket computer holds the transfer off while its buffer is full"
                                     : "Only the PC-1600 has these lines");
        }
        if (c.key == "emulator")
            socket_->setText("Socket folder: " + shownPath(QFileInfo(k.value("socket").toString()).path()) + " (setting emulator.dir)");
    }
    if (used.isEmpty()) {   // nothing is checked yet
        channelGroup_->setExclusive(false);
        for (Channel& c : channels_) c.card->setChecked(false);
        channelGroup_->setExclusive(true);
    }
}

static void empty(QLayout* l) {
    while (QLayoutItem* i = l->takeAt(0)) {
        if (QWidget* w = i->widget()) {
            w->hide();
            w->deleteLater();   // it may be the one that was clicked
        }
        delete i;
    }
}

void TransferPage::showForms() {
    const QJsonArray all = forms();
    const QString used = form().value("form").toString();
    if (all != shownForms_) {
        shownForms_ = all;
        empty(forms_);
        for (const QJsonValue& f : all) {
            const bool refused = f["refused"].isObject();
            const auto said = [](const QJsonValue& v) { return v.isString() ? v.toString() : library::sentence(v); };
            auto* card = new OfferCard(said(f["title"]), said(f[refused ? "refused" : "about"]));
            card->setProperty("form", f["form"].toString());
            card->setLines(direction_ == Put ? 2 : 1);
            const QString format = f["format"].toString();
            if (f["raw"].toBool()) card->setHint("--raw");
            else if (f["form"] != usualForm_ && !format.isEmpty()) card->setHint("-f " + format);
            card->setEnabled(!refused);
            formGroup_->addButton(card);
            forms_->addWidget(card);
            card->show();   // not only with the next event
            connect(card, &QAbstractButton::clicked, this, [this, f = f.toObject()] {
                if (f.value("form") == usualForm_) chosenForm_.remove(file_);
                else chosenForm_[file_] = f;
                look();
            });
        }
    }
    for (QAbstractButton* b : formGroup_->buttons())
        if (b->property("form") == used) b->setChecked(true);
}

void TransferPage::showAddresses() {
    const QJsonObject f = form();
    const QString takes = f.value("addresses").toString("none");
    addresses_->setVisible(takes != "none");
    if (takes == "none") return;
    const auto show = [](QLineEdit* field, const QString& text) {
        if (field->text() != text) field->setText(text);
    };
    const bool needs = f.value("needs_load").toBool();
    show(loadField_, load_.value_or(ownLoad_));
    show(runField_, run_.value_or(ownRun_));
    loadField_->setPlaceholderText(needs ? "required, hex" : "");
    runField_->setEnabled(takes == "load-run");
    runField_->setPlaceholderText(takes == "load-run" ? "none (no auto-start)" : "—");
    runField_->setToolTip(takes == "load-run" ? "" : "The tape has no place for it");
    addressNote_->setText(needs ? "The file has no header: give its load address."
                          : f.value("form") == "assembled" ? "From the source. Another address changes only the header, not the code."
                                                           : "From the file's header. Another address changes only the header, not the code.");
}

void TransferPage::showComputer() {
    const bool put = direction_ == Put;
    const QString key = plan_.value("device").toString();
    QJsonArray those = put && file_.isEmpty() ? QJsonArray() : fits();
    computer_->clear();
    for (const QJsonValue& c : those) computer_->addItem(c["name"].toString(), c["key"].toString());
    if (!key.isEmpty() && computer_->findData(key) < 0) computer_->addItem(nameOf(key), key);
    computer_->setCurrentIndex(computer_->findData(key));
    computer_->setEnabled(computer_->count() > 1);
    fixed_->setText(key.isEmpty() ? "" : computer_->count() > 1 ? "Can be changed" : "Fixed by the file");
    plates_->show(key.isEmpty() ? QList<Faceplates::Plate>() : QList<Faceplates::Plate>{{key, nameOf(key)}});
    QString why;
    if (key.isEmpty()) why = put && file_.isEmpty() ? "Shown when a file is picked." : "";
    else if (!device_.isEmpty()) why = "Chosen here.";
    else if (put) why = fileName() + ": " + library::text(plan_.value("device_why")) + '.';
    else why = nameOf(key) + " (" + library::text(plan_.value("device_why")) + "). It must be the one that sends.";
    why_->setText(why);
    stepsTitle_->setText(key.isEmpty() ? "On the pocket computer" : "On the " + nameOf(key));
}

void TransferPage::showSteps() {
    empty(rows_);
    const QJsonArray steps = plan_.value("steps").toArray();
    if (steps.isEmpty()) return;
    int n = 0;
    const auto row = [&](const QString& text, const QStringList& typed = {}, const QString& more = {}) {
        auto* w = new QWidget;
        auto* g = new QGridLayout(w);
        g->setContentsMargins(0, 0, 0, 0);
        g->setHorizontalSpacing(8);
        g->setVerticalSpacing(4);
        g->setColumnStretch(1, 1);
        QLabel* cap = label("cap", theme::keycap(12));
        cap->setText(QString::number(++n));
        cap->setAlignment(Qt::AlignCenter);
        cap->setFixedSize(20, 20);
        g->addWidget(cap, 0, 0, Qt::AlignTop);
        QLabel* t = label("step", theme::body(12));
        t->setText(text);
        t->setMinimumHeight(20);
        t->setAlignment(Qt::AlignVCenter | Qt::AlignLeft);
        // One short command stands behind its step, anything longer below it.
        const bool behind = typed.size() == 1 && typed.first().size() <= 12;
        g->addWidget(t, 0, 1, 1, behind ? 1 : 2);
        if (!typed.isEmpty()) {
            QLabel* l = label("lcd", theme::mono(12));
            l->setText(typed.join('\n'));
            l->setTextInteractionFlags(Qt::TextSelectableByMouse);
            if (behind) {
                l->setProperty("inline", true);
                l->setWordWrap(false);
                g->addWidget(l, 0, 2);
            } else {
                g->addWidget(l, 1, 1, 1, 2);
            }
        }
        if (!more.isEmpty()) {
            QLabel* l = label("small", theme::body(12));
            l->setText(more);
            g->addWidget(l, 2, 1, 1, 2);
        }
        rows_->addWidget(w);
        w->show();
    };
    const bool put = direction_ == Put;
    const bool lent = link() == "interface";   // the file is there before the command is typed
    for (const QJsonValue& s : steps) {
        const QString action = s["action"].toString(), text = s["text"].toString();
        QStringList typed;
        for (const QJsonValue& l : s["typed"].toArray()) typed.append(l.toString());
        if (action == "connect") row("Connect " + text + '.');
        else if (action == "set-up") row("Set up the port (after each power-on):", typed);
        else {
            if (!put) row("Press Start listening here first.");
            else if (lent) row("Press Send here first.");
            row(put ? "Type the load command, then wait:" : "Then save on the pocket computer:", typed,
                text.isEmpty() ? "" : put ? text : "Or: " + text);
        }
    }
    if (put && !lent) row(link() == "audio" ? "Press Play tape here." : "Press Send here.");
}

// What the dry run says would be sent.
static QJsonObject tried(const QJsonObject& run) {
    return run.value("report").toArray().last().toObject()["values"].toObject();
}

QString TransferPage::startText() const {
    if (direction_ == Get) return state_ == Idle || state_ == Running ? "Start listening" : "Listen again";
    const bool tape = link() == "audio";
    if (state_ == Done || state_ == Cancelled) return tape ? "Play again" : "Send again";
    if (state_ == Failed) return "Try again";
    if (tape) return "Play tape";
    const QJsonObject t = tried(dry_);
    if (ready_ && t.contains("lines")) return QString("Send %1 lines").arg(number(t["lines"].toInteger()));
    if (ready_ && t.contains("bytes")) return "Send " + bytes(t["bytes"].toInteger());
    return "Send";
}

void TransferPage::showButtons() {
    const bool busy = running();
    for (QWidget* w : std::as_const(choices_)) w->setEnabled(!busy);
    go_->setText(busy ? direction_ == Get ? "Stop listening" : "Cancel" : startText());
    go_->setEnabled(busy || ready_);
    if (dryRun_) dryRun_->setEnabled(!busy && !plan_.isEmpty());
    command_->setEnabled(!busy && !plan_.isEmpty());
    emit changed();
}

// ── The transfer ──────────────────────────────────────────────────────────

static void setPhase(QLabel* l, const QString& text, bool done) {
    l->setText((done ? "✓ " : "") + l->accessibleName() + '\n' + text);
    l->setToolTip(text);
    l->setProperty("done", done);
    l->style()->unpolish(l);
    l->style()->polish(l);
}

void TransferPage::reset() {
    state_ = Idle;
    done_ = total_ = 0;
    lcd_->setPlainText(lines_.join('\n'));
    result_->hide();
    tape_->setVisible(direction_ == Get && link() == "audio");
    for (QLabel* l : {leadIn_, header_, data_}) setPhase(l, "", false);
    level_->setValue(level_->minimum());
    levelText_->clear();
    bar_->setLook(Meter::Busy);
    bar_->setValue(0);
    const QJsonObject t = tried(dry_);
    what_->setText(direction_ == Get ? "Not started" : file_.isEmpty() ? "Nothing to send yet" : "Nothing sent yet");
    count_->setText(direction_ == Put && t.contains("bytes") && link() != "audio" ? "0 / " + bytes(t["bytes"].toInteger())
                    : t.contains("seconds") ? QString("0 / %1 s").arg(t["seconds"].toDouble(), 0, 'f', 1) : "");
    if (state_ == Idle) showArriving();
}

void TransferPage::say(const QString& line) { lcd_->appendPlainText(line); }

void TransferPage::start() {
    if (!canStart()) return;
    reset();
    state_ = Running;
    what_->setText(direction_ == Put ? "Sending" : "Waiting for the " + computerName());
    showButtons();
    links_->pause(true);
    emit status(direction_ == Put ? QString("Sending %1 to the %2…").arg(fileName(), computerName())
                                  : "Waiting for the " + computerName() + "…");

    // Exactly what is shown: the same computer and channel, whatever was unplugged since.
    QJsonObject r = request();
    r["device"] = plan_.value("device");
    r["link"] = plan_.value("link");
    // Received into a folder of its own, so that nothing half-done or unasked lands in the user's.
    std::shared_ptr<QTemporaryDir> into;
    if (direction_ == Get) {
        into = std::make_shared<QTemporaryDir>();
        const QString name = name_->text().trimmed();
        r["get"] = name.isEmpty() ? into->path() : into->filePath(name);
    }
    const bool put = direction_ == Put;
    running_.start([this, r, into, put](const Jobs::Task& task) {
        QElapsedTimer last;
        const auto show = [&](const QJsonObject& e) {
            const QString name = e["event"].toString();
            if (name == "diagnostics") return;   // already in the preview
            if (name == "note" || name == "detail") return;
            if (name == "sent" || name == "received" || name == "tape" || name == "playing") {
                // As often as the eye can follow.
                if (last.isValid() && last.elapsed() < 50 && e["done"] != e["total"]) return;
                last.start();
            }
            task.post([this, e] { progress(e); });
        };
        const library::Transfer t = library::transfer(
            r, false, task.canceller(), [&](const QJsonObject& e) { if (!put) show(e); }, show);
        const QJsonObject a = t.run.isEmpty() ? t.plan : t.run;
        task.post([=, this] {
            if (a["ok"].toBool() && into) received(into->path());
            finish(a["ok"].toBool() ? Done : Failed, a);
        });
    });
}

void TransferPage::progress(const QJsonObject& e) {
    const QString name = e["event"].toString();
    if (name == "sent" || name == "received") {
        done_ = e["done"].toInteger();
        total_ = e["total"].toInteger();
        if (name == "received") what_->setText("Receiving");
        count_->setText(total_ ? number(done_) + " / " + bytes(total_) : bytes(done_));
        if (total_) bar_->setValue(int(1000 * done_ / total_));
        if (total_)
            emit status(QString("%1… %2 %").arg(name == "sent" ? "Sending to the " + computerName() : "Receiving from the " + computerName())
                            .arg(100 * done_ / total_));
    } else if (name == "playing") {
        const double done = e["done"].toDouble(), seconds = e["seconds"].toDouble();
        what_->setText("Playing");
        count_->setText(QString("%1 / %2 s").arg(done * seconds, 0, 'f', 1).arg(seconds, 0, 'f', 1));
        bar_->setValue(int(1000 * done));
        done_ = qint64(done * 1000);
    } else if (name == "tape") {
        const bool level = e["level"].isDouble();
        level_->setValue(level ? qBound(-60, qRound(e["level"].toDouble()), 0) : -60);
        levelText_->setText(level ? QString("%1 dBFS").arg(qRound(e["level"].toDouble())) : "silence");
        const bool found = e["found"].toBool(), header = e["done"].isDouble();
        setPhase(leadIn_, found ? "tone found" : "", found);
        QString what = library::text(e["kind"]);
        if (const QString n = e["name"].toString(); !n.isEmpty()) what += (what.isEmpty() ? "" : " ") + ("“" + n + "”");
        setPhase(header_, header ? what : "", header);
        if (header) {
            done_ = e["done"].toInteger();
            setPhase(data_, bytes(done_), false);
            showArriving(name_->text().trimmed().isEmpty() ? e["name"].toString() : QString());
            count_->setText(bytes(done_));
            emit status("Receiving " + (what.isEmpty() ? "from tape" : what) + "… " + bytes(done_));
        }
        if (found) what_->setText("Receiving");
    } else if (e.contains("message")) {
        say(brief(e["message"]));
    }
}

void TransferPage::cancel() {
    if (!running()) return;
    running_.cancel();   // what it still reports is dropped
    finish(Cancelled, {});
}

void TransferPage::finish(State state, const QJsonObject& answer) {
    state_ = state;
    links_->pause(false);
    tape_->hide();   // the result takes its place
    const bool put = direction_ == Put;
    const QString name = "the " + computerName();
    const QString file = fileName();
    if (state == Done) {
        bar_->setLook(Meter::Good);
        bar_->setValue(bar_->maximum());
        what_->setText("Done");
        if (put) {
            for (const QJsonValue& m : answer["report"].toArray()) say(brief(m));
            QStringList typed;
            for (const QJsonValue& l : plan_.value("start").toArray()) typed.append(l.toString());
            result_->show(ResultBox::Good, "Sent to " + name,
                          typed.isEmpty() ? "" : "It is machine code. To start it, type:", typed);
            emit status(file + " sent to " + name);
        }
    } else if (state == Cancelled) {
        bar_->setLook(Meter::Stopped);
        what_->setText("Cancelled");
        say("Cancelled");
        if (put) {
            result_->show(ResultBox::Warning, "The " + computerName() + " may still be waiting",
                          done_ ? "It got part of the file. Press BREAK on it before sending again; what it loaded so far is incomplete."
                                : "Nothing was sent. Press BREAK on it to end the load command.");
            emit status("Cancelled: " + name + " may still be waiting");
        } else {
            result_->show(ResultBox::Warning, "Nothing was saved",
                          done_ ? "The file was not complete. If " + name + " is still saving, press BREAK on it." : "");
            emit status("Stopped: nothing was saved");
        }
    } else {
        bar_->setLook(Meter::Bad);
        what_->setText("Failed");
        const QString why = library::sentence(answer["error"]) + '.';
        QString title = put ? "It was not sent" : "Nothing was saved";
        if (put && done_) title = link() == "audio" ? "The tape was not played to its end" : QString("Only %1 of %2 were sent").arg(number(done_), bytes(total_));
        result_->show(ResultBox::Error, title, why);
        emit status("Failed: " + title.left(1).toLower() + title.mid(1));
    }
    showButtons();
}

// A name that is taken: asked, since what was received can't be had again without another save.
void TransferPage::received(const QString& from) {
    QStringList saved, failed;
    for (const QFileInfo& f : QDir(from).entryInfoList(QDir::Files, QDir::Name)) {
        const QDir to(folder_);
        QString name = f.fileName();
        if (to.exists(name)) {
            QMessageBox ask(QMessageBox::Question, "Get", QString("%1 is already in %2.").arg(name, shownPath(folder_)),
                            QMessageBox::NoButton, this);
            ask.setInformativeText("Replace it with the file received now, or keep both?");
            auto* replace = ask.addButton("Replace", QMessageBox::DestructiveRole);
            auto* both = ask.addButton("Keep Both", QMessageBox::AcceptRole);
            ask.setDefaultButton(both);
            ask.setEscapeButton(both);
            ask.exec();
            if (ask.clickedButton() == replace) {
                // The old one goes only once the new one is there.
                const QString old = to.filePath(name + ".replaced");
                QFile::remove(old);
                if (QFile::rename(to.filePath(name), old)) {
                    if (QFile::rename(f.filePath(), to.filePath(name))) {
                        QFile::remove(old);
                        saved.append(name);
                        continue;
                    }
                    QFile::rename(old, to.filePath(name));
                }
                failed.append(name);
                continue;
            }
            for (int i = 2; to.exists(name); ++i)
                name = QString("%1 %2%3").arg(f.completeBaseName()).arg(i).arg(f.suffix().isEmpty() ? "" : '.' + f.suffix());
        }
        if (QFile::rename(f.filePath(), to.filePath(name))) saved.append(name);
        else failed.append(name);
    }
    tree_->reload();
    QList<Result> rows;
    for (const QString& n : std::as_const(saved)) {
        say("Saved " + n);
        Result r;
        r.name = n;
        r.state = FileRow::Written;
        r.size = QFileInfo(QDir(folder_).filePath(n)).size();
        rows.append(r);
    }
    tree_->setResults(rows);
    if (failed.isEmpty()) {
        result_->show(ResultBox::Good, "Saved " + saved.join(", "), "In " + shownPath(folder_) + '.');
        emit status(saved.join(", ") + " saved");
    } else {
        // Not lost: it stays where it was received until it can be saved.
        QMessageBox::warning(this, "Get", failed.join(", ") + " can't be written to " + shownPath(folder_) + ". Choose another folder.");
        const QString d = QFileDialog::getExistingDirectory(this, "Choose the folder to save to", QDir::homePath());
        if (!d.isEmpty()) {
            folder_ = QDir::cleanPath(d);
            recent_.prepend(folder_);
            showFolder();
            tree_->setPlace(Place::in(folder_));
            return received(from);
        }
        result_->show(ResultBox::Error, "Nothing was saved", failed.join(", ") + " could not be written.");
    }
}

// ── The dry run and the command ───────────────────────────────────────────

void TransferPage::dryRun() {
    if (running() || plan_.isEmpty()) return;
    QJsonObject r = request();
    r["dry_run"] = true;
    reset();
    looking_.start([this, r](const Jobs::Task& task) {
        QStringList log;
        const auto keep = [&](const QJsonObject& e) {
            const QString name = e["event"].toString();
            if (name == "diagnostics") log += e["text"].toString().trimmed().split('\n');
            else if (e.contains("message")) log += (name == "detail" ? "  " : "") + library::sentence(e["message"]);
        };
        const library::Transfer t = library::transfer(r, false, task.canceller(), keep, keep);
        for (const QJsonValue& m : t.run["report"].toArray()) log += library::sentence(m);
        const QJsonValue error = t.plan.contains("error") ? t.plan["error"] : t.run["error"];
        if (error.isObject()) log += library::sentence(error);
        task.post([=, this] {
            lcd_->setPlainText(log.join('\n'));
            what_->setText("Dry run: nothing was sent");
        });
    });
}

QString TransferPage::command() const {
    const QJsonObject r = request();
    const bool put = direction_ == Put;
    QStringList c{put ? "sde put" : "sde get"};
    const auto add = [&](const QString& option, const QString& value) { c.append(option + ' ' + selection::shellPath(value)); };
    const QString device = plan_.value("device").toString(), link = plan_.value("link").toString();
    // A link or a computer that was chosen needs its options; the rest sde finds as it was found here.
    const bool chosen = r.contains("link"), emulator = link == "emulator";
    if (chosen || r.contains("device")) add("-d", device + (chosen && emulator ? "emul" : ""));
    if (r.contains("port")) add("-p", plan_.value("port_name").toString());
    if (chosen && plan_.value("setting").isString()) c.append("--set " + plan_.value("setting").toString());
    if (put && chosen && link == "audio") add("-f", "wav");
    else if (r.contains("format")) add("-f", r["format"].toString());
    if (r.contains("raw")) c.append("--raw");
    if (r.contains("start_address")) add("--start-address", selection::formatAddress(quint32(r["start_address"].toInteger())));
    if (r.contains("run_address")) add("--run-address", selection::formatAddress(quint32(r["run_address"].toInteger())));
    if (r.contains("flow_control")) {
        if (!r["flow_control"].toBool()) c.append("--no-flowcontrol");
        else if (!links_->computer(device)["flow_control"].toBool()) c.append("--set no-flowcontrol=false");
    }
    c.append(selection::shellPath(put ? file_ : r["get"].toString()));
    return c.join(' ');
}

void TransferPage::showCommand() {
    if (running() || plan_.isEmpty()) return;
    const QString c = command();
    if (!lcd_->toPlainText().endsWith("$ " + c)) say("$ " + c);
    QGuiApplication::clipboard()->setText(c);
    emit status("The command was copied");
}
