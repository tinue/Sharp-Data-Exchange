#include "Settings.hpp"

#include <QButtonGroup>
#include <QCheckBox>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QFileDialog>
#include <QGridLayout>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QMouseEvent>
#include <QPainter>
#include <QPushButton>
#include <QRadioButton>
#include <QScrollArea>
#include <QStackedWidget>
#include <QVBoxLayout>

#include "Library.hpp"
#include "Links.hpp"
#include "Place.hpp"
#include "Theme.hpp"

namespace {

QString linkName(const QString& link, const QString& computer) {
    if (link == "serial") return computer == "pc1500" ? "Serial (CE-158)" : "Serial";
    return link == "audio" ? "Cassette" : Links::nameOf(link);
}

using library::strings;
QStringList words(const QString& list) { return list.split(", ", Qt::SkipEmptyParts); }

QLabel* small(const QString& text) {
    QLabel* l = label("small", theme::body(12));
    l->setText(text);
    return l;
}

// A line of a table: every other one darker, the current one tinted.
class Line : public QWidget {
public:
    explicit Line(int row, std::function<void()> clicked = {}) : row_(row), clicked_(std::move(clicked)) {}
    void setCurrent(bool on) {
        current_ = on;
        update();
    }

protected:
    void paintEvent(QPaintEvent*) override {
        const auto& c = theme::colours();
        QPainter p(this);
        p.fillRect(rect(), row_ % 2 ? c.altRow : c.field);
        if (!current_) return;
        QColor tint = c.accent;
        tint.setAlphaF(0.2f);
        p.fillRect(rect(), tint);
    }
    void mousePressEvent(QMouseEvent* e) override {
        if (clicked_) clicked_();
        QWidget::mousePressEvent(e);
    }

private:
    int row_;
    bool current_ = false;
    std::function<void()> clicked_;
};

QWidget* tableHead(const QList<std::pair<QString, int>>& columns) {
    auto* w = new QWidget;
    w->setObjectName("tablehead");
    w->setAttribute(Qt::WA_StyledBackground);
    auto* h = new QHBoxLayout(w);
    h->setContentsMargins(8, 4, 8, 4);
    h->setSpacing(8);
    for (const auto& [text, width] : columns) {
        auto* l = new QLabel(text);
        l->setFont(theme::heading(11));
        if (width) l->setFixedWidth(width);
        h->addWidget(l, width ? 0 : 1);
    }
    return w;
}

std::pair<QFrame*, QVBoxLayout*> table() {
    auto* f = new QFrame;
    f->setObjectName("table");
    auto* v = new QVBoxLayout(f);
    v->setContentsMargins(1, 1, 1, 1);
    v->setSpacing(0);
    return {f, v};
}

// The first entry is the default; a stored one that isn't there now is listed too.
void fill(QComboBox* box, const QString& first, const QList<std::pair<QString, QString>>& names, const QString& stored) {
    const QSignalBlocker quiet(box);
    box->clear();
    box->addItem(first);
    for (const auto& [text, data] : names) box->addItem(text, data);
    int at = stored.isEmpty() ? 0 : box->findData(stored);
    if (at < 0) {
        // A setting may be a part of the name.
        QList<int> part;
        for (int i = 1; i < box->count(); ++i)
            if (box->itemData(i).toString().contains(stored, Qt::CaseInsensitive)) part.append(i);
        if (part.size() == 1) {
            at = part.first();
            box->setItemData(at, stored);
        } else {
            at = box->count();
            box->addItem(stored + " (not connected)", stored);
        }
    }
    box->setCurrentIndex(at);
    box->setToolTip(box->currentText());
}

// A letter in a square, as the key caps.
QIcon letter(const QString& text) {
    QIcon icon;
    for (const bool on : {false, true}) {
        QPixmap m(44, 44);
        m.setDevicePixelRatio(2);
        m.fill(Qt::transparent);
        QPainter p(&m);
        p.setRenderHint(QPainter::Antialiasing);
        p.setPen(Qt::NoPen);
        p.setBrush(QColor(on ? "#d4683a" : "#a7abb0"));
        p.drawRoundedRect(QRectF(0, 0, 22, 22), 5, 5);
        p.setPen(QColor(on ? "#151210" : "#161616"));
        p.setFont(theme::keycap(12));
        p.drawText(QRectF(0, 0, 22, 22), Qt::AlignCenter, text);
        p.end();
        icon.addPixmap(m, on ? QIcon::Selected : QIcon::Normal);
    }
    return icon;
}

QVBoxLayout* pageLayout(QWidget* page) {
    auto* v = new QVBoxLayout(page);
    v->setContentsMargins(0, 0, 0, 0);
    v->setSpacing(10);
    return v;
}

constexpr int kPortWidth = 196;

}  // namespace

// ── The application's own ─────────────────────────────────────────────────

OwnSettings OwnSettings::read(const QSettings& s) {
    OwnSettings o;
    o.appearance = s.value("window/appearance", o.appearance).toString();
    o.askDelete = s.value("convert/askDelete", o.askDelete).toBool();
    o.startHome = s.value("window/startHome", o.startHome).toBool();
    o.recent = qBound(1, s.value("window/recent", o.recent).toInt(), 50);
    o.levels = qBound(0, s.value("files/levels", o.levels).toInt(), 50);
    o.most = qBound(1, s.value("files/most", o.most).toInt(), 10000);
    o.commander = s.value("keys/commander", o.commander).toBool();
    return o;
}

void OwnSettings::write(QSettings& s) const {
    s.setValue("window/appearance", appearance);
    s.setValue("convert/askDelete", askDelete);
    s.setValue("window/startHome", startHome);
    s.setValue("window/recent", recent);
    s.setValue("files/levels", levels);
    s.setValue("files/most", most);
    s.setValue("keys/commander", commander);
}

// ── The dialog ────────────────────────────────────────────────────────────

SettingsDialog::SettingsDialog(const OwnSettings& own, const QStringList& recent, Links* links, QWidget* parent)
    : QDialog(parent), own_(own), recent_(recent), links_(links), connected_(links->now()) {
    setObjectName("settings");
    setWindowTitle("Settings");
    setMinimumSize(1100, 650);
    resize(1120, 720);
    now_ = library::trySettings({});

    auto* all = new QHBoxLayout(this);
    all->setContentsMargins(0, 0, 0, 0);
    all->setSpacing(0);

    // The pages, and what the marks mean.
    auto* side = new QVBoxLayout;
    side->setSpacing(0);
    pages_ = new QListWidget;
    pages_->setObjectName("pages");
    pages_->setAccessibleName("Settings pages");
    pages_->setFixedWidth(210);
    pages_->setIconSize({22, 22});
    pages_->setSpacing(1);
    pages_->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    pages_->setFont(theme::body(13, QFont::Medium));
    side->addWidget(pages_, 1);
    auto* legend = new QWidget;
    legend->setObjectName("legendbox");
    legend->setAttribute(Qt::WA_StyledBackground);
    legend->setFixedWidth(210);
    auto* marks = new QGridLayout(legend);
    marks->setContentsMargins(14, 8, 8, 14);
    marks->setHorizontalSpacing(6);
    marks->setVerticalSpacing(4);
    marks->setColumnStretch(1, 1);
    const struct { Origin::Kind kind; const char *chip, *text; } kinds[] = {
        {Origin::Shared, "SDERC", "in ~/.sderc, shared with sde"},
        {Origin::Computer, "PC-1600", "for one machine only"},
        {Origin::BuiltIn, "BUILT-IN", "default, not stored"},
        {Origin::Own, "GUI", "this app only"},
    };
    for (const auto& k : kinds) {
        auto* o = new Origin;
        o->show(k.kind, k.chip, false);
        const int row = marks->rowCount();
        marks->addWidget(o, row, 0, Qt::AlignLeft | Qt::AlignTop);
        QLabel* l = small(k.text);
        l->setFont(theme::body(11));
        marks->addWidget(l, row, 1);
    }
    side->addWidget(legend);
    all->addLayout(side);

    auto* v = new QVBoxLayout;
    v->setContentsMargins(20, 16, 20, 14);
    v->setSpacing(12);
    all->addLayout(v, 1);
    auto* head = new QHBoxLayout;
    title_ = new QLabel;
    title_->setFont(theme::heading(20));
    hint_ = small({});
    hint_->setWordWrap(false);
    head->addWidget(title_);
    head->addStretch(1);
    head->addWidget(hint_, 0, Qt::AlignBottom);
    v->addLayout(head);

    stack_ = new QStackedWidget;
    const struct { const char *name, *about; QWidget* page; } five[] = {
        {"General", "How the application behaves", generalPage()},
        {"Machines", "Which machine a file is for, and how each is reached", machinesPage()},
        {"Links and devices", "Ports, audio and the emulator", devicesPage()},
        {"Folders", "Host drives, the list of files and recent folders", foldersPage()},
        {"Keyboard", "Shortcuts of the menus", keyboardPage()},
    };
    for (const auto& p : five) {
        auto* i = new QListWidgetItem(p.name, pages_);
        i->setData(Qt::UserRole, p.about);
        i->setSizeHint({190, 36});
        i->setIcon(letter(QString(p.name).left(1)));
        auto* scroll = new QScrollArea;   // only where the fonts are larger than expected
        scroll->setObjectName("offers");
        scroll->setFrameShape(QFrame::NoFrame);
        scroll->setWidgetResizable(true);
        scroll->setWidget(p.page);
        stack_->addWidget(scroll);
    }
    v->addWidget(stack_, 1);
    connect(pages_, &QListWidget::currentRowChanged, this, [this](int i) {
        stack_->setCurrentIndex(i);
        title_->setText(pages_->item(i)->text());
        hint_->setText(pages_->item(i)->data(Qt::UserRole).toString());
        level(false);
    });

    problem_ = label("warning", theme::body(12));
    problem_->hide();
    v->addWidget(problem_);
    auto* rule = new QFrame;
    rule->setObjectName("rule");
    rule->setFixedHeight(1);
    v->addWidget(rule);
    auto* foot = new QHBoxLayout;
    QLabel* shared = small("~/.sderc is shared with the sde command line; a value set there shows up here.");
    shared->setToolTip(now_["path"].toString());
    foot->addWidget(shared, 1);
    auto* defaults = button("Restore defaults");
    defaults->setToolTip("Of this page. Nothing is stored before OK.");
    auto* cancel = button("Cancel");
    auto* ok = button("OK", "primary");
    ok->setStyleSheet("min-height: 26px;");
    for (QPushButton* b : {defaults, cancel}) b->setAutoDefault(false);
    ok->setDefault(true);
    connect(defaults, &QPushButton::clicked, this, &SettingsDialog::restoreDefaults);
    connect(cancel, &QPushButton::clicked, this, &QDialog::reject);
    connect(ok, &QPushButton::clicked, this, &SettingsDialog::accept);
    for (QPushButton* b : {defaults, cancel, ok}) foot->addWidget(b);
    v->addLayout(foot);
    // Enter in a field ends the editing; only OK closes the dialog.
    for (QPushButton* b : findChildren<QPushButton*>())
        if (b != ok) b->setAutoDefault(false);

    // macOS: their frames are what is aligned.
    for (QWidget* w : findChildren<QWidget*>())
        if (qobject_cast<QPushButton*>(w) || qobject_cast<QComboBox*>(w) || qobject_cast<QGroupBox*>(w)) w->setAttribute(Qt::WA_LayoutUsesWidgetRect);

    connect(links_, &Links::changed, this, &SettingsDialog::ask);
    showPage(General);
    if (now_["ok"].toBool()) {
        QStringList ignored;
        for (const QJsonValue& p : now_["problems"].toArray()) ignored.append(library::sentence(p));
        say(ignored.join('\n'));
    } else {
        // Unreadable: it must not be written over.
        say(library::sentence(now_["error"]));
        ok->setEnabled(false);
        stack_->setEnabled(false);
        defaults->setEnabled(false);
    }
    showAll();
}

void SettingsDialog::showPage(Page page) { pages_->setCurrentRow(page); }

void SettingsDialog::say(const QString& problem) {
    problem_->setText(problem);
    problem_->setVisible(!problem.isEmpty());
}

QStringList SettingsDialog::keys() const {
    QStringList all;
    for (const QJsonValue& c : now_["computers"].toArray()) all.append(c["key"].toString());
    return all;
}

QJsonObject SettingsDialog::computer(const QString& key) const {
    for (const QJsonValue& c : now_["computers"].toArray())
        if (c["key"] == key) return c.toObject();
    return {};
}

void SettingsDialog::change(const QString& key, const QJsonValue& value) { change(QJsonObject{{key, value}}); }

// A change the library refuses is not made: the fields show the value from before.
void SettingsDialog::change(const QJsonObject& several) {
    QJsonObject changes = changes_;
    for (auto i = several.begin(); i != several.end(); ++i) changes[i.key()] = i.value();
    const QJsonObject a = library::trySettings(changes);
    if (a["ok"].toBool()) {
        changes_ = changes;
        now_ = a;
        say({});
    } else {
        say(library::sentence(a["error"]));
    }
    showAll();
}

void SettingsDialog::ask() {
    const QString text = now_["text"].toString();
    asking_.start([this, text](const Jobs::Task& task) {
        const QJsonObject a = library::links(text);
        task.post([this, a] {
            if (a == connected_) return;   // a list may be open
            connected_ = a;
            showMachines();
            showDevices();
        });
    });
}

void SettingsDialog::showAll() {
    for (const auto& f : std::as_const(refresh_)) f();
    showMachines();
    showDevices();
    showFolders();
    showOrigins();
    ask();
}

Origin* SettingsDialog::origin(const QString& key) {
    auto* o = new Origin;
    origins_.append({key, o});
    connect(o, &Origin::reset, this, [this, key] { change(key, QJsonValue::Null); });
    return o;
}

Origin* SettingsDialog::ownOrigin(std::function<bool()> changed, std::function<void()> reset) {
    auto* o = new Origin;
    ownOrigins_.append({std::move(changed), o});
    connect(o, &Origin::reset, this, [this, reset = std::move(reset)] {
        reset();
        for (const auto& f : std::as_const(refresh_)) f();
        showOrigins();
    });
    return o;
}

void SettingsDialog::showOrigins() {
    for (const auto& [key, o] : std::as_const(origins_)) {
        const bool stored = setting(key)["from"].isString();
        o->show(stored ? Origin::Shared : Origin::BuiltIn, stored ? "SDERC" : "BUILT-IN", stored);
    }
    for (const auto& [changed, o] : std::as_const(ownOrigins_)) o->show(Origin::Own, "GUI", changed());
}

QStringList SettingsDialog::pageKeys(Page page) const {
    switch (page) {
    case General: return {"eol"};
    case Machines: {
        QStringList all{"device", "detect.device", "detect.extension"};
        for (const QString& c : keys())
            for (const char* k : {"link", "port", "no-flowcontrol"}) all.append(c + '.' + k);
        return all;
    }
    case Devices: return {"audio.output", "audio.input", "emulator.dir"};
    case Folders: return {"host.ce1600f", "host.ce140f"};
    case Keyboard: break;
    }
    return {};
}

void SettingsDialog::restoreDefaults() {
    const Page page = Page(stack_->currentIndex());
    const OwnSettings fresh;
    if (page == General) {
        own_.appearance = fresh.appearance;
        own_.askDelete = fresh.askDelete;
        own_.startHome = fresh.startHome;
    } else if (page == Folders) {
        own_.recent = fresh.recent;
        own_.levels = fresh.levels;
        own_.most = fresh.most;
    } else if (page == Keyboard) {
        own_.commander = fresh.commander;
    }
    QJsonObject all;
    for (const QString& k : pageKeys(page)) all[k] = QJsonValue::Null;
    change(all);
}

void SettingsDialog::accept() {
    // A field that still has the cursor takes its value first.
    if (!now_["ok"].toBool()) return;
    for (const auto& take : std::as_const(typed_)) take();
    if (!changes_.isEmpty()) {
        const QJsonObject a = library::storeSettings(changes_);
        if (!a["ok"].toBool()) return say(library::sentence(a["error"]));
    }
    QDialog::accept();
}

// ── General ───────────────────────────────────────────────────────────────

QWidget* SettingsDialog::generalPage() {
    auto* page = new QWidget;
    QVBoxLayout* v = pageLayout(page);
    auto* panel = new Panel("Behaviour");
    auto* g = new QGridLayout(panel);
    g->setContentsMargins(12, 10, 12, 12);
    g->setHorizontalSpacing(12);
    g->setVerticalSpacing(8);
    g->setColumnMinimumWidth(0, 200);
    g->setColumnStretch(2, 1);
    const auto line = [&](const QString& name, QWidget* field, const QString& note, Origin* o) {
        const int r = g->rowCount();
        field->setAccessibleName(name);
        auto* l = new QLabel(name);
        l->setBuddy(field);
        g->addWidget(l, r, 0);
        g->addWidget(field, r, 1);
        g->addWidget(small(note), r, 2);
        g->addWidget(o, r, 3, Qt::AlignLeft);
        g->setRowMinimumHeight(r, 30);
    };
    const auto combo = [&](const QList<std::pair<QString, QString>>& all, auto get, auto set) {
        auto* c = new QComboBox;
        c->setMinimumWidth(230);
        for (const auto& [text, data] : all) c->addItem(text, data);
        refresh_.append([c, get] { c->setCurrentIndex(qMax(0, c->findData(get()))); });
        connect(c, &QComboBox::activated, this, [c, set] { set(c->currentData().toString()); });
        return c;
    };
    line("Appearance",
         combo({{"Follow the system", "system"}, {"Light", "light"}, {"Dark", "dark"}}, [this] { return own_.appearance; },
               [this](const QString& s) { own_.appearance = s; showOrigins(); }),
         "", ownOrigin(&OwnSettings::appearance));
    line("At start, open",
         combo({{"The folders of the last session", "last"}, {"The home folder", "home"}},
               [this] { return QString(own_.startHome ? "home" : "last"); },
               [this](const QString& s) { own_.startHome = s == "home"; showOrigins(); }),
         "", ownOrigin(&OwnSettings::startHome));
    auto* ask = new QCheckBox("Also for a single file");
    refresh_.append([this, ask] { ask->setChecked(own_.askDelete); });
    connect(ask, &QCheckBox::clicked, this, [this](bool on) { own_.askDelete = on; showOrigins(); });
    line("Ask before deleting", ask, "Several files, and files on a floppy image, always ask. Files in a folder go to the trash.",
         ownOrigin(&OwnSettings::askDelete));
    line("Line ends of listings",
         combo({{"As on this computer", "auto"}, {"LF", "lf"}, {"CR LF", "crlf"}, {"CR", "cr"}}, [this] { return value("eol"); },
               [this](const QString& s) { change("eol", s); }),
         "Of the BASIC listings that are written", origin("eol"));
    v->addWidget(panel);
    v->addStretch(1);
    return page;
}

// ── Machines ──────────────────────────────────────────────────────────────

QWidget* SettingsDialog::machinesPage() {
    auto* page = new QWidget;
    QVBoxLayout* v = pageLayout(page);
    auto* top = new QHBoxLayout;
    top->setSpacing(14);
    v->addLayout(top);

    auto* order = new Panel("Order of preference");
    order->setCorner(origin("device"));
    auto* o = new QVBoxLayout(order);
    o->setContentsMargins(12, 10, 12, 12);
    o->addWidget(small("When a file fits several machines, the first one still possible wins. Unticked machines are never picked by themselves."));
    order_ = new OrderList;
    order_->setAccessibleName("Machines in order");
    order_->setFixedHeight(int(keys().size()) * 35 + 4);
    order_->setMinimumWidth(240);
    o->addWidget(order_);
    auto* moves = new QHBoxLayout;
    auto* up = button("↑ Up");
    auto* down = button("↓ Down");
    auto* built = button("Built-in order");
    connect(up, &QPushButton::clicked, this, [this] { order_->move(-1); });
    connect(down, &QPushButton::clicked, this, [this] { order_->move(1); });
    connect(built, &QPushButton::clicked, this, [this] { change("device", QJsonValue::Null); });
    moves->addWidget(up);
    moves->addWidget(down);
    moves->addStretch(1);
    moves->addWidget(built);
    o->addLayout(moves);
    o->addStretch(1);
    top->addWidget(order, 4);
    connect(order_, &OrderList::edited, this, [this] { change("device", order_->ticked().join(", ")); });

    auto* each = new Panel("Per machine");
    auto* e = new QVBoxLayout(each);
    e->setContentsMargins(12, 10, 12, 12);
    auto [frame, lines] = table();
    lines->addWidget(tableHead({{"Machine", 62}, {"Links", 0}, {"Serial port", kPortWidth}, {"RTS/CTS", 58}}));
    for (const QString& key : keys()) {
        const QJsonObject m = computer(key);
        const bool serial = strings(m["links"]).contains("serial");
        const QString name = m["name"].toString();
        Row row;
        row.key = key;
        auto* line = new Line(int(rows_.size()), [this, key] {
            for (int i = 0; i < order_->count(); ++i)
                if (order_->item(i)->text() == computer(key)["name"].toString()) return order_->setCurrentRow(i);
        });
        row.line = line;
        auto* h = new QHBoxLayout(line);
        h->setContentsMargins(8, 3, 8, 3);
        h->setSpacing(8);
        auto* title = new QLabel(name);
        title->setFont(theme::body(13, QFont::DemiBold));
        title->setFixedWidth(62);
        h->addWidget(title);
        row.links = new Chips;
        row.links->setMinimumWidth(130);
        h->addWidget(row.links, 1);
        if (serial) {
            row.port = new QComboBox;
            row.port->setFixedWidth(kPortWidth);
            row.port->setFont(theme::mono(11));
            row.port->setAccessibleName("Serial port of the " + name);
            connect(row.port, &QComboBox::activated, this, [this, key, box = row.port](int i) {
                change(key + ".port", i ? box->currentData().toJsonValue() : QJsonValue(QJsonValue::Null));
            });
            h->addWidget(row.port);
        } else {
            QLabel* none = small("— (no serial port)");
            none->setFixedWidth(kPortWidth);
            h->addWidget(none);
        }
        if (m["flow_control"].toBool()) {
            row.flow = new QCheckBox;
            row.flow->setAccessibleName("RTS/CTS for the " + name);
            row.flow->setToolTip("The cable has working handshake lines");
            connect(row.flow, &QCheckBox::clicked, this, [this, key](bool on) { change(key + ".no-flowcontrol", on ? "false" : "true"); });
            auto* cell = new QWidget;   // a checkbox reports another width than it has
            cell->setFixedWidth(58);
            auto* in = new QHBoxLayout(cell);
            in->setContentsMargins(0, 0, 0, 0);
            in->addWidget(row.flow, 0, Qt::AlignLeft);
            h->addWidget(cell);
        } else {
            QLabel* none = small("—");
            none->setFixedWidth(58);
            h->addWidget(none);
        }
        rows_.append(row);
        lines->addWidget(line);
    }
    e->addWidget(frame);
    e->addWidget(small("Ports and links set here are stored for one machine; orange marks them. A port assigned to a machine tells which machine is connected."));
    editLinks_ = button("Edit links of the selected machine…");
    connect(editLinks_, &QPushButton::clicked, this, &SettingsDialog::editLinks);
    e->addWidget(editLinks_, 0, Qt::AlignLeft);
    e->addStretch(1);
    top->addWidget(each, 5);
    connect(order_, &QListWidget::currentRowChanged, this, &SettingsDialog::showCurrent);

    auto* detect = new Panel("Detection");
    detect->setCorner(origin("detect.device"));
    auto* both = new QVBoxLayout(detect);
    both->setContentsMargins(12, 10, 12, 12);
    auto* d = new QHBoxLayout;
    d->setSpacing(16);
    both->addLayout(d);
    d->addWidget(new QLabel("Clues that rule machines out:"));
    const QHash<QString, QString> names{{"keywords", "Keywords"}, {"characters", "Characters"}, {"structure", "Structure"},
                                        {"ports", "Ports"}, {"cpu", "CPU of bare machine code"}};
    auto boxes = std::make_shared<QList<std::pair<QString, QCheckBox*>>>();
    for (const QString& w : strings(setting("detect.device")["words"])) {
        auto* b = new QCheckBox(names.value(w, w));
        boxes->append({w, b});
        d->addWidget(b);
        connect(b, &QCheckBox::clicked, this, [this, boxes] {
            QStringList on;
            for (const auto& [word, box] : std::as_const(*boxes))
                if (box->isChecked()) on.append(word);
            change("detect.device", on.join(", "));
        });
    }
    refresh_.append([this, boxes] {
        const QStringList on = words(value("detect.device"));
        for (const auto& [word, box] : std::as_const(*boxes)) box->setChecked(on.contains(word));
    });
    d->addStretch(1);
    auto* trust = new QCheckBox("Trust the extension first");
    trust->setToolTip("Off: a file’s content alone says what it is");
    connect(trust, &QCheckBox::clicked, this, [this](bool on) { change("detect.extension", on ? "on" : "off"); });
    refresh_.append([this, trust] { trust->setChecked(value("detect.extension") == "on"); });
    both->addWidget(trust);
    v->addWidget(detect);
    v->addStretch(1);
    return page;
}

void SettingsDialog::showMachines() {
    const auto linkNames = [this](const QString& key) {
        QStringList all;
        for (const QString& l : strings(computer(key)["used"])) all.append(linkName(l, key));
        return all;
    };
    QList<OrderList::Entry> entries;
    QStringList listed;
    const auto entry = [&](const QString& word, const QString& key, const QString& name, bool on) {
        QStringList note = linkNames(key);
        const QStringList also = strings(computer(key)["aliases"]);
        // The name as the file has it, or the other names this computer goes by.
        if (word != key) note.append("as " + word);
        else if (!also.isEmpty() && key != "pc1500") note.append("also " + QString(also.first()).toUpper().replace("PC", "PC-"));
        entries.append({word, name, note.join(", "), key, on});
        listed.append(key);
    };
    for (const QJsonValue& m : now_["order"].toArray()) entry(m["word"].toString(), m["key"].toString(), m["name"].toString(), true);
    for (const QJsonValue& m : now_["computers"].toArray())
        if (const QString key = m["key"].toString(); !listed.contains(key)) entry(key, key, m["name"].toString(), false);
    const QString chosen = order_->currentKey();
    {
        // Not while the list itself says that the current one changed.
        const QSignalBlocker quiet(order_);
        order_->show(entries);
        if (!chosen.isEmpty()) order_->select(chosen);
    }

    QList<std::pair<QString, QString>> ports;
    for (const QJsonValue& p : connected_["ports"].toArray()) ports.append({p["name"].toString(), p["name"].toString()});
    for (const Row& r : std::as_const(rows_)) {
        const QJsonObject m = computer(r.key);
        r.links->show(linkNames(r.key), setting(r.key + ".link")["from"] == r.key + ".link");
        if (r.port) {
            const bool own = setting(r.key + ".port")["from"] == r.key + ".port";
            fill(r.port, "automatic", ports, value(r.key + ".port"));
            r.port->setProperty("own", own);
            r.port->setFont(theme::mono(11, own ? QFont::DemiBold : QFont::Normal));
        }
        if (r.flow) r.flow->setChecked(value(r.key + ".no-flowcontrol") != "true");
    }
    showCurrent();
}

void SettingsDialog::showCurrent() {
    const QString current = order_->currentItem() ? order_->currentItem()->text() : QString();
    bool several = false;
    for (const Row& r : std::as_const(rows_)) {
        const QJsonObject m = computer(r.key);
        static_cast<Line*>(r.line)->setCurrent(m["name"] == current);
        if (m["name"] == current) several = m["links"].toArray().size() > 1;
    }
    editLinks_->setEnabled(several);
}

void SettingsDialog::editLinks() {
    QString key;
    for (const Row& r : std::as_const(rows_))
        if (computer(r.key)["name"] == order_->currentItem()->text()) key = r.key;
    if (key.isEmpty()) return;
    const QString name = computer(key)["name"].toString();
    QDialog d(this);
    d.setWindowTitle("Links of the " + name);
    auto* v = new QVBoxLayout(&d);
    v->addWidget(small("The first link that is there is used. Unticked ones are never used by themselves."));
    auto* list = new OrderList;
    list->setAccessibleName("Links in order");
    QList<OrderList::Entry> entries;
    const QStringList used = strings(computer(key)["used"]);
    QStringList all = used;
    for (const QString& l : strings(computer(key)["links"]))
        if (!all.contains(l)) all.append(l);
    for (const QString& l : std::as_const(all)) entries.append({l, linkName(l, key), "", "", used.contains(l)});
    list->show(entries);
    list->setFixedHeight(30 * int(all.size()) + 4);
    list->setMinimumWidth(340);
    v->addWidget(list);
    auto* h = new QHBoxLayout;
    auto* up = button("↑ Up");
    auto* down = button("↓ Down");
    auto* built = button("Built-in");
    h->addWidget(up);
    h->addWidget(down);
    h->addStretch(1);
    h->addWidget(built);
    v->addLayout(h);
    auto* box = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
    v->addWidget(box);
    bool reset = false;
    connect(up, &QPushButton::clicked, list, [list] { list->move(-1); });
    connect(down, &QPushButton::clicked, list, [list] { list->move(1); });
    connect(built, &QPushButton::clicked, &d, [&] {
        reset = true;
        d.accept();
    });
    const auto usable = [=] { box->button(QDialogButtonBox::Ok)->setEnabled(!list->ticked().isEmpty()); };
    connect(list, &OrderList::edited, box, usable);
    connect(box, &QDialogButtonBox::accepted, &d, &QDialog::accept);
    connect(box, &QDialogButtonBox::rejected, &d, &QDialog::reject);
    if (d.exec() != QDialog::Accepted) return;
    change(key + ".link", reset ? QJsonValue(QJsonValue::Null) : QJsonValue(list->ticked().join(", ")));
}

// ── Links and devices ─────────────────────────────────────────────────────

QWidget* SettingsDialog::devicesPage() {
    auto* page = new QWidget;
    QVBoxLayout* v = pageLayout(page);
    auto* serial = new Panel("Serial ports");
    auto* s = new QVBoxLayout(serial);
    s->setContentsMargins(12, 10, 12, 12);
    auto [frame, lines] = table();
    lines->addWidget(tableHead({{"Port", 0}, {"Belongs to", 200}, {"State", 130}}));
    auto* ports = new QWidget;
    portLines_ = new QVBoxLayout(ports);
    portLines_->setContentsMargins(0, 0, 0, 0);
    portLines_->setSpacing(0);
    lines->addWidget(ports);
    s->addWidget(frame);
    v->addWidget(serial);

    auto* row = new QHBoxLayout;
    row->setSpacing(14);
    v->addLayout(row);
    auto* audio = new Panel("Audio");
    auto* a = new QGridLayout(audio);
    a->setContentsMargins(12, 10, 12, 12);
    a->setHorizontalSpacing(10);
    a->setColumnStretch(1, 1);
    const auto device = [&](int r, const QString& name, const QString& key) {
        auto* c = new QComboBox;
        c->setAccessibleName("Audio " + name.toLower());
        c->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
        c->setMinimumWidth(160);
        a->addWidget(new QLabel(name), r, 0);
        a->addWidget(c, r, 1);
        a->addWidget(origin(key), r, 3, Qt::AlignLeft);
        connect(c, &QComboBox::activated, this, [this, c, key](int i) {
            level(false);
            change(key, i ? c->currentData().toJsonValue() : QJsonValue(QJsonValue::Null));
        });
        return c;
    };
    output_ = device(0, "Output", "audio.output");
    input_ = device(1, "Input", "audio.input");
    tone_ = button("Test tone");
    listen_ = button("Show level");
    listen_->setCheckable(true);
    a->addWidget(tone_, 0, 2);
    a->addWidget(listen_, 1, 2);
    connect(tone_, &QPushButton::clicked, this, &SettingsDialog::tone);
    connect(listen_, &QPushButton::clicked, this, &SettingsDialog::level);
    meter_ = new Meter(10);
    meter_->setLook(Meter::Good);
    meter_->setAccessibleName("Level of the audio input");
    levelText_ = small({});
    a->addWidget(meter_, 2, 1);
    a->addWidget(levelText_, 2, 2, 1, 2);
    a->addWidget(small("Set the input’s volume to its maximum in the system’s sound settings; the level is measured on each tape’s lead-in."), 3, 1, 1, 3);
    ownDevices_ = small({});
    a->addWidget(ownDevices_, 4, 1, 1, 3);
    a->setRowStretch(5, 1);
    row->addWidget(audio, 5);

    auto* emulator = new Panel("Calc-U-1600 emulator");
    emulator->setCorner(origin("emulator.dir"));
    auto* m = new QVBoxLayout(emulator);
    m->setContentsMargins(12, 10, 12, 12);
    m->addWidget(new QLabel("Folder of its serial sockets"));
    auto* h = new QHBoxLayout;
    auto* dir = new QLineEdit;
    dir->setFont(theme::mono(12));
    dir->setAccessibleName("Folder of the emulator’s sockets");
    folderField(dir, "emulator.dir");
    auto* choose = button("…");
    choose->setAccessibleName("Choose the emulator’s folder");
    connect(choose, &QPushButton::clicked, this, [this] { chooseFolder("emulator.dir"); });
    h->addWidget(dir, 1);
    h->addWidget(choose);
    m->addLayout(h);
    socket_ = small({});
    socket_->setTextFormat(Qt::RichText);
    m->addWidget(socket_);
    m->addStretch(1);
    row->addWidget(emulator, 4);
    v->addStretch(1);
    return page;
}

void SettingsDialog::showDevices() {
    showPorts();
    const auto devices = [this](const char* key) {
        QList<std::pair<QString, QString>> all;
        for (const QJsonValue& d : connected_[key].toArray())
            all.append({d["name"].toString() + (d["default"].toBool() ? " (system default)" : ""), d["name"].toString()});
        return all;
    };
    fill(output_, "System default", devices("outputs"), value("audio.output"));
    fill(input_, "System default", devices("inputs"), value("audio.input"));
    QStringList own;
    for (const QString& c : keys())
        for (const char* k : {"audio.output", "audio.input"})
            if (const QString key = c + '.' + k; setting(key)["from"] == key)
                own.append(QString("The %1 has its own %2: %3.").arg(computer(c)["name"].toString(), QString(k).mid(6), value(key)));
    ownDevices_->setText(own.join('\n'));
    ownDevices_->setVisible(!own.isEmpty());
    QStringList running;
    for (const QJsonValue& c : connected_["computers"].toArray())
        if (c["emulator"].toBool()) running.append(c["name"].toString());
    socket_->setText(stateText(!running.isEmpty(), running.isEmpty() ? "No socket found: the emulator is not running"
                                                                     : "Running: " + running.join(", ")));
}

// The ports plugged in, and those the settings name.
void SettingsDialog::showPorts() {
    struct Port {
        QString name, stored;
        QStringList owners;
        bool there;
    };
    QList<Port> all;
    for (const QJsonValue& p : connected_["ports"].toArray()) all.append({p["name"].toString(), {}, strings(p["computers"]), true});
    for (const QString& c : keys()) {
        const QString key = c + ".port", name = computer(c)["name"].toString();
        if (setting(key)["from"] != key) continue;
        const auto has = [&](const Port& p) { return p.owners.contains(name) || p.name == value(key); };
        if (auto i = std::find_if(all.begin(), all.end(), has); i == all.end()) all.append({value(key), value(key), {name}, false});
        else if (!i->owners.contains(name)) i->owners.append(name);
    }
    while (QLayoutItem* i = portLines_->takeAt(0)) {
        if (QWidget* w = i->widget()) {
            w->hide();
            w->setParent(nullptr);   // out of sight of the keyboard and screen readers at once
            w->deleteLater();
        }
        delete i;
    }
    for (const Port& p : std::as_const(all)) {
        auto* line = new Line(portLines_->count());
        auto* h = new QHBoxLayout(line);
        h->setContentsMargins(8, 3, 8, 3);
        h->setSpacing(8);
        auto* name = new QLabel(p.name);
        name->setFont(theme::mono(12));
        h->addWidget(name, 1);
        auto* owner = new QComboBox;
        owner->setFixedWidth(200);
        owner->setAttribute(Qt::WA_LayoutUsesWidgetRect);
        owner->setAccessibleName(p.name + " belongs to");
        owner->addItem("any machine");
        for (const QString& c : keys())
            if (strings(computer(c)["links"]).contains("serial")) owner->addItem(computer(c)["name"].toString(), c);
        if (p.owners.size() > 1) {
            owner->insertItem(1, p.owners.join(", "), "several");
            owner->setCurrentIndex(1);
        } else if (!p.owners.isEmpty()) {
            owner->setCurrentIndex(qMax(0, owner->findText(p.owners.first())));
        }
        connect(owner, &QComboBox::activated, this, [this, owner, p] {
            const QString to = owner->currentData().toString();
            if (to == "several") return;
            QJsonObject several;
            for (const QString& c : keys())
                if (p.owners.contains(computer(c)["name"].toString())) several[c + ".port"] = QJsonValue::Null;
            if (!to.isEmpty()) several[to + ".port"] = p.name;
            QMetaObject::invokeMethod(this, [this, several] { change(several); }, Qt::QueuedConnection);
        });
        h->addWidget(owner);
        auto* state = new QLabel(stateText(p.there, p.there ? "Plugged in" : "Not plugged in"));
        state->setFixedWidth(130);
        h->addWidget(state);
        portLines_->addWidget(line);
    }
    if (all.isEmpty()) {
        QLabel* none = small("No USB serial port is plugged in.");
        none->setContentsMargins(8, 6, 8, 6);
        portLines_->addWidget(none);
    }
}

void SettingsDialog::tone() {
    const QJsonObject r{{"output", setting("audio.output")["value"]}};
    tone_->setEnabled(false);
    sounding_.start([this, r](const Jobs::Task& task) {
        const QJsonObject a = library::soundCheck(r, task.canceller(), {});
        task.post([this, a] {
            tone_->setEnabled(true);
            say(a["ok"].toBool() ? QString() : library::sentence(a["error"]));
        });
    });
}

void SettingsDialog::level(bool on) {
    if (!listen_) return;
    listen_->setChecked(on);
    listening_.cancel();
    meter_->setValue(0);
    levelText_->setText({});
    if (!on) return;
    const QJsonObject r{{"input", setting("audio.input")["value"]}};
    listening_.start([this, r](const Jobs::Task& task) {
        const QJsonObject a = library::soundCheck(r, task.canceller(), [&](const QJsonObject& e) {
            if (e["event"] != "level") return;
            task.post([this, v = e["level"]] {
                // From -60 dBFS to 0.
                const double db = v.toDouble(-200);
                meter_->setValue(int(1000 * qBound(0.0, (db + 60) / 60, 1.0)));
                levelText_->setText(v.isNull() ? "silence" : QString("%1 dBFS").arg(db, 0, 'f', 0).replace('-', "−"));
            });
        });
        task.post([this, a] {
            level(false);
            if (!a["ok"].toBool()) say(library::sentence(a["error"]));
        });
    });
}

// ── Folders ───────────────────────────────────────────────────────────────

void SettingsDialog::folderField(QLineEdit* field, const QString& key) {
    field->setTextMargins(4, 0, 4, 0);
    refresh_.append([this, field, key] { field->setText(value(key)); });
    const auto take = [this, field, key] {
        const QString t = field->text().trimmed();
        if (t != value(key)) change(key, t.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(t));
    };
    typed_.append(take);
    connect(field, &QLineEdit::editingFinished, this, take);
}

void SettingsDialog::chooseFolder(const QString& key) {
    QString at = value(key);
    if (at.startsWith('~')) at = QDir::homePath() + at.mid(1);
    const QString d = QFileDialog::getExistingDirectory(this, "Choose a folder", QDir(at).exists() ? at : QDir::homePath());
    if (!d.isEmpty()) change(key, shownPath(d));
}

QWidget* SettingsDialog::foldersPage() {
    auto* page = new QWidget;
    QVBoxLayout* v = pageLayout(page);
    auto* drives = new Panel("Host drives");
    auto* g = new QGridLayout(drives);
    g->setContentsMargins(12, 10, 12, 12);
    g->setHorizontalSpacing(10);
    g->setColumnMinimumWidth(0, 210);
    g->setColumnStretch(1, 1);
    for (const auto& [key, drive] : {std::pair{"host.ce1600f", "CE-1600F"}, std::pair{"host.ce140f", "CE-140F"}}) {
        QStringList of;
        for (const QJsonValue& c : now_["computers"].toArray())
            if (c["drive"] == key) of.append(c["name"].toString());
        const int r = g->rowCount();
        const QString name = QString(drive) + " · " + of.join(", ");
        g->addWidget(new QLabel(name), r, 0);
        auto* field = new QLineEdit;
        field->setFont(theme::mono(12));
        field->setPlaceholderText("Not set");
        field->setAccessibleName("Host drive of the " + name);
        const QString k = key;
        folderField(field, k);
        g->addWidget(field, r, 1);
        auto* choose = button("…");
        choose->setAccessibleName("Choose the host drive of the " + name);
        connect(choose, &QPushButton::clicked, this, [this, k] { chooseFolder(k); });
        g->addWidget(choose, r, 2);
        g->addWidget(origin(k), r, 3, Qt::AlignLeft);
    }
    g->addWidget(small("Choosing one of these folders as a target ticks “Host drive rules” in Convert, and host: alone stands for it in sde."),
                 g->rowCount(), 1, 1, 3);
    v->addWidget(drives);

    auto* list = new Panel("Files on the left");
    auto* f = new QGridLayout(list);
    f->setContentsMargins(12, 10, 12, 12);
    f->setHorizontalSpacing(10);
    f->setColumnMinimumWidth(0, 210);
    f->setColumnStretch(2, 1);
    // A number stored by hand that isn't offered is listed too.
    const auto number = [&](const QString& name, const QList<std::pair<QString, int>>& offered, int OwnSettings::*field, const QString& note) {
        auto* c = new QComboBox;
        for (const auto& [text, n] : offered) c->addItem(text, n);
        c->setAccessibleName(name);
        refresh_.append([this, c, field] {
            const int n = own_.*field;
            if (c->findData(n) < 0) c->addItem(QString::number(n), n);
            c->setCurrentIndex(c->findData(n));
        });
        connect(c, &QComboBox::activated, this, [this, c, field] { own_.*field = c->currentData().toInt(); showOrigins(); });
        auto* l = new QLabel(name);
        l->setBuddy(c);
        const int r = f->rowCount();
        f->addWidget(l, r, 0);
        f->addWidget(c, r, 1);
        f->addWidget(small(note), r, 2);
        f->addWidget(ownOrigin(field), r, 3, Qt::AlignLeft);
    };
    number("Levels of subfolders", {{"None", 0}, {"1", 1}, {"2", 2}, {"3", 3}, {"4", 4}, {"5", 5}, {"10", 10}}, &OwnSettings::levels,
           "The files of a folder's subfolders are listed with it");
    number("Files shown at most", {{"10", 10}, {"20", 20}, {"50", 50}, {"100", 100}, {"200", 200}, {"500", 500}}, &OwnSettings::most,
           "Those nearest to the chosen folder come first");
    v->addWidget(list);

    auto* recent = new Panel("Recent folders and floppy images");
    recent->setCorner(ownOrigin(&OwnSettings::recent));
    auto* r = new QVBoxLayout(recent);
    r->setContentsMargins(12, 10, 12, 12);
    recentList_ = new QListWidget;
    recentList_->setObjectName("order");
    recentList_->setFont(theme::mono(12));
    recentList_->setSelectionMode(QAbstractItemView::NoSelection);
    recentList_->setAccessibleName("Recent folders and floppy images");
    r->addWidget(recentList_, 1);
    auto* h = new QHBoxLayout;
    h->addWidget(new QLabel("Keep in each list"));
    auto* keep = new QComboBox;
    for (int n : {5, 10, 20}) keep->addItem(QString::number(n), n);
    keep->setAccessibleName("Places each list keeps");
    refresh_.append([this, keep] { keep->setCurrentIndex(qMax(0, keep->findData(own_.recent))); });
    connect(keep, &QComboBox::activated, this, [this, keep] { own_.recent = keep->currentData().toInt(); showOrigins(); });
    h->addWidget(keep);
    h->addStretch(1);
    auto* clear = button("Clear lists");
    clear->setToolTip("The places in use stay.");
    connect(clear, &QPushButton::clicked, this, [this, clear] {
        forget_ = true;
        clear->setEnabled(false);
        showFolders();
    });
    h->addWidget(clear);
    r->addLayout(h);
    v->addWidget(recent, 1);
    return page;
}

void SettingsDialog::showFolders() {
    recentList_->clear();
    if (forget_) {
        recentList_->addItem("Cleared with OK");
        return;
    }
    QStringList all = recent_;
    all.removeDuplicates();
    for (const QString& f : std::as_const(all)) recentList_->addItem(shownPath(f));
}

// ── Keyboard ──────────────────────────────────────────────────────────────

QWidget* SettingsDialog::keyboardPage() {
    auto* page = new QWidget;
    QVBoxLayout* v = pageLayout(page);
    auto* panel = new Panel("Shortcuts");
    panel->setCorner(ownOrigin(&OwnSettings::commander));
    auto* p = new QVBoxLayout(panel);
    p->setContentsMargins(12, 10, 12, 12);
    p->setSpacing(6);
    auto* platform = new QRadioButton("The platform’s own");
    auto* commander = new QRadioButton("Norton Commander keys");
    for (QRadioButton* b : {platform, commander}) b->setFont(theme::body(13, QFont::DemiBold));
    const auto under = [&](const QString& text) {
        QLabel* l = small(text);
        l->setContentsMargins(24, 0, 0, 8);
        p->addWidget(l);
    };
    p->addWidget(platform);
#ifdef Q_OS_MACOS
    under("⌘O to choose a source, ⌘I for info, ⌘⌫ to delete, ⌘, for Settings. The menus show all of them.");
#else
    under("Ctrl+O to choose a source, Ctrl+I for info, Del to delete. The menus show all of them.");
#endif
    p->addWidget(commander);
    under("In addition, with a key bar under the panels: F3 info, F5 convert, F6 rename, F8 delete, F9 settings.");
    refresh_.append([this, platform, commander] { (own_.commander ? commander : platform)->setChecked(true); });
    connect(platform, &QRadioButton::clicked, this, [this] { own_.commander = false; showOrigins(); });
    connect(commander, &QRadioButton::clicked, this, [this] { own_.commander = true; showOrigins(); });
    v->addWidget(panel);
    v->addStretch(1);
    return page;
}
