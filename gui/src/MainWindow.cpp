#include "MainWindow.hpp"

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
#include <QStatusBar>
#include <QToolButton>
#include <QUrl>
#include <QVBoxLayout>

#include "Library.hpp"
#include "Links.hpp"
#include "Theme.hpp"
#include "TransferPage.hpp"
#include "Widgets.hpp"

MainWindow::MainWindow() {
    setWindowTitle("Sharp-Data-Exchange");
    setMinimumSize(1060, 660);   // fits a screen of 1280 × 800 (D15)
    resize(1240, 880);

    auto* middle = new QWidget;
    auto* v = new QVBoxLayout(middle);
    v->setContentsMargins(0, 0, 0, 0);
    v->setSpacing(0);
    links_ = new Links(this);
    page_ = new TransferPage(links_);
    v->addWidget(page_, 1);
    keyBar_ = new QWidget;
    keyBar_->setObjectName("keybar");
    keyBar_->setAttribute(Qt::WA_StyledBackground);
    v->addWidget(keyBar_);
    setCentralWidget(middle);

    status_ = new CutLabel("Ready");
    status_->setFont(theme::body(12));
    statusBar()->addWidget(status_, 1);
    status_->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
    connect(page_, &TransferPage::status, status_, [this](const QString& text) { status_->setText(text.isEmpty() ? "Ready" : text); });
    for (QLabel** l : {&serial_, &emulator_, &interface_, &audio_}) {
        *l = new QLabel;
        (*l)->setFont(theme::body(12));
        (*l)->setTextFormat(Qt::RichText);
        statusBar()->addPermanentWidget(*l);
    }
    connect(links_, &Links::changed, this, &MainWindow::showLinks);

    buildActions();
    buildKeyBar();
    setCommanderKeys(false);
    connect(page_, &TransferPage::changed, this, &MainWindow::showActions);
    showActions();
    showLinks();
}

void MainWindow::showActions() {
    const bool busy = page_->busy();
    settings_->setEnabled(!busy);
    for (QAction* a : std::as_const(places_)) a->setEnabled(!busy);
    go_->setText(page_->goText());
    go_->setEnabled(page_->canGo());
    swap_->setEnabled(!busy);
    dry_->setEnabled(page_->canDry());
    command_->setEnabled(!page_->bottom()->command().isEmpty());
    if (goCap_) goCap_->setText(go_->text());
    showLinks();   // the audio input or output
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
    const bool in = page_->way() == TransferPage::Receive;
    const QString device = now[in ? "input_name" : "output_name"].toString();
    show(audio_, !device.isEmpty(), QString(in ? "Audio in: " : "Audio: ") + (device.isEmpty() ? "not connected" : device));
}

void MainWindow::buildActions() {
    const auto add = [this](QMenu* menu, const QString& text, auto slot, const QList<QKeySequence>& keys = {},
                            const QKeySequence& commander = {}, const QString& cap = {}, const QString& label = {},
                            const char* colour = "grey") {
        QAction* a = menu->addAction(text);
        connect(a, &QAction::triggered, this, slot);
        keys_.append({a, keys, commander, cap, label, colour});
        return a;
    };
    QMenu* file = menuBar()->addMenu("&File");
    const auto of = [this](void (TransferPage::*slot)()) { return [this, slot] { (page_->*slot)(); }; };
    places_ = {add(file, "Choose &From…", of(&TransferPage::chooseFrom), {QKeySequence::Open}),
               add(file, "Choose &To…", of(&TransferPage::chooseTo), {QKeySequence("Ctrl+Shift+O")}),
               add(file, "&New Floppy Image…", of(&TransferPage::newImage))};
    file->addSeparator();
    QAction* info = add(file, "&Info", of(&TransferPage::info), {QKeySequence("Ctrl+I")}, QKeySequence("F3"), "F3", "Info");
    QAction* rename = add(file, "&Rename…", of(&TransferPage::rename), {QKeySequence("F2")}, QKeySequence("F6"), "F6", "Rename");
#ifdef Q_OS_MACOS
    const QKeySequence trash("Ctrl+Backspace");
#else
    const QKeySequence trash(QKeySequence::Delete);
#endif
    QAction* remove = add(file, "&Delete", of(&TransferPage::remove), {trash}, QKeySequence("F8"), "F8", "Delete", "black");
    QAction* show = file->addAction("Open &Folder");
    connect(show, &QAction::triggered, this,
            [this] {
                // A drive of a PC-1600 has none.
                if (const QString f = page_->active()->place().folder; !f.isEmpty()) QDesktopServices::openUrl(QUrl::fromLocalFile(f));
            });
    for (PlacePanel* p : {page_->from(), page_->to()}) p->tree()->addActions({info, rename, remove, show});
    file->addSeparator();
    QAction* quit = file->addAction("&Quit");
    quit->setMenuRole(QAction::QuitRole);
    quit->setShortcut(QKeySequence::Quit);
    connect(quit, &QAction::triggered, this, &QWidget::close);

    QMenu* edit = menuBar()->addMenu("&Edit");
    // Ctrl+A in the file list is Qt's own; the menu works from everywhere.
    QAction* all = edit->addAction("Select &All Files on the Left");
    connect(all, &QAction::triggered, page_, &TransferPage::selectAll);
    add(edit, "Select &No Files on the Left", of(&TransferPage::selectNone), {QKeySequence("Ctrl+Shift+A")});

    edit->addSeparator();
    settings_ = edit->addAction("&Settings…");
    settings_->setMenuRole(QAction::PreferencesRole);   // macOS: in the application's menu
    connect(settings_, &QAction::triggered, this, &MainWindow::openSettings);
    keys_.append({settings_, {QKeySequence("Ctrl+,")}, QKeySequence("F9"), "F9", "Settings", "grey"});

    QMenu* view = menuBar()->addMenu("&View");
    commander_ = view->addAction("&Norton Commander Keys");
    commander_->setCheckable(true);
    connect(commander_, &QAction::toggled, this, &MainWindow::setCommanderKeys);

    QMenu* transfer = menuBar()->addMenu("&Transfer");
    go_ = add(transfer, "Convert", of(&TransferPage::go), {QKeySequence("Ctrl+Return"), QKeySequence("Ctrl+Enter")},
              QKeySequence("F5"), "F5", "Convert", "orange");
    dry_ = add(transfer, "&Dry Run", of(&TransferPage::dryRun), {QKeySequence("Ctrl+D")});
    swap_ = add(transfer, "&Swap From and To", of(&TransferPage::swap), {QKeySequence("Ctrl+U")}, QKeySequence("Ctrl+U"), "Ctrl U", "Swap");
    transfer->addSeparator();
    command_ = add(transfer, "Copy &Command", of(&TransferPage::copyCommand), {QKeySequence("Ctrl+Shift+C")});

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
    if (page_->busy()) return;
    SettingsDialog d(own_, page_->recent(), links_, this);
    if (d.exec() != QDialog::Accepted) return;
    if (!d.changes().isEmpty()) {
        // What was decided with the old ones is decided again.
        links_->refresh();
        page_->settingsChanged();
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
    page_->setAskDelete(own.askDelete);
    page_->setRecent(own.recent, forgetRecent);
    page_->setLimits(own.levels, own.most);
}

// The GUI's own settings; those shared with `sde` are in ~/.sderc (D13).
void MainWindow::restore() {
    QSettings s;
    restoreGeometry(s.value("window/geometry").toByteArray());
    const OwnSettings own = OwnSettings::read(s);
    page_->setLimits(own.levels, own.most);   // before the folders are read
    page_->restore(s);
    if (own.startHome)
        for (auto side : {PlacePanel::From, PlacePanel::To}) page_->setFolder(side, QDir::homePath());
    apply(own, false);
}

void MainWindow::closeEvent(QCloseEvent* e) {
    if (page_->busy()) {
        QMessageBox ask(QMessageBox::Question, "Sharp-Data-Exchange",
                        page_->serving() ? "Drive X: is being served. Stop it and quit?" : "A transfer is running. Stop it and quit?",
                        QMessageBox::NoButton, this);
        QAbstractButton* stop = ask.addButton("Stop and Quit", QMessageBox::DestructiveRole);
        ask.setDefaultButton(ask.addButton("Continue", QMessageBox::RejectRole));
        ask.exec();
        if (ask.clickedButton() != stop) return e->ignore();
        page_->cancel();
    }
    QSettings s;
    s.setValue("window/geometry", saveGeometry());
    own_.write(s);
    page_->save(s);
    e->accept();
}
