#include "Widgets.hpp"

#include <QEvent>
#include <QLabel>
#include <QPainter>
#include <QPainterPath>

#include "Theme.hpp"

static constexpr int kTop = 9;   // how far the title rises above the frame

Panel::Panel(const QString& title, Kind kind, QWidget* parent) : QGroupBox(title, parent), kind_(kind) {
    setContentsMargins(0, kTop, 0, 0);
}

void Panel::setCorner(QWidget* corner) {
    corner_ = corner;
    corner->setParent(this);
    placeCorner();
}

// The corner asks for another size: its text changed.
bool Panel::event(QEvent* e) {
    if (e->type() == QEvent::LayoutRequest) placeCorner();
    return QGroupBox::event(e);
}

void Panel::placeCorner() {
    if (!corner_) return;
    const auto* l = qobject_cast<QLabel*>(corner_);
    corner_->setVisible(!l || !l->text().isEmpty());
    const QSize s = corner_->sizeHint();
    corner_->setGeometry(width() - s.width() - 10, qMax(0, kTop - s.height() / 2), s.width(), s.height());
    corner_->raise();
}

void Panel::resizeEvent(QResizeEvent* e) {
    QGroupBox::resizeEvent(e);
    placeCorner();
}

void Panel::paintEvent(QPaintEvent*) {
    const auto& c = theme::colours();
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    p.setPen(kind_ == Target ? c.targetEdge : c.hair);
    p.setBrush(kind_ == Nested ? c.statusBar : c.panel);
    p.drawRoundedRect(QRectF(0.5, kTop + 0.5, width() - 1, height() - kTop - 1), 6, 6);
    const QFont f = theme::heading(kind_ == Nested ? 11 : 12);
    p.setFont(f);
    const int w = QFontMetrics(f).horizontalAdvance(title().toUpper()) + 14;
    const QRect t(10, 0, w, 2 * kTop);
    p.fillRect(t.adjusted(0, 1, 0, -1), kind_ == Nested ? c.panel : c.ground);
    p.setPen(kind_ == Target ? c.legend : c.fg);
    p.drawText(t, Qt::AlignCenter, title());
}

OfferCard::OfferCard(const QString& title, const QString& about, const QString& result, QWidget* parent)
    : QRadioButton(title, parent), about_(about), result_(result) {
    setAttribute(Qt::WA_LayoutUsesWidgetRect);   // macOS: no overlap with the next card
    setAccessibleDescription(about + ", " + result);
    setToolTip(about);
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
}

void OfferCard::paintEvent(QPaintEvent*) {
    const auto& c = theme::colours();
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    const bool on = isChecked();
    p.setPen(QPen(on ? c.accent : c.hair, on ? 2 : 1));
    p.setBrush(on ? c.field : c.well);
    p.drawRoundedRect(QRectF(rect()).adjusted(1, 1, -1, -1), 4, 4);
    if (hasFocus()) {
        p.setPen(QPen(c.fg3, 1, Qt::DotLine));
        p.setBrush(Qt::NoBrush);
        p.drawRoundedRect(QRectF(rect()).adjusted(3.5, 3.5, -3.5, -3.5), 3, 3);
    }
    p.setPen(on ? c.accent : c.edge);
    p.setBrush(c.field);
    p.drawEllipse(QRectF(10.5, 8.5, 13, 13));
    if (on) {
        p.setPen(Qt::NoPen);
        p.setBrush(c.accent);
        p.drawEllipse(QRectF(14, 12, 6, 6));
    }
    const QRect in = rect().adjusted(32, 5, -10, -5);
    const QFont small = theme::mono(11);
    const int w = qMin(QFontMetrics(small).horizontalAdvance(result_) + 2, in.width() / 2);
    p.setFont(small);
    p.setPen(c.fg3);
    p.drawText(QRect(in.right() - w, in.top(), w, 16), Qt::AlignRight | Qt::AlignVCenter,
               QFontMetrics(small).elidedText(result_, Qt::ElideMiddle, w));
    const QFont bold = theme::body(13, QFont::Bold);
    p.setFont(bold);
    p.setPen(c.fg);
    p.drawText(QRect(in.left(), in.top(), in.width() - w - 8, 16), Qt::AlignLeft | Qt::AlignVCenter, text());
    const QFont f = theme::body(12);
    p.setFont(f);
    p.setPen(c.fg2);
    p.drawText(QRect(in.left(), in.top() + 16, in.width(), 16), Qt::AlignLeft | Qt::AlignVCenter,
               QFontMetrics(f).elidedText(about_, Qt::ElideRight, in.width()));
}

Faceplates::Faceplates(QWidget* parent) : QWidget(parent) {
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
}

void Faceplates::show(const QList<Plate>& plates) {
    plates_.clear();
    QStringList names;
    for (const Plate& p : plates) {
        names.append(p.name);
        if (plates_.size() == 3) continue;
        // The PC-1360K has the PC-1360's.
        QString key = p.key;
        if (key.endsWith('k')) key.chop(1);
        plates_.append({p, QPixmap(":/faceplates/" + key + ".jpg")});
    }
    setAccessibleName(names.join(", "));
    update();
}

void Faceplates::paintEvent(QPaintEvent*) {
    if (plates_.isEmpty()) return;
    const auto& c = theme::colours();
    QPainter p(this);
    p.setRenderHints(QPainter::SmoothPixmapTransform | QPainter::Antialiasing);
    const int n = int(plates_.size());
    const int caption = n > 1 ? 16 : 0;
    const int cell = width() / n;
    p.setFont(theme::body(11, QFont::DemiBold));
    for (int i = 0; i < n; ++i) {
        const auto& [plate, picture] = plates_[i];
        const QRect room(i * cell + 4, 1, cell - 8, height() - 2 - caption);
        const QSize s = picture.size().scaled(room.size(), Qt::KeepAspectRatio);
        const QRect r(room.center().x() - s.width() / 2, room.center().y() - s.height() / 2, s.width(), s.height());
        const qreal dpr = devicePixelRatioF();
        QPixmap scaled = picture.scaled(s * dpr, Qt::IgnoreAspectRatio, Qt::SmoothTransformation);
        p.drawPixmap(r, scaled);
        p.setPen(c.edge);
        p.drawRect(r);
        if (caption) {
            p.setPen(c.fg);
            p.drawText(QRect(i * cell, height() - caption, cell, caption), Qt::AlignCenter, plate.name);
        }
    }
}

QPushButton* button(const QString& text, const char* look) {
    auto* b = new QPushButton(text);
    b->setProperty("look", look);
    QFont f = theme::body(12, qstrcmp(look, "primary") ? QFont::DemiBold : QFont::Bold);
    f.setCapitalization(QFont::AllUppercase);
    f.setLetterSpacing(QFont::PercentageSpacing, 104);
    b->setFont(f);
    return b;
}

QLabel* label(const char* style, const QFont& font) {
    auto* l = new QLabel;
    l->setObjectName(QLatin1String(style));
    l->setFont(font);
    l->setWordWrap(true);
    l->setTextFormat(Qt::PlainText);
    return l;
}
