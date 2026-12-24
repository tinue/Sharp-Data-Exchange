#include "MainWindow.hpp"

#include <QActionGroup>
#include <QApplication>
#include <QCloseEvent>
#include <QDesktopServices>
#include <QDir>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QLabel>
#include <QMenuBar>
#include <QMessageBox>
#include <QPushButton>
#include <QSettings>
#include <QStackedWidget>
#include <QStatusBar>
#include <QToolBar>
#include <QToolButton>
#include <QUrl>
#include <QVBoxLayout>

#include "ConvertPage.hpp"
#include "Library.hpp"
#include "Links.hpp"
#include "Theme.hpp"
#include "TransferPage.hpp"
#include "Widgets.hpp"

MainWindow::MainWindow() {
    setWindowTitle("Sharp-Data-Exchange");
    setMinimumSize(1060, 660);   // fits a screen of 1280 × 800 (D15)
    resize(1240, 880);
    setUnifiedTitleAndToolBarOnMac(false);

    auto* middle = new QWidget;
    auto* v = new QVBoxLayout(middle);
    v->setContentsMargins(0, 0, 0, 0);
    v->setSpacing(0);
    links_ = new Links(this);
    convert_ = new ConvertPage(links_);
    put_ = new TransferPage(TransferPage::Put, links_);
    get_ = new TransferPage(TransferPage::Get, links_);
    pages_ = new QStackedWidget;
    for (QWidget* page : std::initializer_list<QWidget*>{convert_, put_, get_}) pages_->addWidget(page);
    v->addWidget(pages_, 1);
    keyBar_ = new QWidget;
    keyBar_->setObjectName("keybar");
    keyBar_->setAttribute(Qt::WA_StyledBackground);
    v->addWidget(keyBar_);
    setCentralWidget(middle);

    status_ = new QLabel("Ready");
    status_->setFont(theme::body(12));
    statusBar()->addWidget(status_, 1);
    status_->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
    // Each page has its own line; the one in front is shown.
    const auto hear = [this](Mode mode) {
        said_[mode] = "Ready";
        return [this, mode](const QString& text) {
            said_[mode] = text.isEmpty() ? "Ready" : text;
            if (mode == mode_) status_->setText(said_[mode]);
        };
    };
    connect(convert_, &ConvertPage::status, this, hear(Convert));
    connect(put_, &TransferPage::status, this, hear(Put));
    connect(get_, &TransferPage::status, this, hear(Get));
    for (QLabel** l : {&serial_, &emulator_, &interface_, &audio_}) {
        *l = new QLabel;
        (*l)->setFont(theme::body(12));
        (*l)->setTextFormat(Qt::RichText);
        statusBar()->addPermanentWidget(*l);
    }
    connect(links_, &Links::changed, this, &MainWindow::showLinks);
    connect(convert_, &ConvertPage::servingChanged, this, [this](bool on) {
        links_->pause(on);
        if (!on) links_->refresh();
        showActions();
    });

    buildActions();
    buildKeyBar();
    setCommanderKeys(false);
    for (TransferPage* t : {put_, get_}) connect(t, &TransferPage::changed, this, &MainWindow::showActions);
    setMode(Convert);
    showLinks();
}

TransferPage* MainWindow::transfer() const { return mode_ == Put ? put_ : mode_ == Get ? get_ : nullptr; }

void MainWindow::setMode(Mode mode) {
    if (busy()) return;
    mode_ = mode;
    pages_->setCurrentIndex(mode);
    modes_[mode]->setChecked(true);
    convert_->setActive(mode == Convert);
    put_->setActive(mode == Put);
    get_->setActive(mode == Get);
    status_->setText(said_[mode]);
    setWindowTitle(QStringList{"Sharp-Data-Exchange — Convert", "Sharp-Data-Exchange — Put", "Sharp-Data-Exchange — Get"}[mode]);
    showActions();
    showLinks();
}

bool MainWindow::busy() const { return transfer() ? transfer()->running() : convert_->serving(); }

void MainWindow::showActions() {
    const TransferPage* t = transfer();
    const bool busy = this->busy();
    settings_->setEnabled(!busy);
    for (int i = 0; i < modes_.size(); ++i) modes_[i]->setEnabled(!busy || i == mode_);
    for (QAction* a : std::as_const(convertOnly_)) a->setEnabled(!t);
    open_->setText(mode_ == Convert ? "Choose &Source…" : mode_ == Put ? "Choose &File to Send…" : "Choose &Folder to Save to…");
    open_->setEnabled(!busy);
    go_->setText(!t ? convert_->goText() : busy ? "&Cancel" : t->startText());
    go_->setEnabled(t ? busy || t->canStart() : canConvert_);
    swap_->setEnabled(!t && !convert_->driving());
    target_->setEnabled(!t && !convert_->driving());
    if (goCap_) goCap_->setText(go_->text().remove('&'));
}

// The state of each link (D25): a dot, and what it is.
void MainWindow::showLinks() {
    const QJsonObject& now = links_->now();
    const auto show = [](QLabel* l, bool there, const QString& text) { l->setText(stateText(there, text)); };
    QStringList ports, running;
    for (const QJsonValue& p : now["ports"].toArray()) {
        const QStringList of = library::strings(p["computers"]);
        ports.append(p["name"].toString() + (of.isEmpty() ? "" : " → " + of.join(", ")));
    }
    for (const QJsonValue& c : now["computers"].toArray())
        if (c["emulator"].toBool()) running.append(c["name"].toString());
    // The whole list only as a tooltip: several ports would fill the bar.
    show(serial_, !ports.isEmpty(), "Serial: " + (ports.isEmpty() ? "not plugged in" : ports.size() == 1 ? ports.first() : QString("%1 ports").arg(ports.size())));
    serial_->setToolTip(ports.join('\n'));
    show(emulator_, !running.isEmpty(), "Emulator: " + (running.isEmpty() ? "not running" : running.join(", ")));
    // Only few have one: nothing is said without it.
    const QJsonArray interfaces = now["interfaces"].toArray();
    interface_->setVisible(!interfaces.isEmpty());
    show(interface_, true, interfaces.size() > 1 ? QString("Pocket Interface: %1").arg(interfaces.size()) : "Pocket Interface: plugged in");
    interface_->setToolTip("Sharp Pocket Interface, the disk drive X: and printer of a PC-1403, PC-1425, PC-1460, PC-1360 or PC-1475");
    const bool in = mode_ == Get;
    const QString device = now[in ? "input_name" : "output_name"].toString();
    show(audio_, !device.isEmpty(), QString(in ? "Audio in: " : "Audio: ") + (device.isEmpty() ? "not connected" : device));
}

void MainWindow::buildActions() {
    // The mode toolbar.
    auto* bar = addToolBar("Mode");
    bar->setObjectName("modes");
    bar->setMovable(false);
    bar->setContextMenuPolicy(Qt::PreventContextMenu);
    auto* modes = new QActionGroup(this);
    const struct { const char *name, *tip; } three[] = {
        {"Convert", "Convert files between folders, floppy images and host drives"},
        {"Put", "Send a file to the pocket computer"},
        {"Get", "Receive a file from the pocket computer"},
    };
    for (const auto& m : three) {
        const Mode mode = Mode(modes_.size());
        QAction* a = bar->addAction(QLatin1String(m.name));
        a->setCheckable(true);
        a->setShortcut(QKeySequence(Qt::CTRL | Qt::Key(Qt::Key_1 + int(mode))));
        a->setToolTip(QString("%1 (%2)").arg(QLatin1String(m.tip), a->shortcut().toString(QKeySequence::NativeText)));
        modes->addAction(a);
        modes_.append(a);
        connect(a, &QAction::triggered, this, [this, mode] { setMode(mode); });
        if (auto* b = qobject_cast<QToolButton*>(bar->widgetForAction(a))) b->setFont(theme::heading(12));
    }

    const auto add = [this](QMenu* menu, const QString& text, auto slot, const QList<QKeySequence>& keys = {},
                            const QKeySequence& commander = {}, const QString& cap = {}, const QString& label = {},
                            const char* colour = "grey") {
        QAction* a = menu->addAction(text);
        connect(a, &QAction::triggered, this, slot);
        keys_.append({a, keys, commander, cap, label, colour});
        return a;
    };
    QMenu* file = menuBar()->addMenu("&File");
    // What an action does in Convert, and in Put and Get if it is for them too.
    const auto of = [this](void (ConvertPage::*slot)()) { return [this, slot] { (convert_->*slot)(); }; };
    const auto either = [this](void (ConvertPage::*convert)(), void (TransferPage::*t)()) {
        return [=, this] {
            if (TransferPage* page = transfer()) (page->*t)();
            else (convert_->*convert)();
        };
    };
    open_ = add(file, "Choose &Source…", either(&ConvertPage::chooseSource, &TransferPage::choose), {QKeySequence::Open});
    target_ = add(file, "Choose &Target…", of(&ConvertPage::chooseTarget), {QKeySequence("Ctrl+Shift+O")});
    QAction* image = add(file, "&New Floppy Image…", of(&ConvertPage::newImage));
    file->addSeparator();
    QAction* info = add(file, "&Info", of(&ConvertPage::info), {QKeySequence("Ctrl+I")}, QKeySequence("F3"), "F3", "Info");
    QAction* rename = add(file, "&Rename…", of(&ConvertPage::rename), {QKeySequence("F2")}, QKeySequence("F6"), "F6", "Rename");
#ifdef Q_OS_MACOS
    const QKeySequence trash("Ctrl+Backspace");
#else
    const QKeySequence trash(QKeySequence::Delete);
#endif
    QAction* remove = add(file, "&Delete", of(&ConvertPage::remove), {trash}, QKeySequence("F8"), "F8", "Delete", "black");
    QAction* show = file->addAction("Open &Folder");
    connect(show, &QAction::triggered, this,
            [this] { QDesktopServices::openUrl(QUrl::fromLocalFile(convert_->active()->place().folder)); });
    for (FileTree* t : {convert_->source(), convert_->target()}) t->addActions({info, rename, remove, show});
    file->addSeparator();
    QAction* quit = file->addAction("&Quit");
    quit->setMenuRole(QAction::QuitRole);
    quit->setShortcut(QKeySequence::Quit);
    connect(quit, &QAction::triggered, this, &QWidget::close);

    QMenu* edit = menuBar()->addMenu("&Edit");
    // Ctrl+A in the file list is Qt's own; the menu works from everywhere.
    QAction* all = edit->addAction("Select &All Source Files");
    connect(all, &QAction::triggered, convert_, &ConvertPage::selectAll);
    QAction* none = add(edit, "Select &No Source Files", of(&ConvertPage::selectNone), {QKeySequence("Ctrl+Shift+A")});
    add(edit, "Copy &Command", either(&ConvertPage::copyCommand, &TransferPage::showCommand), {QKeySequence("Ctrl+Shift+C")});

    edit->addSeparator();
    settings_ = edit->addAction("&Settings…");
    settings_->setMenuRole(QAction::PreferencesRole);   // macOS: in the application's menu
    connect(settings_, &QAction::triggered, this, &MainWindow::openSettings);
    keys_.append({settings_, {QKeySequence("Ctrl+,")}, QKeySequence("F9"), "F9", "Settings", "grey"});

    QMenu* view = menuBar()->addMenu("&View");
    view->addActions(modes_);
    view->addSeparator();
    plan_ = view->addAction("&What Will Happen");
    plan_->setCheckable(true);
    plan_->setChecked(true);
    connect(plan_, &QAction::toggled, convert_, &ConvertPage::showPlan);
    convertOnly_ = {image, info, rename, remove, show, all, none, plan_};
    commander_ = view->addAction("&Norton Commander Keys");
    commander_->setCheckable(true);
    connect(commander_, &QAction::toggled, this, &MainWindow::setCommanderKeys);

    QMenu* transfer = menuBar()->addMenu("&Transfer");
    const auto start = [this] {
        TransferPage* t = this->transfer();
        if (!t) convert_->convert();
        else if (t->running()) t->cancel();
        else t->start();
    };
    go_ = add(transfer, "&Convert", start, {QKeySequence("Ctrl+Return"), QKeySequence("Ctrl+Enter")},
              QKeySequence("F5"), "F5", "Convert", "orange");
    connect(convert_, &ConvertPage::canConvert, this, [this](bool yes) {
        canConvert_ = yes;
        showActions();
    });
    swap_ = add(transfer, "&Swap Source and Target", of(&ConvertPage::swap), {QKeySequence("Ctrl+U")}, QKeySequence("Ctrl+U"), "Ctrl U", "Swap");

    QMenu* help = menuBar()->addMenu("&Help");
    QAction* about = help->addAction("&About Sharp-Data-Exchange");
    about->setMenuRole(QAction::AboutRole);
    connect(about, &QAction::triggered, this, [this] {
        QMessageBox::about(this, "Sharp-Data-Exchange",
                           "<b>Sharp-Data-Exchange " SDE_VERSION "</b><p>Converts, sends and receives files of Sharp pocket computers.</p>"
                           "<p>Free software under the GNU General Public License, version 3 or later. "
                           "Built with Qt " QT_VERSION_STR ", under the GNU Lesser General Public License, version 3.</p>");
    });
}

// The Norton Commander keys (D1), each with its action.
void MainWindow::buildKeyBar() {
    auto* h = new QHBoxLayout(keyBar_);
    h->setContentsMargins(12, 5, 12, 5);
    h->setSpacing(6);
    const auto cap = [&](const QString& key, const QString& text, const char* colour, QAction* action) {
        auto* k = new QToolButton;
        k->setText(key);
        k->setFont(theme::keycap(12));
        k->setFocusPolicy(Qt::NoFocus);
        k->setAccessibleName(text);
        const bool orange = !qstrcmp(colour, "orange"), black = !qstrcmp(colour, "black");
        k->setStyleSheet(QString("QToolButton { min-width: 24px; min-height: 18px; padding: 1px 5px; border-radius: 5px;"
                                 " border: 1px solid %1; color: %2; background: qlineargradient(x1:0,y1:0,x2:0,y2:1, stop:0 %3, stop:1 %4); }")
                             .arg(orange ? "#8a3e18" : black ? "#000000" : "#686a6d", black ? "#f4f2ee" : "#151210",
                                  orange ? "#e0784a" : black ? "#2c2723" : "#a7a9ac", orange ? "#d4683a" : black ? "#151210" : "#94969a"));
        if (action) connect(k, &QToolButton::clicked, action, &QAction::trigger);
        auto* l = new QLabel(text);
        l->setFont(theme::body(12, QFont::Medium));
        if (action && action == go_) goCap_ = l;
        h->addWidget(k);
        h->addWidget(l);
        h->addSpacing(8);
    };
    cap("Space", "Select", "grey", nullptr);
    for (const char* key : {"F3", "F5", "Ctrl U", "F6", "F8", "F9"})
        for (const Key& k : std::as_const(keys_))
            if (k.cap == QLatin1String(key)) cap(k.cap, k.text, k.colour, k.action);
    cap("Tab", "Next field", "grey", nullptr);
    h->addStretch(1);
}

void MainWindow::setCommanderKeys(bool on) {
    for (const Key& k : std::as_const(keys_)) {
        QList<QKeySequence> s = k.platform;
        if (on && !k.commander.isEmpty() && !s.contains(k.commander)) s.append(k.commander);
        k.action->setShortcuts(s);
    }
    keyBar_->setVisible(on);
    own_.commander = on;
    const QSignalBlocker quiet(commander_);
    commander_->setChecked(on);
}

void MainWindow::openSettings() {
    if (busy()) return;
    QStringList recent = convert_->recent() + put_->recent() + get_->recent();
    SettingsDialog d(own_, recent, links_, this);
    if (d.exec() != QDialog::Accepted) return;
    if (!d.changes().isEmpty()) {
        // What was decided with the old ones is decided again.
        links_->refresh();
        convert_->settingsChanged();
        put_->settingsChanged();
        get_->settingsChanged();
    }
    if (d.own() != own_ || d.forgetRecent()) {
        apply(d.own(), d.forgetRecent());
        QSettings s;
        own_.write(s);
    }
}

void MainWindow::apply(const OwnSettings& own, bool forgetRecent) {
    if (own.appearance != own_.appearance) theme::setAppearance(*qApp, own.appearance);
    own_ = own;
    setCommanderKeys(own.commander);
    convert_->setAskDelete(own.askDelete);
    convert_->setRecent(own.recent, forgetRecent);
    for (TransferPage* t : {put_, get_}) t->setRecent(own.recent, forgetRecent);
}

// The GUI's own settings; those shared with `sde` are in ~/.sderc (D13).
void MainWindow::restore() {
    const QSettings s;
    restoreGeometry(s.value("window/geometry").toByteArray());
    plan_->setChecked(s.value("convert/showPlan", true).toBool());
    convert_->restore(s);
    put_->restore(s);
    get_->restore(s);
    const OwnSettings own = OwnSettings::read(s);
    if (own.startHome) {
        for (void (ConvertPage::*set)(const QString&) : {&ConvertPage::setSource, &ConvertPage::setTarget}) (convert_->*set)(QDir::homePath());
        for (TransferPage* t : {put_, get_}) t->setFolder(QDir::homePath());
    }
    apply(own, false);
    setMode(Mode(qBound(0, s.value("window/mode", 0).toInt(), 2)));
}

void MainWindow::closeEvent(QCloseEvent* e) {
    if (busy()) {
        TransferPage* t = transfer();
        QMessageBox ask(QMessageBox::Question, "Sharp-Data-Exchange",
                        t ? "A transfer is running. Stop it and quit?" : "Drive X: is being served. Stop it and quit?",
                        QMessageBox::NoButton, this);
        QAbstractButton* stop = ask.addButton("Stop and Quit", QMessageBox::DestructiveRole);
        ask.setDefaultButton(ask.addButton("Continue", QMessageBox::RejectRole));
        ask.exec();
        if (ask.clickedButton() != stop) return e->ignore();
        t ? t->cancel() : convert_->stopServing();
    }
    QSettings s;
    s.setValue("window/geometry", saveGeometry());
    own_.write(s);
    s.setValue("convert/showPlan", plan_->isChecked());
    convert_->save(s);
    put_->save(s);
    get_->save(s);
    s.setValue("window/mode", int(mode_));
    e->accept();
}
