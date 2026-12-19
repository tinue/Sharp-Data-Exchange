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
#include <QUrl>
#include <QVBoxLayout>

#include "Library.hpp"
#include "Links.hpp"
#include "Place.hpp"
#include "Selection.hpp"
#include "Theme.hpp"
#include "Widgets.hpp"

namespace {

constexpr int kRecent = 10;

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

// ── The five panels ───────────────────────────────────────────────────────

TransferPage::TransferPage(Direction direction, Links* links, QWidget* parent)
    : QWidget(parent), direction_(direction), links_(links) {
    setObjectName("central");
    setAttribute(Qt::WA_StyledBackground);
    setAcceptDrops(true);

    auto* v = new QVBoxLayout(this);
    v->setContentsMargins(14, 8, 14, 8);
    v->setSpacing(6);
    auto* above = new QHBoxLayout;
    above->setSpacing(12);
    choices_ = {filePanel(), channelPanel(), computerPanel()};
    above->addWidget(choices_[0], 10);
    above->addWidget(choices_[1], 12);
    above->addWidget(choices_[2], 10);
    v->addLayout(above, 0);
    auto* below = new QHBoxLayout;
    below->setSpacing(12);
    steps_ = stepsPanel();
    below->addWidget(steps_, 1);
    below->addWidget(transferPanel(), 1);
    v->addLayout(below, 1);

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
    p->setMinimumWidth(270);
    auto* v = new QVBoxLayout(p);
    v->setContentsMargins(10, 14, 10, 10);
    v->setSpacing(8);

    auto* box = new QFrame;
    box->setObjectName("file");
    box->setFixedHeight(58);
    auto* b = new QVBoxLayout(box);
    b->setContentsMargins(12, 10, 12, 10);
    b->setSpacing(2);
    fileName_ = new Elided("step", theme::mono(14, QFont::DemiBold));
    fileFolder_ = new Elided("small", theme::body(12));
    b->addWidget(fileName_);
    b->addWidget(fileFolder_);
    v->addWidget(box);

    auto* h = new QHBoxLayout;
    QPushButton* browse = button(put ? "Choose file…" : "Choose folder…");
    connect(browse, &QPushButton::clicked, this, &TransferPage::choose);
    recentBox_ = new QComboBox;
    recentBox_->setAccessibleName(put ? "Recent files" : "Recent folders");
    recentBox_->setPlaceholderText("Recent");
    recentBox_->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
    connect(recentBox_, &QComboBox::activated, this, [this](int i) {
        const QString path = recentBox_->itemData(i).toString();
        if (direction_ == Put) setFile(path);
        else setFolder(path);
    });
    h->addWidget(browse);
    h->addWidget(recentBox_, 1);
    v->addLayout(h);

    if (put) {
        auto* grid = new QGridLayout;
        grid->setHorizontalSpacing(10);
        grid->setVerticalSpacing(4);
        grid->setColumnStretch(1, 1);
        int row = 0;
        for (const auto& [l, name] : {std::pair{&holds_, "Holds"}, std::pair{&fits_, "Fits"}, std::pair{&sends_, "Sends"}}) {
            auto* k = label("small", theme::body(12));
            k->setText(name);
            k->setAlignment(Qt::AlignTop);
            *l = label("step", theme::body(12));
            (*l)->setAccessibleName(name);
            (*l)->setAlignment(Qt::AlignTop | Qt::AlignLeft);
            (*l)->setMinimumHeight(l == &sends_ ? 16 : 32);
            grid->addWidget(k, row, 0);
            grid->addWidget(*l, row++, 1);
        }
        v->addLayout(grid);
        v->addStretch(1);
        QLabel* kinds = note(2);
        kinds->setText("A listing, a tokenized program, machine code, a tape image, a cassette WAV or an .asm source.");
        v->addWidget(kinds);
    } else {
        auto* formats = new QButtonGroup(this);
        auto* cards = new QVBoxLayout;
        cards->setSpacing(3);
        v->setSpacing(6);
        v->addLayout(cards);
        const struct { const char *key, *title, *about; } all[] = {
            {"", "Listing", "BASIC as text, machine code as it is"},
            {"binary", "As received", "Tokenized, with its header"},
            {"wav", "Cassette WAV", "A clean recording, to play again"},
        };
        for (const auto& f : all) {
            auto* card = new OfferCard(f.title, f.about);
            card->setProperty("format", f.key);
            card->setChecked(!*f.key);
            formats->addButton(card);
            cards->addWidget(card);
            connect(card, &QAbstractButton::clicked, this, [this, key = QString(f.key)] {
                format_ = key;
                look();
            });
        }
        v->addStretch(1);
        QLabel* named = note(1);
        named->setText("Named as it was saved, else “unnamed”.");
        v->addWidget(named);
    }
    return p;
}

Panel* TransferPage::channelPanel() {
    auto* p = new Panel("Channel");
    p->setMinimumWidth(320);
    auto* v = new QVBoxLayout(p);
    v->setContentsMargins(10, 14, 10, 10);
    v->setSpacing(5);
    channelGroup_ = new QButtonGroup(this);
    settings_ = new QStackedWidget;
    settings_->setFixedHeight(40);   // the same for each channel

    for (const auto& [key, title] : {std::pair{"serial", "Serial cable"}, std::pair{"emulator", "Calc-U-1600"},
                                     std::pair{"audio", "Cassette (audio)"}}) {
        Channel c;
        c.key = key;
        c.card = new LinkCard(title);
        channelGroup_->addButton(c.card);
        v->addWidget(c.card);
        connect(c.card, &QAbstractButton::clicked, this, [this, k = c.key] {
            link_ = k;
            // The last choice wins: another computer if this one doesn't have the link.
            if (!device_.isEmpty() && !has(links_->computer(device_), k)) device_.clear();
            look();
        });

        // Its settings, on a page of their own.
        auto* page = new QWidget;
        auto* h = new QHBoxLayout(page);
        h->setContentsMargins(0, 4, 0, 0);
        if (c.key == "emulator") {
            socket_ = new Elided("small", theme::body(12));
            h->addWidget(socket_, 1);
        } else {
            const QString what = c.key == "serial" ? "Port" : direction_ == Put ? "Output" : "Input";
            c.port = new QComboBox;
            c.port->setAccessibleName(what);
            c.port->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
            auto* l = new QLabel(what);
            l->setBuddy(c.port);
            h->addWidget(l);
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
    v->addWidget(settings_);
    v->addStretch(1);
    return p;
}

Panel* TransferPage::computerPanel() {
    auto* p = new Panel("Pocket computer", Panel::Target);
    p->setMinimumWidth(270);
    auto* v = new QVBoxLayout(p);
    v->setContentsMargins(10, 14, 10, 10);
    v->setSpacing(8);
    plates_ = new Faceplates;
    plates_->setFixedHeight(120);
    v->addWidget(plates_);
    computer_ = new QComboBox;
    computer_->setAccessibleName("Pocket computer");
    v->addWidget(computer_);
    connect(computer_, &QComboBox::activated, this, [this](int i) {
        device_ = computer_->itemData(i).toString();
        if (!link_.isEmpty() && !has(links_->computer(device_), link_)) link_.clear();
        look();
    });
    why_ = note(3);
    v->addWidget(why_);
    v->addStretch(1);
    return p;
}

Panel* TransferPage::stepsPanel() {
    auto* p = new Panel("On the pocket computer");
    showSteps_ = new QCheckBox("Show these steps");
    showSteps_->setChecked(true);
    showSteps_->setObjectName("corner");
    p->setCorner(showSteps_);
    connect(showSteps_, &QCheckBox::toggled, this, &TransferPage::showSteps);
    auto* v = new QVBoxLayout(p);
    v->setContentsMargins(10, 14, 6, 8);
    auto* area = new QScrollArea;
    area->setObjectName("steps");
    area->setFrameShape(QFrame::NoFrame);
    area->setWidgetResizable(true);
    area->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    auto* list = new QWidget;
    auto* lv = new QVBoxLayout(list);
    lv->setContentsMargins(0, 0, 4, 0);
    rows_ = new QVBoxLayout;
    rows_->setSpacing(8);
    lv->addLayout(rows_);
    lv->addStretch(1);
    area->setWidget(list);
    v->addWidget(area);
    return p;
}

Panel* TransferPage::transferPanel() {
    auto* p = new Panel("Transfer");
    auto* v = new QVBoxLayout(p);
    v->setContentsMargins(10, 14, 10, 10);
    v->setSpacing(6);
    lcd_ = new QPlainTextEdit;
    lcd_->setObjectName("lcd");
    lcd_->setAccessibleName("Transfer log");
    lcd_->setReadOnly(true);
    lcd_->setTabChangesFocus(true);
    lcd_->setFont(theme::mono(12));
    lcd_->setMinimumHeight(46);
    v->addWidget(lcd_, 1);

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
    what_ = label("step", theme::body(12));
    what_->setWordWrap(false);
    count_ = new QLabel;
    count_->setFont(theme::mono(12));
    line->addWidget(what_, 1);
    line->addWidget(count_);
    v->addLayout(line);
    bar_ = new Meter(16);
    bar_->setAccessibleName("Progress");
    v->addWidget(bar_);
    result_ = new ResultBox;
    v->addWidget(result_);
    v->addSpacing(4);

    auto* h = new QHBoxLayout;
    go_ = button(startText(), "primary");
    connect(go_, &QPushButton::clicked, this, [this] { running() ? cancel() : start(); });
    h->addWidget(go_, 1);
    if (direction_ == Put) {
        dryRun_ = button("Dry run");
        dryRun_->setToolTip("Do everything but send");
        connect(dryRun_, &QPushButton::clicked, this, &TransferPage::dryRun);
        h->addWidget(dryRun_);
    }
    command_ = button("Show command");
    command_->setToolTip("The command of sde that does the same; it is copied too");
    connect(command_, &QPushButton::clicked, this, &TransferPage::showCommand);
    h->addWidget(command_);
    v->addLayout(h);
    return p;
}

// ── Choices ───────────────────────────────────────────────────────────────

void TransferPage::setFile(const QString& path) {
    if (running()) return;
    file_ = QFileInfo(path).absoluteFilePath();
    examined_ = {};
    recent_.removeAll(file_);
    recent_.prepend(file_);
    while (recent_.size() > kRecent) recent_.removeLast();
    showFile();
    look();
}

void TransferPage::setFolder(const QString& folder) {
    if (running()) return;
    folder_ = QDir::cleanPath(folder);
    recent_.removeAll(folder_);
    recent_.prepend(folder_);
    while (recent_.size() > kRecent) recent_.removeLast();
    showFile();
    look();
}

void TransferPage::choose() {
    if (running()) return;
    if (direction_ == Put) {
        const QString near = file_.isEmpty() ? QDir::homePath() : QFileInfo(file_).path();
        const QString f = QFileDialog::getOpenFileName(this, "Choose the file to send", near);
        if (!f.isEmpty()) setFile(f);
    } else {
        const QString d = QFileDialog::getExistingDirectory(this, "Choose the folder to save to", folder_);
        if (!d.isEmpty()) setFolder(d);
    }
}

static QString dropped(const QMimeData* data, bool folder) {
    const QList<QUrl> urls = data->urls();
    if (urls.size() != 1 || !urls.first().isLocalFile()) return {};
    const QFileInfo f(urls.first().toLocalFile());
    return (folder ? f.isDir() : f.isFile()) ? f.filePath() : QString();
}

void TransferPage::dragEnterEvent(QDragEnterEvent* e) {
    if (!running() && !dropped(e->mimeData(), direction_ == Get).isEmpty()) e->acceptProposedAction();
}

void TransferPage::dropEvent(QDropEvent* e) {
    const QString path = dropped(e->mimeData(), direction_ == Get);
    if (path.isEmpty()) return;
    e->acceptProposedAction();
    if (direction_ == Put) setFile(path);
    else setFolder(path);
}

void TransferPage::restore(const QSettings& s) {
    const bool put = direction_ == Put;
    recent_ = s.value(put ? "put/recent" : "get/recent").toStringList();
    recent_.removeIf([](const QString& f) { return !QFileInfo::exists(f); });
    showSteps_->setChecked(s.value(put ? "put/steps" : "get/steps", true).toBool());
    if (!put) setFolder(recent_.value(0, QDir::homePath()));
    else showFile();   // a file to send is chosen each time
}

void TransferPage::save(QSettings& s) const {
    const bool put = direction_ == Put;
    s.setValue(put ? "put/recent" : "get/recent", recent_);
    s.setValue(put ? "put/steps" : "get/steps", showSteps_->isChecked());
}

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

QJsonObject TransferPage::request() const {
    QJsonObject r;
    if (direction_ == Put) r["put"] = file_;
    else r["get"] = folder_;
    if (!device_.isEmpty()) r["device"] = device_;
    if (!link_.isEmpty()) r["link"] = link_;
    for (const Channel& c : channels_) {
        if (c.port && c.port->currentIndex() > 0 && c.key == link_) r["port"] = c.port->currentData().toString();
    }
    if (flow_ && link() == "serial") r["flow_control"] = *flow_;
    if (!format_.isEmpty()) r["format"] = format_;
    return r;
}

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
    const bool unreachable = error.isEmpty() && plan_.value("unreachable").isObject();
    if (unreachable) error = plan_.value("unreachable").toObject();
    ready_ = !plan_.isEmpty() && error.isEmpty();
    if (direction_ == Get && !plan_.isEmpty() && error.isEmpty())
        lines_ = {QString("%1 → %2 → %3").arg(computerName(), plan_.value("port_name").toString(), shownPath(folder_))};
    showFile();
    showChannels();
    showComputer();
    showSteps();
    reset();
    if (!error.isEmpty()) {
        result_->show(unreachable ? ResultBox::Warning : ResultBox::Error,
                      unreachable ? "Not connected" : direction_ == Put ? "This can't be sent" : "This can't be received", library::sentence(error) + '.');
        what_->setText("Not ready");
        lines_.removeAll(library::sentence(error));   // said below
        lcd_->setPlainText(lines_.join('\n'));
    }
    showButtons();
    QString s;
    if (direction_ == Put && file_.isEmpty()) s = "Choose a file to send";
    else if (ready_) s = direction_ == Put ? "Ready to send " + QFileInfo(file_).fileName() + " to the " + computerName()
                                           : "Ready to receive from the " + computerName();
    else if (!error.isEmpty()) s = result_->title();
    emit status(s);
}

void TransferPage::showFile() {
    const bool put = direction_ == Put;
    const QFileInfo f(put ? file_ : folder_);
    if (put && file_.isEmpty()) {
        fileName_->setText("No file chosen");
        fileFolder_->setText("Drop a file here");
    } else {
        const QString name = f.fileName().isEmpty() ? f.filePath() : f.fileName();
        fileName_->setText(name);
        fileFolder_->setText(shownPath(f.path()));
    }
    fileName_->setToolTip(f.filePath());
    recentBox_->clear();
    for (const QString& r : std::as_const(recent_)) {
        recentBox_->addItem(put ? QFileInfo(r).fileName() : shownPath(r), r);
        recentBox_->setItemData(recentBox_->count() - 1, shownPath(r), Qt::ToolTipRole);
    }
    recentBox_->setCurrentIndex(-1);
    recentBox_->setEnabled(!recent_.isEmpty());
    if (!put) return;

    holds_->setText(library::sentence(examined_.value("kind")));
    QStringList names;
    for (const QJsonValue& d : examined_.value("devices").toArray()) names.append(d["name"].toString());
    fits_->setText(names.join(", "));
    const QJsonObject tried = dry_.value("report").toArray().last().toObject()["values"].toObject();
    QString what;
    if (tried.contains("seconds")) what = QString("A tape of %1 s").arg(tried["seconds"].toDouble(), 0, 'f', 1);
    else if (tried.contains("lines")) what = QString("%1 lines of text").arg(tried["lines"].toInt());
    else if (tried.contains("bytes")) what = bytes(tried["bytes"].toInt());
    if (tried.contains("address")) what += ", loaded at " + tried["address"].toString();
    sends_->setText(what);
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
                const bool there = c.key == "serial" ? d["port"].isString() : c.key == "audio" || d["emulator"].toBool();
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

void TransferPage::showComputer() {
    const QString key = plan_.value("device").toString();
    QJsonArray those = direction_ == Put && file_.isEmpty() ? QJsonArray() : fits();
    computer_->clear();
    for (const QJsonValue& c : those) computer_->addItem(c["name"].toString(), c["key"].toString());
    if (!key.isEmpty() && computer_->findData(key) < 0) computer_->addItem(nameOf(key), key);
    computer_->setCurrentIndex(computer_->findData(key));
    computer_->setEnabled(computer_->count() > 1);
    computer_->setToolTip(computer_->count() == 1 ? "The file decides the pocket computer" : "");
    plates_->show(key.isEmpty() ? QList<Faceplates::Plate>() : QList<Faceplates::Plate>{{key, nameOf(key)}});
    QString why;
    if (key.isEmpty()) why = direction_ == Put && file_.isEmpty() ? "Shown when a file is chosen." : "";
    else if (direction_ == Put) why = QFileInfo(file_).fileName() + ": " + library::text(plan_.value("device_why")) + '.';
    else why = nameOf(key) + " (" + library::text(plan_.value("device_why")) + "). It must be the one that sends.";
    if (!device_.isEmpty()) why = "Chosen here.";
    why_->setText(why);
    steps_->setTitle(key.isEmpty() ? "On the pocket computer" : "On the " + nameOf(key));
}

void TransferPage::showSteps() {
    while (QLayoutItem* i = rows_->takeAt(0)) {
        delete i->widget();
        delete i;
    }
    const QJsonArray steps = plan_.value("steps").toArray();
    if (steps.isEmpty() || !showSteps_->isChecked()) return;
    int n = 0;
    const auto row = [&](const QString& text, const QStringList& typed = {}, const QString& more = {}) {
        auto* w = new QWidget;
        auto* g = new QGridLayout(w);
        g->setContentsMargins(0, 0, 0, 0);
        g->setHorizontalSpacing(10);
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
        g->addWidget(t, 0, 1);
        if (!typed.isEmpty()) {
            QLabel* l = label("lcd", theme::mono(12));
            l->setText(typed.join('\n'));
            l->setTextInteractionFlags(Qt::TextSelectableByMouse);
            g->addWidget(l, 1, 1);
        }
        if (!more.isEmpty()) {
            QLabel* l = label("small", theme::body(12));
            l->setText(more);
            g->addWidget(l, 2, 1);
        }
        rows_->addWidget(w);
    };
    const bool put = direction_ == Put;
    for (const QJsonValue& s : steps) {
        const QString action = s["action"].toString(), text = s["text"].toString();
        QStringList typed;
        for (const QJsonValue& l : s["typed"].toArray()) typed.append(l.toString());
        if (action == "connect") row("Connect " + text + '.');
        else if (action == "set-up") row("Set up the port (after each power-on):", typed);
        else {
            if (!put) row("Press Start listening here first.");
            row(put ? "Type the load command, then wait:" : "Then save on the pocket computer:", typed,
                text.isEmpty() ? "" : put ? text : "Or: " + text);
        }
    }
    if (put) row(link() == "audio" ? "Press Send here: the tape plays." : "Press Send here.");
}

QString TransferPage::startText() const {
    if (direction_ == Put) return state_ == Done || state_ == Cancelled ? "Send again" : state_ == Failed ? "Try again" : "Send";
    return state_ == Idle || state_ == Running ? "Start listening" : "Listen again";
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
    what_->setText(direction_ == Put ? "Nothing sent yet" : "Not started");
    count_->clear();
}

void TransferPage::say(const QString& line) { lcd_->appendPlainText(line); }

void TransferPage::start() {
    if (!canStart()) return;
    reset();
    state_ = Running;
    what_->setText(direction_ == Put ? "Sending" : "Waiting for the " + computerName());
    showButtons();
    links_->pause(true);
    emit status(direction_ == Put ? QString("Sending %1 to the %2…").arg(QFileInfo(file_).fileName(), computerName())
                                  : "Waiting for the " + computerName() + "…");

    // Exactly what is shown: the same computer and channel, whatever was unplugged since.
    QJsonObject r = request();
    r["device"] = plan_.value("device");
    r["link"] = plan_.value("link");
    // Received into a folder of its own, so that nothing half-done or unasked lands in the user's.
    std::shared_ptr<QTemporaryDir> into;
    if (direction_ == Get) {
        into = std::make_shared<QTemporaryDir>();
        r["get"] = into->path();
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
    const QString file = QFileInfo(file_).fileName();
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
    for (const QString& n : std::as_const(saved)) say("Saved " + n);
    if (failed.isEmpty()) {
        result_->show(ResultBox::Good, "Saved " + saved.join(", "), "In " + shownPath(folder_) + '.');
        emit status(saved.join(", ") + " saved");
    } else {
        // Not lost: it stays where it was received until it can be saved.
        QMessageBox::warning(this, "Get", failed.join(", ") + " can't be written to " + shownPath(folder_) + ". Choose another folder.");
        const QString d = QFileDialog::getExistingDirectory(this, "Choose the folder to save to", QDir::homePath());
        if (!d.isEmpty()) {
            folder_ = d;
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
    if (!format_.isEmpty()) add("-f", format_);
    if (r.contains("flow_control")) {
        if (!r["flow_control"].toBool()) c.append("--no-flowcontrol");
        else if (!links_->computer(device)["flow_control"].toBool()) c.append("--set no-flowcontrol=false");
    }
    c.append(selection::shellPath(put ? file_ : folder_));
    return c.join(' ');
}

void TransferPage::showCommand() {
    if (running() || plan_.isEmpty()) return;
    const QString c = command();
    if (!lcd_->toPlainText().endsWith("$ " + c)) say("$ " + c);
    QGuiApplication::clipboard()->setText(c);
    emit status("The command was copied");
}
