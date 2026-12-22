// The design's own parts (D6), painted: the panel with its title on the frame, the
// conversion card, the faceplates.
#pragma once

#include <QComboBox>
#include <QGroupBox>
#include <QListWidget>
#include <QProgressBar>
#include <QPushButton>
#include <QRadioButton>

class QLabel;

// A group box with its title on the frame; `corner` sits on the frame at the right.
class Panel : public QGroupBox {
    Q_OBJECT
public:
    enum Kind { Plain, Target, Nested };
    explicit Panel(const QString& title, Kind kind = Plain, QWidget* parent = nullptr);
    void setCorner(QWidget* corner);

protected:
    bool event(QEvent* e) override;
    void paintEvent(QPaintEvent*) override;
    void resizeEvent(QResizeEvent*) override;

private:
    void placeCorner();
    Kind kind_;
    QWidget* corner_ = nullptr;
};

// One conversion: a radio button drawn as a card.
class OfferCard : public QRadioButton {
    Q_OBJECT
public:
    OfferCard(const QString& title, const QString& about, QWidget* parent = nullptr);
    void setHint(const QString& hint);   // at the right of the title: "-f ascii"
    void setLines(int lines);            // of the text below the title
    QSize sizeHint() const override { return {240, 26 + 16 * lines_}; }
    QSize minimumSizeHint() const override { return {160, 26 + 16 * lines_}; }

protected:
    void paintEvent(QPaintEvent*) override;
    bool hitButton(const QPoint& p) const override { return rect().contains(p); }

private:
    QString about_, hint_;
    int lines_ = 1;
};

// One link of Put and Get: a radio button drawn as a card, with a dot for its state. The rest
// is in its tooltip.
class LinkCard : public QRadioButton {
    Q_OBJECT
public:
    explicit LinkCard(const QString& title, QWidget* parent = nullptr);
    void show(const QString& state, bool there, const QString& detail, const QString& about);
    const QString& state() const { return state_; }
    const QString& detail() const { return detail_; }
    QSize sizeHint() const override { return {170, 32}; }
    QSize minimumSizeHint() const override { return {130, 32}; }

protected:
    void paintEvent(QPaintEvent*) override;
    bool hitButton(const QPoint& p) const override { return rect().contains(p); }

private:
    QString state_, detail_;
    bool there_ = false;
};

// A progress bar of the design, also the level of an audio input.
class Meter : public QProgressBar {
    Q_OBJECT
public:
    enum Look { Busy, Good, Stopped, Bad };
    explicit Meter(int height, QWidget* parent = nullptr);
    void setLook(Look look);

protected:
    void paintEvent(QPaintEvent*) override;

private:
    Look look_ = Busy;
};

// How a transfer ended: a mark, a title, what it means, and what to type next, with a Copy button.
class ResultBox : public QWidget {
    Q_OBJECT
public:
    enum Kind { Good, Warning, Error };
    explicit ResultBox(QWidget* parent = nullptr);
    void show(Kind kind, const QString& title, const QString& text, const QStringList& typed = {});
    QString title() const;
    QString text() const;
    QString typed() const;

protected:
    void paintEvent(QPaintEvent*) override;

private:
    Kind kind_ = Good;
    QLabel *title_, *text_, *typed_;
    QPushButton* copy_;
};

// Up to three faceplates side by side, each with its name when there are several.
class Faceplates : public QWidget {
    Q_OBJECT
public:
    struct Plate {
        QString key, name;
    };
    explicit Faceplates(QWidget* parent = nullptr);
    void show(const QList<Plate>& plates);
    QSize sizeHint() const override { return {220, 74}; }

protected:
    void paintEvent(QPaintEvent*) override;

private:
    QList<std::pair<Plate, QPixmap>> plates_;
};

// Where a setting's value comes from, with a button back to the default when there is one.
class Origin : public QWidget {
    Q_OBJECT
public:
    enum Kind { BuiltIn, Shared, Computer, Own };
    explicit Origin(QWidget* parent = nullptr);
    void show(Kind kind, const QString& text, bool resettable);
    const QString& text() const { return text_; }
    QSize sizeHint() const override;

signals:
    void reset();

protected:
    void paintEvent(QPaintEvent*) override;
    void resizeEvent(QResizeEvent*) override;

private:
    int chipWidth() const;
    Kind kind_ = BuiltIn;
    QString text_;
    QPushButton* reset_;
};

// Words in small frames, on as many lines as they need: the links of a computer.
class Chips : public QWidget {
    Q_OBJECT
public:
    explicit Chips(QWidget* parent = nullptr);
    void show(const QStringList& words, bool own);   // own: set for this computer

protected:
    void paintEvent(QPaintEvent*) override;
    void resizeEvent(QResizeEvent*) override;

private:
    QList<QRect> frames() const;   // one per word
    void fit();                    // as high as the lines need
    QStringList words_;
    bool own_ = false;
};

// Things in an order the user chooses by dragging or with Up and Down, each ticked or not.
class OrderList : public QListWidget {
    Q_OBJECT
public:
    struct Entry {
        QString key, name, note, picture;   // `picture`: a faceplate, or empty
        bool on;
    };
    explicit OrderList(QWidget* parent = nullptr);
    void show(const QList<Entry>& entries);   // the current one stays current
    QStringList ticked() const;               // in order
    QString currentKey() const;
    void select(const QString& key);
    void move(int by);                        // the current one
    void toggle(int row);

signals:
    void edited();   // by the user; safe to call show() from

protected:
    void dropEvent(QDropEvent* e) override;
    void keyPressEvent(QKeyEvent* e) override;
};

// A list of folders and images. One that is too long loses its beginning: the end tells them apart.
class PlaceBox : public QComboBox {
    Q_OBJECT
public:
    explicit PlaceBox(const QString& name, QWidget* parent = nullptr);

protected:
    void paintEvent(QPaintEvent*) override;
};

// A dot for whether something is there, and its state, as rich text.
QString stateText(bool there, const QString& text);
// Null if there is no picture of it (PC-1460, PC-1261).
QPixmap faceplate(const QString& computer);
// A button of the design: "plain", "primary", or "left" and "right" of a pair.
QPushButton* button(const QString& text, const char* look = "plain");
// A label of a named style ("lcd", "small", "pill", "warning") that wraps.
QLabel* label(const char* style, const QFont& font);
