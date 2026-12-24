#include "Theme.hpp"

#include <QApplication>
#include <QDirIterator>
#include <QFontDatabase>
#include <QPalette>
#include <QStyle>
#include <QStyleHints>
#include <QWidget>

namespace theme {

namespace {

Colours light() {
    Colours c;
    c.ground = "#bcc1c6"; c.panel = "#dcdfe2"; c.field = "#eef0f2"; c.well = "#cfd3d7"; c.altRow = "#e4e7ea";
    c.statusBar = "#d3d6d9"; c.disabled = "#d0d3d6"; c.hair = "#9a9ea3"; c.edge = "#7f848a";
    c.band = "#443a31"; c.band2 = "#2b2622"; c.bandInk = "#ecebe7"; c.bandInk2 = "#c9c2b8";
    c.fg = "#161616"; c.fg2 = "#2b2f33"; c.fg3 = "#3a3e43";
    c.accent = "#d4683a"; c.accentHi = "#e0784a"; c.accentLo = "#c85e30"; c.accentDeep = "#9e4a22"; c.onAccent = "#151210";
    c.legend = "#8f2a22"; c.targetEdge = "#b9744f";
    c.lcd = "#a6b19e"; c.lcdInk = "#202818"; c.lcdFrame = "#80858a";
    c.button1 = "#e8eaec"; c.button2 = "#c6c9cc";
    c.newBg = "#c9d3c2"; c.newDot = "#3d6b2f"; c.okInk = "#2f5e24";
    c.replBg = "#e8cdbd"; c.replDot = "#d4683a"; c.replInk = "#7a2418";
    c.errBg = "#efcdb8"; c.errDot = "#8f2a22"; c.errInk = "#8f2a22";
    c.warnBg = "#efe6c4"; c.warnDot = "#a87d12";
    return c;
}

Colours dark() {
    Colours c = light();
    c.ground = "#1c1916"; c.panel = "#2a2521"; c.field = "#36302a"; c.well = "#231f1c"; c.altRow = "#302a25";
    c.statusBar = "#2f2924"; c.disabled = "#2f2a25"; c.hair = "#4f463d"; c.edge = "#5c5249";
    c.band2 = "#4b3426";
    c.fg = "#ecebe7"; c.fg2 = "#d6d0c6"; c.fg3 = "#b3aca1";
    c.accentDeep = "#f0a070"; c.legend = "#e8846a";
    c.button1 = "#4d453e"; c.button2 = "#38312b";
    c.newBg = "#2c3a27"; c.newDot = "#7fbf6a"; c.okInk = "#8fd07a";
    c.replBg = "#4a2e20"; c.replInk = "#f0936a";
    c.errBg = "#5c2e1e"; c.errInk = "#f6c4a8";
    c.warnBg = "#433a1c"; c.warnDot = "#d9b03c";
    return c;
}

bool isDark = false;
Colours current = light();

QString sheet() {
    const Colours& c = current;
    QString s = R"(
#central { background: %ground; }
QToolBar#modes { background: %band; border: 0; spacing: 4px; padding: 4px 8px; }
QToolBar#modes QToolButton { color: %bandInk; background: transparent; border: 0; border-bottom: 2px solid transparent;
    padding: 7px 16px; }
QToolBar#modes QToolButton:hover { background: rgba(255,255,255,0.08); }
QToolBar#modes QToolButton:checked { background: rgba(212,104,58,0.22); border-bottom: 2px solid %accent; }
QToolBar#modes QToolButton:disabled { color: rgba(236,235,231,0.40); }
QPushButton[look="plain"], QPushButton[look="primary"], QPushButton[look="left"], QPushButton[look="mid"], QPushButton[look="right"] {
    color: %fg; border: 1px solid %edge; border-radius: 5px; padding: 0 12px; min-height: 26px;
    background: qlineargradient(x1:0,y1:0,x2:0,y2:1, stop:0 %button1, stop:1 %button2); }
QPushButton[place="true"] { padding: 0 3px; min-height: 24px; }
QPushButton[compact="true"] { padding: 0 8px; min-height: 20px; }
QPushButton[look="plain"]:pressed { background: %button2; }
QPushButton[look="plain"]:focus, QPushButton[look="left"]:focus, QPushButton[look="mid"]:focus, QPushButton[look="right"]:focus { border: 1px solid %accent; }
QPushButton[look="primary"] { color: %onAccent; border-color: %accentDeep; min-height: 34px;
    background: qlineargradient(x1:0,y1:0,x2:0,y2:1, stop:0 %accentHi, stop:1 %accentLo); }
QPushButton[look="primary"]:pressed { background: %accentLo; }
QPushButton[look="primary"]:focus { border: 2px solid %accentDeep; }
QPushButton[look="left"] { border-top-right-radius: 0; border-bottom-right-radius: 0; border-right: 0; }
QPushButton[look="mid"] { border-radius: 0; border-right: 0; }
QPushButton[look="right"] { border-top-left-radius: 0; border-bottom-left-radius: 0; }
QPushButton[look="left"]:checked, QPushButton[look="mid"]:checked, QPushButton[look="right"]:checked { background: %accent; color: %onAccent; }
QPushButton[side="source"]:checked { background: %band; color: %bandInk; }
QLabel#state { background: %panel; color: %fg3; padding: 0 4px; }
QPushButton[look]:disabled { color: %fg3; background: %disabled; border-color: %hair; }
QPushButton[look="left"]:checked:disabled, QPushButton[look="mid"]:checked:disabled, QPushButton[look="right"]:checked:disabled { background: %edge; color: %field; }
QTreeView#files { background: %field; border: 1px solid %hair; outline: 0; }
QTreeView#files QHeaderView { background: %band; }
QTreeView#files QHeaderView::section { background: %band; color: %bandInk; border: 0; padding: 4px 8px 4px 4px; }
QPlainTextEdit#paper { background: #f6f3ea; color: #2a2a30; border: 1px solid %edge; border-radius: 3px; padding: 3px 6px; }
QListWidget#lcd, QLabel#lcd { background: %lcd; color: %lcdInk; border: 4px solid %lcdFrame; border-radius: 6px;
    padding: 3px 6px; selection-background-color: %lcdInk; selection-color: %lcd; }
QLabel#pill { background: %well; color: %fg; border: 1px solid %hair; border-radius: 4px; padding: 4px 6px; }
QLabel#phase { background: %well; color: %fg3; border: 1px solid %hair; border-radius: 4px; padding: 4px 8px; }
QLabel#phase[done="true"] { background: %newBg; color: %fg; border-color: %newDot; }
QLabel#lcd[inline="true"] { border: 1px solid %lcdFrame; border-radius: 3px; padding: 1px 6px; }
QLabel#arrow { background: %accent; color: %onAccent; border-radius: 4px; padding: 3px 8px; }
QLabel#legend { color: %legend; }
QFrame#rule { background: %hair; border: 0; }
QLabel#step { color: %fg; }
QLabel#cap { background: %band; color: %bandInk; border-radius: 4px; }
QScrollArea#steps, QScrollArea#steps > QWidget > QWidget { background: transparent; border: 0; }
QLabel#small { color: %fg3; }
QLabel#small[alarm="true"] { color: %legend; }
QLabel#outcome[alarm="true"] { color: %errInk; }
QScrollArea#channel, QScrollArea#channel > QWidget > QWidget { background: transparent; border: 0; }
QDialog#settings { background: %ground; }
QListWidget#pages { background: %statusBar; border: 0; padding: 10px 6px 0 6px; border-right: 1px solid %hair; outline: 0; }
QListWidget#pages::item { color: %fg; border-left: 3px solid transparent; border-radius: 5px; padding-left: 7px; }
QListWidget#pages::item:selected { background: %ground; border-left: 3px solid %accent; }
QListWidget#pages::item:hover:!selected { background: %well; }
QWidget#legendbox { background: %statusBar; border-right: 1px solid %hair; }
QListWidget#order { background: %field; border: 1px solid %hair; outline: 0; }
QFrame#table { background: %field; border: 1px solid %hair; }
QWidget#tablehead { background: %band; }
QWidget#tablehead QLabel { color: %bandInk; }
QLabel#warning { background: %errBg; color: %errInk; border: 1px solid %errDot; border-radius: 4px; padding: 6px 8px; }
QScrollArea#offers, QScrollArea#offers > QWidget > QWidget { background: transparent; border: 0; }
QWidget#keybar { background: %well; border-top: 1px solid %hair; }
QStatusBar { background: %statusBar; color: %fg2; border-top: 1px solid %hair; }
QStatusBar::item { border: 0; }
QStatusBar QLabel { padding-left: 10px; }
QSplitter::handle { background: transparent; }
)";
    const std::pair<const char*, QColor> names[] = {
        // Longer names first: %band2 before %band.
        {"%accentDeep", c.accentDeep}, {"%accentHi", c.accentHi}, {"%accentLo", c.accentLo}, {"%accent", c.accent},
        {"%bandInk", c.bandInk}, {"%band", c.band}, {"%button1", c.button1}, {"%button2", c.button2},
        {"%disabled", c.disabled}, {"%edge", c.edge}, {"%errBg", c.errBg}, {"%errDot", c.errDot}, {"%errInk", c.errInk},
        {"%fg2", c.fg2}, {"%fg3", c.fg3}, {"%fg", c.fg}, {"%field", c.field}, {"%ground", c.ground}, {"%hair", c.hair}, {"%legend", c.legend},
        {"%lcdFrame", c.lcdFrame}, {"%lcdInk", c.lcdInk}, {"%lcd", c.lcd}, {"%newBg", c.newBg}, {"%newDot", c.newDot}, {"%onAccent", c.onAccent},
        {"%panel", c.panel}, {"%statusBar", c.statusBar}, {"%well", c.well}};
    for (const auto& [name, colour] : names) s.replace(name, colour.name());
    return s;
}

void refresh(QApplication& app) {
    current = isDark ? dark() : light();
    // The text beside the native fields; every other role stays the platform's.
    QPalette p;
    for (const auto group : {QPalette::Active, QPalette::Inactive}) p.setColor(group, QPalette::WindowText, current.fg);
    QColor off = current.fg;
    off.setAlphaF(0.45f);
    p.setColor(QPalette::Disabled, QPalette::WindowText, off);
    app.setPalette(p);
    app.setStyleSheet(sheet());
    for (QWidget* w : app.allWidgets()) w->update();
}

}  // namespace

const Colours& colours() { return current; }

Marker marker(const QString& code) {
    const auto has = [&](const char* part) { return code.contains(QLatin1String(part)); };
    const auto pick = [](const char* f, const char* i, const char* df, const char* di) {
        return isDark ? Marker{QColor(df), QColor(di)} : Marker{QColor(f), QColor(i)};
    };
    if (has("wav") || has("tape") || has("data")) return pick("#b7c7ae", "#1f3a1a", "#2f4229", "#cfe3c3");
    if (has("listing")) return pick("#a6b19e", "#202818", "#a6b19e", "#202818");
    if (has("tokenized") || has("basic")) return pick("#c9c2b8", "#2b2622", "#4a4038", "#e6ddd0");
    if (has("assembly") || has("machine") || has("header-added")) return pick("#cfc3d6", "#3c1f4a", "#43354d", "#e3d3ee");
    if (has("unknown") || has("header-stripped")) return pick("#efcdb8", "#7a2418", "#5c2e1e", "#f6c4a8");
    return pick("#c3c7cb", "#2b2f33", "#3a3530", "#d6d0c6");
}

QFont body(int px, int weight) {
    QFont f("Archivo");
    f.setPixelSize(px);
    f.setWeight(QFont::Weight(weight));
    return f;
}

QFont heading(int px) {
    QFont f = body(px, QFont::Bold);
    f.setCapitalization(QFont::AllUppercase);
    f.setLetterSpacing(QFont::PercentageSpacing, 107);
    return f;
}

QFont mono(int px, int weight) {
    QFont f("IBM Plex Mono");
    f.setStyleHint(QFont::Monospace);
    f.setPixelSize(px);
    f.setWeight(QFont::Weight(weight));
    return f;
}

void set(QWidget* w, const char* property, const QVariant& value) {
    if (w->property(property) == value) return;
    w->setProperty(property, value);
    w->style()->unpolish(w);
    w->style()->polish(w);
}

QFont keycap(int px) {
    QFont f("Barlow Condensed");
    f.setPixelSize(px);
    f.setWeight(QFont::Bold);
    return f;
}

static void follow(QApplication& app, bool dark) {
    isDark = dark;
    refresh(app);
}

void setDark(QApplication& app, bool dark) {
#if QT_VERSION >= QT_VERSION_CHECK(6, 8, 0)
    app.styleHints()->setColorScheme(dark ? Qt::ColorScheme::Dark : Qt::ColorScheme::Light);   // the native controls
#endif
    follow(app, dark);
}

void setAppearance(QApplication& app, const QString& appearance) {
    const bool own = appearance == "light" || appearance == "dark";
#if QT_VERSION >= QT_VERSION_CHECK(6, 8, 0)
    QStyleHints* hints = app.styleHints();
    hints->setColorScheme(!own ? Qt::ColorScheme::Unknown : appearance == "dark" ? Qt::ColorScheme::Dark : Qt::ColorScheme::Light);
    follow(app, own ? appearance == "dark" : hints->colorScheme() == Qt::ColorScheme::Dark);
#else
    // The native controls stay as the system has them.
    if (own) follow(app, appearance == "dark");
#endif
}

void apply(QApplication& app) {
    QDirIterator fonts(":/fonts");
    while (fonts.hasNext()) QFontDatabase::addApplicationFont(fonts.next());
    app.setFont(body(13));
#if QT_VERSION >= QT_VERSION_CHECK(6, 5, 0)
    QStyleHints* hints = app.styleHints();
    follow(app, hints->colorScheme() == Qt::ColorScheme::Dark);
    QObject::connect(hints, &QStyleHints::colorSchemeChanged, &app,
                     [&app](Qt::ColorScheme s) { follow(app, s == Qt::ColorScheme::Dark); });
#else
    follow(app, app.palette().color(QPalette::Window).lightness() < 128);
#endif
}

}  // namespace theme
