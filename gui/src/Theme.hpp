// The colours, fonts and style sheet of docs/gui-design/tokens.css, light and dark. Text
// fields, drop-downs, checkboxes, menus and scroll bars are left to the platform (D6).
#pragma once

#include <QColor>
#include <QFont>
#include <QString>
#include <QVariant>

class QApplication;
class QWidget;

namespace theme {

struct Colours {
    QColor ground, panel, field, well, altRow, statusBar, disabled, hair, edge;
    QColor off, chosenOff, chosenOffInk;   // text of a button that is off; one that is chosen and off
    QColor band, band2, bandInk, bandInk2;
    QColor fg, fg2, fg3;
    QColor accent, accentHi, accentLo, accentDeep, onAccent, legend, targetEdge;
    QColor lcd, lcdInk, lcdFrame;
    QColor button1, button2;
    QColor newBg, newDot, okInk, replBg, replDot, replInk, errBg, errDot, errInk;
};

// The colours now in force.
const Colours& colours();

// The square that stands for a kind of file, from the library's code ("kind.listing",
// "form.tokenized"): its fill and border.
struct Marker {
    QColor fill, ink;
};
Marker marker(const QString& code);

QFont body(int px, int weight = QFont::Normal);
QFont heading(int px);   // upper case, letter-spaced
QFont mono(int px, int weight = QFont::Normal);
// Sets a property the style sheet asks for.
void set(QWidget* widget, const char* property, const QVariant& value);
QFont keycap(int px);

// Loads the fonts, sets palette and style sheet, and follows the system's light or dark.
void apply(QApplication& app);
// "light", "dark", or anything else: as the system.
void setAppearance(QApplication& app, const QString& appearance);
// For the tests' pictures.
void setDark(QApplication& app, bool dark);

}  // namespace theme
