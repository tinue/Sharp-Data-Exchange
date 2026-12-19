// The design's own parts (D6), painted: the panel with its title on the frame, the
// conversion card, the faceplates.
#pragma once

#include <QGroupBox>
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
    QSize sizeHint() const override { return {240, 42}; }
    QSize minimumSizeHint() const override { return {160, 42}; }

protected:
    void paintEvent(QPaintEvent*) override;
    bool hitButton(const QPoint& p) const override { return rect().contains(p); }

private:
    QString about_;
};

// One channel of Put and Get: a radio button drawn as a card, with its state at the right.
class LinkCard : public QRadioButton {
    Q_OBJECT
public:
    explicit LinkCard(const QString& title, QWidget* parent = nullptr);
    void show(const QString& state, bool there, const QString& detail, const QString& about);
    const QString& state() const { return state_; }
    const QString& detail() const { return detail_; }
    QSize sizeHint() const override { return {280, 62}; }
    QSize minimumSizeHint() const override { return {200, 62}; }

protected:
    void paintEvent(QPaintEvent*) override;
    bool hitButton(const QPoint& p) const override { return rect().contains(p); }

private:
    QString state_, detail_, about_;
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

// A button of the design: "plain", "primary", or "left" and "right" of a pair.
QPushButton* button(const QString& text, const char* look = "plain");
// A label of a named style ("lcd", "small", "pill", "warning") that wraps.
QLabel* label(const char* style, const QFont& font);
