// The design's own parts (D6), painted: the panel with its title on the frame, the
// conversion card, the faceplates.
#pragma once

#include <QGroupBox>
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
    OfferCard(const QString& title, const QString& about, const QString& result, QWidget* parent = nullptr);
    QSize sizeHint() const override { return {240, 42}; }
    QSize minimumSizeHint() const override { return {160, 42}; }

protected:
    void paintEvent(QPaintEvent*) override;
    bool hitButton(const QPoint& p) const override { return rect().contains(p); }

private:
    QString about_, result_;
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
