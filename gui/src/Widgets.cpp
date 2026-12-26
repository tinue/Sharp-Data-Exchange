#include "Widgets.hpp"

#include <QApplication>
#include <QClipboard>
#include <QDropEvent>
#include <QEvent>
#include <QGridLayout>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QLabel>
#include <QLocale>
#include <QPainter>
#include <QPainterPath>
#include <QMouseEvent>
#include <QStyledItemDelegate>
#include <QStylePainter>
#include <QVBoxLayout>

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
    p.setPen(kind_ == Target ? c.targetEdge : kind_ == Source ? c.band : c.hair);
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

// The frame and the focus that both cards have.
static void paintCard(QPainter& p, const QRadioButton* card) {
    const auto& c = theme::colours();
    const bool on = card->isChecked();
    p.setRenderHint(QPainter::Antialiasing);
    if (!card->isEnabled()) p.setOpacity(0.5);
    p.setPen(QPen(on ? c.accentLo : c.hair, on ? 2 : 1));   // darker: 3:1 on the panel
    p.setBrush(on ? c.field : c.well);
    p.drawRoundedRect(QRectF(card->rect()).adjusted(1, 1, -1, -1), 4, 4);
    if (card->hasFocus()) {
        p.setPen(QPen(c.fg3, 1, Qt::DotLine));
        p.setBrush(Qt::NoBrush);
        p.drawRoundedRect(QRectF(card->rect()).adjusted(3.5, 3.5, -3.5, -3.5), 3, 3);
    }
}

OfferCard::OfferCard(const QString& title, const QString& about, QWidget* parent)
    : QRadioButton(title, parent), about_(about) {
    setAttribute(Qt::WA_LayoutUsesWidgetRect);   // macOS: no overlap with the next card
    setAccessibleDescription(about);
    setToolTip(about);
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
}

void OfferCard::setHint(const QString& hint) {
    hint_ = hint;
    update();
}

void OfferCard::setLines(int lines) {
    lines_ = lines;
    updateGeometry();
}

void OfferCard::paintEvent(QPaintEvent*) {
    const auto& c = theme::colours();
    QPainter p(this);
    paintCard(p, this);
    p.setPen(isChecked() ? c.accent : c.edge);
    p.setBrush(c.field);
    p.drawEllipse(QRectF(10.5, 8.5, 13, 13));
    if (isChecked()) {
        p.setPen(Qt::NoPen);
        p.setBrush(c.accent);
        p.drawEllipse(QRectF(14, 12, 6, 6));
    }
    const QRect in = rect().adjusted(32, 5, -10, -5);
    p.setFont(theme::body(13, QFont::Bold));
    p.setPen(c.fg);
    p.drawText(QRect(in.left(), in.top(), in.width(), 16), Qt::AlignLeft | Qt::AlignVCenter, text());
    p.setPen(c.fg2);
    if (!hint_.isEmpty()) {
        p.setFont(theme::mono(11));
        p.drawText(QRect(in.left(), in.top(), in.width(), 16), Qt::AlignRight | Qt::AlignVCenter, hint_);
    }
    const QFont f = theme::body(12);
    p.setFont(f);
    const QRect room(in.left(), in.top() + 16, in.width(), 16 * lines_);
    if (lines_ == 1) p.drawText(room, Qt::AlignLeft | Qt::AlignVCenter, QFontMetrics(f).elidedText(about_, Qt::ElideRight, in.width()));
    else p.drawText(room, Qt::AlignLeft | Qt::AlignTop | Qt::TextWordWrap, about_);
}

LinkCard::LinkCard(const QString& title, QWidget* parent) : QRadioButton(title, parent) {
    setAttribute(Qt::WA_LayoutUsesWidgetRect);
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
}

void LinkCard::show(const QString& state, bool there, const QString& detail, const QString& about) {
    state_ = state;
    there_ = there;
    QStringList all{state, detail, about};
    all.removeAll(QString());
    setAccessibleDescription(all.join(", "));
    setToolTip(all.join('\n'));
    update();
}

void LinkCard::setUsual(bool usual) {
    usual_ = usual;
    update();
}

void LinkCard::paintEvent(QPaintEvent*) {
    const auto& c = theme::colours();
    QPainter p(this);
    paintCard(p, this);
    const int middle = height() / 2;
    p.setPen(Qt::NoPen);
    p.setBrush(there_ ? c.newDot : c.edge);
    p.drawEllipse(QRectF(10, middle - 4, 8, 8));
    const QRect in = rect().adjusted(26, 0, -10, 0);
    const QFont f = theme::body(13, QFont::Bold);
    p.setFont(f);
    p.setPen(c.fg);
    p.drawText(in, Qt::AlignLeft | Qt::AlignVCenter, text());
    int left = in.left() + QFontMetrics(f).horizontalAdvance(text()) + 8;
    if (usual_) {
        const QFont small = theme::body(10, QFont::Bold);
        const QRect tag(left, middle - 7, QFontMetrics(small).horizontalAdvance("DEFAULT") + 10, 15);
        p.setPen(c.hair);
        p.setBrush(Qt::NoBrush);
        p.drawRoundedRect(QRectF(tag).adjusted(0.5, 0.5, -0.5, -0.5), 3, 3);
        p.setFont(small);
        p.setPen(c.fg2);
        p.drawText(tag, Qt::AlignCenter, "DEFAULT");
        left = tag.right() + 8;
    }
    const QFont of = theme::body(12);
    p.setFont(of);
    p.setPen(c.fg2);
    const QRect room(left, 0, in.right() - left, height());
    p.drawText(room, Qt::AlignRight | Qt::AlignVCenter, QFontMetrics(of).elidedText(state_, Qt::ElideRight, room.width()));
}

Meter::Meter(int height, QWidget* parent) : QProgressBar(parent) {
    setFixedHeight(height);
    setRange(0, 1000);
    setValue(0);
    setTextVisible(false);
}

void Meter::setLook(Look look) {
    look_ = look;
    update();
}

void Meter::paintEvent(QPaintEvent*) {
    const auto& c = theme::colours();
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    const QRectF r = QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5);
    QPainterPath frame;
    frame.addRoundedRect(r, 3, 3);
    p.fillPath(frame, c.field);
    if (value() > minimum()) {
        QRectF done = r;
        done.setWidth(r.width() * (value() - minimum()) / qMax(1, maximum() - minimum()));
        p.save();
        p.setClipPath(frame);
        p.fillRect(done, look_ == Good ? c.newDot : look_ == Stopped ? c.edge : look_ == Bad ? c.errDot : c.accent);
        p.restore();
    }
    p.setPen(c.hair);
    p.drawPath(frame);
}

Faceplate::Faceplate(QWidget* parent) : QWidget(parent) {
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
}

void Faceplate::show(const QString& computer, const QString& name) {
    name_ = name;
    picture_ = computer.isEmpty() ? QPixmap() : faceplate(computer);
    setAccessibleName(name);
    update();
}

void Faceplate::paintEvent(QPaintEvent*) {
    const auto& c = theme::colours();
    QPainter p(this);
    p.setRenderHints(QPainter::SmoothPixmapTransform | QPainter::Antialiasing);
    const QRect room(4, 1, width() - 8, height() - 2);
    if (picture_.isNull()) {
        p.setFont(theme::body(11, QFont::DemiBold));
        p.setPen(c.fg);
        p.drawText(room, Qt::AlignCenter, name_);
        return;
    }
    const QSize s = picture_.size().scaled(room.size(), Qt::KeepAspectRatio);
    const QRect r(room.center().x() - s.width() / 2, room.center().y() - s.height() / 2, s.width(), s.height());
    p.drawPixmap(r, picture_.scaled(s * devicePixelRatioF(), Qt::IgnoreAspectRatio, Qt::SmoothTransformation));
    p.setPen(c.edge);
    p.drawRect(r);
}

static const QFont& chipFont() {
    static const QFont f = theme::body(10, QFont::Bold);
    return f;
}

Origin::Origin(QWidget* parent) : QWidget(parent), reset_(button("↺")) {
    reset_->setParent(this);
    reset_->setStyleSheet("padding: 0; min-height: 16px;");
    reset_->setToolTip("Back to the default");
    reset_->setAccessibleName("Back to the default");
    reset_->hide();
    setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Fixed);
    connect(reset_, &QPushButton::clicked, this, &Origin::reset);
}

int Origin::chipWidth() const { return QFontMetrics(chipFont()).horizontalAdvance(text_) + 13; }
QSize Origin::sizeHint() const { return {chipWidth() + (reset_->isHidden() ? 0 : 28), 18}; }

void Origin::show(Kind kind, const QString& text, bool resettable) {
    kind_ = kind;
    text_ = text;
    reset_->setVisible(resettable);
    setAccessibleName(text);
    updateGeometry();
    resizeEvent(nullptr);
    update();
}

void Origin::resizeEvent(QResizeEvent*) { reset_->setGeometry(chipWidth() + 4, (height() - 18) / 2, 24, 18); }

void Origin::paintEvent(QPaintEvent*) {
    const auto& c = theme::colours();
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    const QRectF r(0.5, (height() - 15) / 2 + 0.5, chipWidth() - 1, 14);
    p.setPen(kind_ == Shared ? c.band : kind_ == Computer ? c.accent : kind_ == Own ? c.well : c.hair);
    p.setBrush(kind_ == Shared ? c.band : kind_ == Own ? c.well : c.panel);
    p.drawRoundedRect(r, 3, 3);
    p.setFont(chipFont());
    p.setPen(kind_ == Shared ? c.bandInk : kind_ == Computer ? c.accentDeep : c.fg3);
    p.drawText(r, Qt::AlignCenter, text_);
}

Chips::Chips(QWidget* parent) : QWidget(parent) {
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
}

void Chips::show(const QStringList& words, bool own) {
    words_ = words;
    own_ = own;
    setAccessibleName(words.join(", "));
    fit();
    update();
}

void Chips::fit() {
    const QList<QRect> all = frames();
    setFixedHeight(all.isEmpty() ? 22 : all.last().bottom() + 3);
}

void Chips::resizeEvent(QResizeEvent*) { fit(); }

QList<QRect> Chips::frames() const {
    const QFontMetrics m(theme::body(11, QFont::DemiBold));
    QList<QRect> all;
    int x = 0, y = 2;
    for (const QString& w : words_) {
        const int wide = m.horizontalAdvance(w) + 15;
        if (x > 0 && x + wide > width()) {
            x = 0;
            y += 22;
        }
        all.append({x, y, wide, 18});
        x += wide + 4;
    }
    return all;
}

void Chips::paintEvent(QPaintEvent*) {
    const auto& c = theme::colours();
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    const QFont f = theme::body(11, QFont::DemiBold);
    p.setFont(f);
    QColor tint = c.accent;
    tint.setAlphaF(0.2f);
    const QList<QRect> all = frames();
    for (qsizetype i = 0; i < all.size(); ++i) {
        const QRectF r = QRectF(all[i]).adjusted(0.5, 0.5, -0.5, -0.5);
        p.setPen(own_ ? c.accent : c.hair);
        p.setBrush(own_ ? tint : c.altRow);
        p.drawRoundedRect(r, 3, 3);
        p.setPen(c.fg);
        p.drawText(r, Qt::AlignCenter, words_[i]);
    }
}

namespace {

enum OrderRole { KeyRole = Qt::UserRole, NoteRole, PictureRole };

// Grip, checkbox, number, faceplate, name, note.
class OrderDelegate : public QStyledItemDelegate {
public:
    using QStyledItemDelegate::QStyledItemDelegate;

    static QRect box(const QRect& row) { return {row.left() + 26, row.center().y() - 7, 16, 16}; }

    QSize sizeHint(const QStyleOptionViewItem&, const QModelIndex& i) const override {
        return {200, i.data(PictureRole).toString().isEmpty() ? 30 : 35};
    }

    void paint(QPainter* p, const QStyleOptionViewItem& o, const QModelIndex& i) const override {
        const auto& c = theme::colours();
        const QRect r = o.rect;
        const bool on = i.data(Qt::CheckStateRole).toInt() == Qt::Checked;
        p->save();
        p->fillRect(r, i.row() % 2 ? c.altRow : c.field);
        if (o.state & QStyle::State_Selected) {
            QColor tint = c.accent;
            tint.setAlphaF(0.2f);
            p->fillRect(r, tint);
            p->fillRect(QRect(r.left(), r.top(), 3, r.height()), c.accent);
        }
        p->setPen(Qt::NoPen);
        p->setBrush(c.edge);
        for (int k = 0; k < 6; ++k) p->drawRect(r.left() + 10 + 5 * (k % 2), r.center().y() - 5 + 5 * (k / 2), 2, 2);
        QStyleOptionButton b;
        b.rect = box(r);
        b.palette = o.palette;
        b.state = QStyle::State_Enabled | (on ? QStyle::State_On : QStyle::State_Off) | (o.state & QStyle::State_Active);
        (o.widget ? o.widget->style() : QApplication::style())->drawPrimitive(QStyle::PE_IndicatorCheckBox, &b, p, o.widget);
        if (!on) p->setOpacity(0.55);
        int x = r.left() + 50;
        const auto text = [&](const QFont& f, const QColor& colour, const QString& s, int w, Qt::Alignment a) {
            p->setFont(f);
            p->setPen(colour);
            p->drawText(QRect(x, r.top(), w, r.height()), a | Qt::AlignVCenter, QFontMetrics(f).elidedText(s, Qt::ElideRight, w));
            x += w;
        };
        text(theme::mono(12), c.fg3, QString::number(i.row() + 1) + '.', 22, Qt::AlignLeft);
        if (const QString key = i.data(PictureRole).toString(); !key.isEmpty()) {
            if (const QPixmap plate = faceplate(key); !plate.isNull()) {
                const QSize s = plate.size().scaled(54, r.height() - 6, Qt::KeepAspectRatio);
                const QRect at(x + (54 - s.width()) / 2, r.center().y() - s.height() / 2, s.width(), s.height());
                const qreal dpr = o.widget ? o.widget->devicePixelRatioF() : 1;
                p->drawPixmap(at, plate.scaled(s * dpr, Qt::IgnoreAspectRatio, Qt::SmoothTransformation));
            }
            x += 62;
        }
        const QFont f = theme::body(13, QFont::DemiBold);
        const QString name = i.data(Qt::DisplayRole).toString();
        text(f, c.fg, name, QFontMetrics(f).horizontalAdvance(name) + 2, Qt::AlignLeft);
        x += 8;
        text(theme::body(11), c.fg3, i.data(NoteRole).toString(), qMax(0, r.right() - 8 - x), Qt::AlignRight);
        p->restore();
    }

    bool editorEvent(QEvent* e, QAbstractItemModel*, const QStyleOptionViewItem& o, const QModelIndex& i) override {
        if (e->type() != QEvent::MouseButtonRelease) return false;
        const auto* m = static_cast<QMouseEvent*>(e);
        if (m->button() != Qt::LeftButton || !box(o.rect).adjusted(-4, -6, 4, 6).contains(m->position().toPoint())) return false;
        static_cast<OrderList*>(parent())->toggle(i.row());
        return true;
    }
};

}  // namespace

OrderList::OrderList(QWidget* parent) : QListWidget(parent) {
    setObjectName("order");
    setItemDelegate(new OrderDelegate(this));
    setDragDropMode(QAbstractItemView::InternalMove);
    setDefaultDropAction(Qt::MoveAction);
    setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
}

void OrderList::keyPressEvent(QKeyEvent* e) {
    if (e->key() == Qt::Key_Space) toggle(currentRow());
    else QListWidget::keyPressEvent(e);
}

void OrderList::show(const QList<Entry>& entries) {
    const QString was = currentKey();
    {
        const QSignalBlocker quiet(this);
        clear();
        for (const Entry& e : entries) {
            auto* i = new QListWidgetItem(e.name, this);
            i->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsDragEnabled);
            i->setData(KeyRole, e.key);
            i->setData(NoteRole, e.note);
            i->setData(PictureRole, e.picture);
            i->setCheckState(e.on ? Qt::Checked : Qt::Unchecked);
            i->setToolTip(e.note);
        }
    }
    select(was);
    if (!currentItem()) setCurrentRow(0);
}

QStringList OrderList::ticked() const {
    QStringList all;
    for (int i = 0; i < count(); ++i)
        if (item(i)->checkState() == Qt::Checked) all.append(item(i)->data(KeyRole).toString());
    return all;
}

QString OrderList::currentKey() const { return currentItem() ? currentItem()->data(KeyRole).toString() : QString(); }

void OrderList::select(const QString& key) {
    for (int i = 0; i < count(); ++i)
        if (item(i)->data(KeyRole) == key) return setCurrentRow(i);
}

void OrderList::toggle(int row) {
    QListWidgetItem* i = item(row);
    if (!i) return;
    setCurrentRow(row);
    i->setCheckState(i->checkState() == Qt::Checked ? Qt::Unchecked : Qt::Checked);
    QMetaObject::invokeMethod(this, &OrderList::edited, Qt::QueuedConnection);
}

void OrderList::move(int by) {
    const int from = currentRow(), to = from + by;
    if (from < 0 || to < 0 || to >= count()) return;
    {
        const QSignalBlocker quiet(this);   // no other one is current in between
        insertItem(to, takeItem(from));
        setCurrentRow(to);
    }
    QMetaObject::invokeMethod(this, &OrderList::edited, Qt::QueuedConnection);
}

void OrderList::dropEvent(QDropEvent* e) {
    QListWidget::dropEvent(e);
    QMetaObject::invokeMethod(this, &OrderList::edited, Qt::QueuedConnection);
}

PlaceBox::PlaceBox(const QString& name, QWidget* parent) : QComboBox(parent) {
    setAccessibleName(name);
    setFont(theme::mono(12));
    setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
}

void PlaceBox::paintEvent(QPaintEvent*) {
    QStylePainter p(this);
    QStyleOptionComboBox o;
    initStyleOption(&o);
    p.drawComplexControl(QStyle::CC_ComboBox, o);
    const int room = style()->subControlRect(QStyle::CC_ComboBox, &o, QStyle::SC_ComboBoxEditField, this).width() - 8;
    o.currentText = fontMetrics().elidedText(o.currentText, Qt::ElideLeft, room);
    p.drawControl(QStyle::CE_ComboBoxLabel, o);
}

QString stateText(bool there, const QString& text) {
    const auto& c = theme::colours();
    return QString("<span style='color:%1'>●</span> %2").arg((there ? c.newDot : c.edge).name(), text.toHtmlEscaped());
}

QPixmap faceplate(const QString& computer) {
    // The PC-1360K has the PC-1360's.
    return QPixmap(":/faceplates/" + (computer.endsWith('k') ? computer.chopped(1) : computer) + ".jpg");
}

QPushButton* button(const QString& text, const char* look) {
    auto* b = new QPushButton(text);
    b->setProperty("look", look);
    b->setAttribute(Qt::WA_LayoutUsesWidgetRect);   // macOS: the style sheet fills all of it, not only a native button's part
    QFont f = theme::body(12, qstrcmp(look, "primary") ? QFont::DemiBold : QFont::Bold);
    f.setCapitalization(QFont::AllUppercase);
    f.setLetterSpacing(QFont::PercentageSpacing, 104);
    b->setFont(f);
    return b;
}

StepList::StepList() {
    auto* v = new QVBoxLayout(this);
    v->setContentsMargins(0, 0, 0, 0);
    v->setSpacing(8);
}

void StepList::show(const QList<Step>& steps) {
    if (steps == steps_) return;
    steps_ = steps;
    clearLayout(layout());
    int n = 0;
    for (const Step& s : steps) {
        auto* w = new QWidget;
        auto* g = new QGridLayout(w);
        g->setContentsMargins(0, 0, 0, 0);
        g->setHorizontalSpacing(8);
        g->setVerticalSpacing(4);
        g->setColumnStretch(1, 1);
        QLabel* cap = label("cap", theme::keycap(12));
        cap->setText(QString::number(++n));
        cap->setAlignment(Qt::AlignCenter);
        cap->setFixedSize(20, 20);
        g->addWidget(cap, 0, 0, Qt::AlignTop);
        QLabel* t = label("step", theme::body(12));
        t->setText(s.text);
        t->setMinimumHeight(20);
        t->setAlignment(Qt::AlignVCenter | Qt::AlignLeft);
        // One short command stands behind its step, anything longer below it.
        const bool behind = s.typed.size() == 1 && s.typed.first().size() <= 12;
        g->addWidget(t, 0, 1, 1, behind ? 1 : 2);
        if (!s.typed.isEmpty()) {
            QLabel* l = label("lcd", theme::mono(12));
            l->setText(s.typed.join('\n'));
            l->setTextInteractionFlags(Qt::TextSelectableByMouse);
            if (behind) {
                l->setProperty("inline", true);
                l->setWordWrap(false);
                g->addWidget(l, 0, 2);
            } else {
                g->addWidget(l, 1, 1, 1, 2);
            }
        }
        if (!s.more.isEmpty()) {
            QLabel* l = label("small", theme::body(12));
            l->setText(s.more);
            g->addWidget(l, 2, 1, 1, 2);
        }
        layout()->addWidget(w);
        w->show();
    }
}

void clearLayout(QLayout* layout) {
    while (QLayoutItem* i = layout->takeAt(0)) {
        if (QWidget* w = i->widget()) {
            w->hide();
            w->deleteLater();
        }
        delete i;
    }
}

QString plural(qsizetype n, const char* one, const char* many) { return QString("%1 %2").arg(n).arg(QLatin1String(n == 1 ? one : many)); }
QString number(qint64 n) { return QLocale(QLocale::English).toString(n); }
QString bytes(qint64 n) { return number(n) + (n == 1 ? " byte" : " bytes"); }

QPushButton* segment(const QString& text, qsizetype i, qsizetype n, bool source) {
    QPushButton* b = button(text, i == 0 ? "left" : i == n - 1 ? "right" : "mid");
    b->setProperty("place", true);
    if (source) b->setProperty("side", "source");
    b->setCheckable(true);
    b->setFont(theme::body(11, QFont::DemiBold));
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

void CutLabel::paintEvent(QPaintEvent*) {
    QPainter p(this);
    p.setPen(palette().color(QPalette::WindowText));
    p.drawText(contentsRect(), int(alignment()), fontMetrics().elidedText(text(), Qt::ElideRight, contentsRect().width()));
}
