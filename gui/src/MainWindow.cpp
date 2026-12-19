#include "MainWindow.hpp"

#include <QActionGroup>
#include <QApplication>
#include <QCloseEvent>
#include <QDesktopServices>
#include <QHBoxLayout>
#include <QLabel>
#include <QMenuBar>
#include <QMessageBox>
#include <QSettings>
#include <QStatusBar>
#include <QToolBar>
#include <QToolButton>
#include <QUrl>
#include <QVBoxLayout>

#include "ConvertPage.hpp"
#include "Theme.hpp"

MainWindow::MainWindow() {
    setWindowTitle("Sharp-Data-Exchange");
    setMinimumSize(1060, 660);   // fits a screen of 1280 × 800 (D15)
    resize(1240, 880);
    setUnifiedTitleAndToolBarOnMac(false);

    auto* middle = new QWidget;
    auto* v = new QVBoxLayout(middle);
    v->setContentsMargins(0, 0, 0, 0);
    v->setSpacing(0);
    convert_ = new ConvertPage;
    v->addWidget(convert_, 1);
    keyBar_ = new QWidget;
    keyBar_->setObjectName("keybar");
    keyBar_->setAttribute(Qt::WA_StyledBackground);
    v->addWidget(keyBar_);
    setCentralWidget(middle);

    status_ = new QLabel("Ready");
    status_->setFont(theme::body(12));
    statusBar()->addWidget(status_, 1);
    connect(convert_, &ConvertPage::status, status_, &QLabel::setText);

    buildActions();
    buildKeyBar();
    setCommanderKeys(false);
}

void MainWindow::buildActions() {
    // The mode toolbar.
    auto* bar = addToolBar("Mode");
    bar->setObjectName("modes");
    bar->setMovable(false);
    bar->setContextMenuPolicy(Qt::PreventContextMenu);
    auto* modes = new QActionGroup(this);
    for (const char* name : {"Convert", "Put", "Get"}) {
        QAction* a = bar->addAction(QLatin1String(name));
        a->setCheckable(true);
        modes->addAction(a);
        if (qstrcmp(name, "Convert")) {
            a->setEnabled(false);
            a->setToolTip("Not built yet: use sde " + QString(name).toLower());
        } else {
            a->setChecked(true);
            a->setToolTip("Convert files between folders, floppy images and host drives");
        }
        if (auto* b = qobject_cast<QToolButton*>(bar->widgetForAction(a))) b->setFont(theme::heading(12));
    }

    const auto add = [this](QMenu* menu, const QString& text, auto slot, const QList<QKeySequence>& keys = {},
                            const QKeySequence& commander = {}, const QString& cap = {}, const QString& label = {},
                            const char* colour = "grey") {
        QAction* a = menu->addAction(text);
        connect(a, &QAction::triggered, convert_, slot);
        keys_.append({a, keys, commander, cap, label, colour});
        return a;
    };
    QMenu* file = menuBar()->addMenu("&File");
    add(file, "Choose &Source…", &ConvertPage::chooseSource, {QKeySequence::Open});
    add(file, "Choose &Target…", &ConvertPage::chooseTarget, {QKeySequence("Ctrl+Shift+O")});
    add(file, "&New Floppy Image…", &ConvertPage::newImage);
    file->addSeparator();
    QAction* info = add(file, "&Info", &ConvertPage::info, {QKeySequence("Ctrl+I")}, QKeySequence("F3"), "F3", "Info");
    QAction* rename = add(file, "&Rename…", &ConvertPage::rename, {QKeySequence("F2")}, QKeySequence("F6"), "F6", "Rename");
#ifdef Q_OS_MACOS
    const QKeySequence trash("Ctrl+Backspace");
#else
    const QKeySequence trash(QKeySequence::Delete);
#endif
    QAction* remove = add(file, "&Delete", &ConvertPage::remove, {trash}, QKeySequence("F8"), "F8", "Delete", "black");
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
    add(edit, "Select &No Source Files", &ConvertPage::selectNone, {QKeySequence("Ctrl+Shift+A")});
    add(edit, "Copy &Command", &ConvertPage::copyCommand, {QKeySequence("Ctrl+Shift+C")});

    QMenu* view = menuBar()->addMenu("&View");
    plan_ = view->addAction("&What Will Happen");
    plan_->setCheckable(true);
    plan_->setChecked(true);
    connect(plan_, &QAction::toggled, convert_, &ConvertPage::showPlan);
    commander_ = view->addAction("&Norton Commander Keys");
    commander_->setCheckable(true);
    connect(commander_, &QAction::toggled, this, &MainWindow::setCommanderKeys);

    QMenu* transfer = menuBar()->addMenu("&Transfer");
    QAction* go = add(transfer, "&Convert", &ConvertPage::convert, {QKeySequence("Ctrl+Return"), QKeySequence("Ctrl+Enter")},
                      QKeySequence("F5"), "F5", "Convert", "orange");
    go->setEnabled(false);
    connect(convert_, &ConvertPage::canConvert, go, &QAction::setEnabled);
    add(transfer, "&Swap Source and Target", &ConvertPage::swap, {QKeySequence("Ctrl+U")}, QKeySequence("Ctrl+U"), "Ctrl U", "Swap");

    QMenu* help = menuBar()->addMenu("&Help");
    QAction* about = help->addAction("&About Sharp-Data-Exchange");
    about->setMenuRole(QAction::AboutRole);
    connect(about, &QAction::triggered, this, [this] {
        QMessageBox::about(this, "Sharp-Data-Exchange",
                           "<b>Sharp-Data-Exchange " SDE_VERSION "</b><p>Converts files of Sharp pocket computers.</p>"
                           "<p>Built with Qt " QT_VERSION_STR ".</p>");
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
        h->addWidget(k);
        h->addWidget(l);
        h->addSpacing(8);
    };
    cap("Space", "Select", "grey", nullptr);
    for (const char* key : {"F3", "F5", "Ctrl U", "F6", "F8"})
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
    const QSignalBlocker quiet(commander_);
    commander_->setChecked(on);
}

// The GUI's own settings; those shared with `sde` are in ~/.sderc (D13).
void MainWindow::restore() {
    const QSettings s;
    restoreGeometry(s.value("window/geometry").toByteArray());
    setCommanderKeys(s.value("keys/commander", false).toBool());
    plan_->setChecked(s.value("convert/showPlan", true).toBool());
    convert_->restore(s);
}

void MainWindow::closeEvent(QCloseEvent* e) {
    QSettings s;
    s.setValue("window/geometry", saveGeometry());
    s.setValue("keys/commander", commander_->isChecked());
    s.setValue("convert/showPlan", plan_->isChecked());
    convert_->save(s);
    e->accept();
}
