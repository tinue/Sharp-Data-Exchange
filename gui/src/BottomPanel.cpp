#include "BottomPanel.hpp"

#include <QAbstractTextDocumentLayout>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QPlainTextEdit>
#include <QScrollBar>
#include <QStackedWidget>
#include <QTextBlock>
#include <QVBoxLayout>
#include <cmath>

#include "Theme.hpp"

namespace {

// Lines of one height with their characters on one baseline. Some characters, such as katakana,
// come from another font, whose lines are higher.
class PaperLayout : public QPlainTextDocumentLayout {
public:
    using QPlainTextDocumentLayout::QPlainTextDocumentLayout;
    QRectF blockBoundingRect(const QTextBlock& block) const override {
        QRectF r = QPlainTextDocumentLayout::blockBoundingRect(block);   // lays it out
        if (!block.isValid() || !block.layout()->lineCount()) return r;
        const QFontMetricsF m(document()->defaultFont());
        QTextLine line = block.layout()->lineAt(0);
        line.setPosition({line.position().x(), m.ascent() - line.ascent()});
        r.setTop(0);
        r.setHeight(std::ceil(m.height()));
        return r;
    }
};

constexpr int kLines = 5000;

}  // namespace

BottomPanel::BottomPanel(QWidget* parent) : Panel("Transfer", Panel::Plain, parent) {
    auto* h = new QHBoxLayout(this);
    h->setContentsMargins(10, 12, 10, 8);
    h->setSpacing(14);

    auto* left = new QVBoxLayout;
    left->setSpacing(6);
    auto* told = new QHBoxLayout;
    lcd_ = new QListWidget;
    lcd_->setObjectName("lcd");
    lcd_->setAccessibleName("What happens");
    lcd_->setFont(theme::mono(12));
    lcd_->setSelectionMode(QAbstractItemView::NoSelection);
    lcd_->setTextElideMode(Qt::ElideRight);
    lcd_->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    lcd_->setUniformItemSizes(true);
    lcd_->setMinimumHeight(70);
    lcd_->setMinimumWidth(100);
    told->addWidget(lcd_, 1);
    paperBox_ = new QWidget;
    auto* pv = new QVBoxLayout(paperBox_);
    pv->setContentsMargins(0, 0, 0, 0);
    pv->setSpacing(2);
    auto* ph = new QHBoxLayout;
    auto* printed = new QLabel("Printed");
    printed->setFont(theme::heading(11));
    QPushButton* clear = button("Clear");
    clear->setProperty("compact", true);
    clear->setAccessibleName("Clear the printer's paper");
    ph->addWidget(printed, 1);
    ph->addWidget(clear);
    pv->addLayout(ph);
    paper_ = new QPlainTextEdit;
    auto* text = new QTextDocument(paper_);
    text->setDocumentLayout(new PaperLayout(text));
    paper_->setDocument(text);
    paper_->setObjectName("paper");
    paper_->setAccessibleName("Printer");
    paper_->setReadOnly(true);
    paper_->setTabChangesFocus(true);
    paper_->setFont(theme::mono(12));
    paper_->setLineWrapMode(QPlainTextEdit::NoWrap);
    paper_->setMaximumBlockCount(kLines);
    paper_->setMinimumHeight(40);
    pv->addWidget(paper_, 1);
    // The CE-126P's 24 characters, the frame and a scroll bar.
    paperBox_->setFixedWidth(QFontMetrics(theme::mono(12)).horizontalAdvance(QString(24, '0')) + 44);
    connect(clear, &QPushButton::clicked, paper_, &QPlainTextEdit::clear);
    told->addWidget(paperBox_);
    paperBox_->hide();
    left->addLayout(told, 1);
    auto* same = new QHBoxLayout;
    same->addWidget(new QLabel("Same as"));
    command_ = new QLineEdit;
    command_->setAccessibleName("The same as a command of sde");
    command_->setReadOnly(true);
    command_->setFont(theme::mono(12));
    same->addWidget(command_, 1);
    copy_ = button("Copy");
    copy_->setToolTip("Copy the command");
    connect(copy_, &QPushButton::clicked, this, &BottomPanel::copy);
    same->addWidget(copy_);
    left->addLayout(same);
    h->addLayout(left, 135);

    auto* right = new QVBoxLayout;
    right->setSpacing(6);
    auto* said = new QHBoxLayout;
    what_ = new QLabel;
    what_->setFont(theme::body(12, QFont::DemiBold));
    what_->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
    count_ = label("small", theme::mono(12));
    count_->setWordWrap(false);
    said->addWidget(what_, 1);
    said->addWidget(count_);
    right->addLayout(said);
    bar_ = new Meter(12);
    bar_->setAccessibleName("Progress");
    right->addWidget(bar_);

    end_ = new QStackedWidget;
    outcome_ = new QLabel;
    outcome_->setObjectName("outcome");
    outcome_->setFont(theme::body(12));
    outcome_->setWordWrap(true);
    outcome_->setTextFormat(Qt::PlainText);
    outcome_->setTextInteractionFlags(Qt::TextSelectableByMouse);
    outcome_->setAlignment(Qt::AlignTop | Qt::AlignLeft);
    outcome_->setAccessibleName("Outcome");
    end_->addWidget(outcome_);
    auto* tape = new QWidget;
    auto* t = new QHBoxLayout(tape);
    t->setContentsMargins(0, 0, 0, 0);
    t->setSpacing(4);
    const char* names[] = {"Lead-in", "Header", "Data"};
    for (int i = 0; i < 3; ++i) {
        phases_[i] = label("phase", theme::body(11));
        phases_[i]->setWordWrap(false);
        phases_[i]->setAccessibleName(QLatin1String(names[i]));
        phases_[i]->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
        t->addWidget(phases_[i], i == 1 ? 9 : i ? 5 : 4);
    }
    auto* lv = new QVBoxLayout;
    lv->setSpacing(1);
    levelText_ = label("small", theme::body(11));
    levelText_->setWordWrap(false);
    level_ = new Meter(8);
    level_->setRange(-60, 0);
    level_->setAccessibleName("Input level");
    level_->setLook(Meter::Good);
    lv->addWidget(levelText_);
    lv->addWidget(level_);
    t->addLayout(lv, 5);
    end_->addWidget(tape);
    end_->setFixedHeight(36);   // two lines
    right->addWidget(end_);
    right->addStretch(1);

    auto* buttons = new QHBoxLayout;
    go_ = button("", "primary");
    go_->setObjectName("go");
    dry_ = button("Dry run");
    dry_->setMinimumHeight(36);
    connect(go_, &QPushButton::clicked, this, &BottomPanel::go);
    connect(dry_, &QPushButton::clicked, this, &BottomPanel::dryRun);
    buttons->addWidget(dry_);
    buttons->addWidget(go_, 1);
    buttons->setContentsMargins(0, 0, 0, 0);
    buttons_ = new QWidget;
    buttons_->setLayout(buttons);
    QSizePolicy keeps = buttons_->sizePolicy();
    keeps.setRetainSizeWhenHidden(true);
    buttons_->setSizePolicy(keeps);
    right->addWidget(buttons_);
    auto* rightBox = new QWidget;
    rightBox->setMinimumWidth(330);
    right->setContentsMargins(0, 0, 0, 0);
    rightBox->setLayout(right);
    h->addWidget(rightBox, 100);
}

static QListWidgetItem* lineOf(const QString& text) {
    auto* i = new QListWidgetItem(text);
    i->setToolTip(text.trimmed());
    return i;
}

void BottomPanel::setLines(const QStringList& lines) {
    if (lines == this->lines()) return;
    lcd_->clear();
    for (const QString& l : lines) lcd_->addItem(lineOf(l));
}

void BottomPanel::add(const QString& line) {
    // Unless something further up is being read.
    const bool atEnd = lcd_->verticalScrollBar()->value() >= lcd_->verticalScrollBar()->maximum();
    const QStringList parts = line.split('\n');
    for (const QString& l : parts) lcd_->addItem(lineOf(l));
    while (lcd_->count() > kLines) delete lcd_->takeItem(0);
    if (atEnd) lcd_->scrollToBottom();
}

QStringList BottomPanel::lines() const {
    QStringList all;
    for (int i = 0; i < lcd_->count(); ++i) all.append(lcd_->item(i)->text());
    return all;
}

void BottomPanel::showCommand(const QString& command, const QString& whyNot) {
    shown_ = command;
    command_->setText(command);
    command_->setCursorPosition(0);
    command_->setPlaceholderText(whyNot);
    command_->setToolTip(command.isEmpty() ? whyNot : command);
    copy_->setEnabled(!command.isEmpty());
}

void BottomPanel::showPaper(bool on) { paperBox_->setVisible(on); }
void BottomPanel::print(const QString& line) { paper_->appendPlainText(line); }

void BottomPanel::showProgress(const QString& what, const QString& count, int permille, Meter::Look look) {
    what_->setText(what);
    count_->setText(count);
    bar_->setLook(look);
    bar_->setValue(permille);
}

void BottomPanel::showOutcome(const QString& text, bool alarm) {
    end_->setCurrentIndex(0);
    outcome_->setText(text);
    outcome_->setToolTip(text);
    theme::set(outcome_, "alarm", alarm);
}

QString BottomPanel::outcome() const { return outcome_->text(); }

void BottomPanel::showTape(const Tape& t) {
    end_->setCurrentIndex(1);
    const auto show = [](QLabel* l, const QString& more, bool done) {
        l->setText((done ? "✓ " : "") + l->accessibleName() + (more.isEmpty() ? "" : ": " + more));
        l->setToolTip(l->text());
        theme::set(l, "done", done);
    };
    show(phases_[0], {}, t.found);
    show(phases_[1], t.header, !t.header.isEmpty());
    show(phases_[2], t.data, false);
    level_->setValue(t.level ? qBound(-60, qRound(*t.level), 0) : -60);
    levelText_->setText(t.level ? QString("Input level: %1 dBFS").arg(qRound(*t.level)) : "Input level: silence");
}

void BottomPanel::showButtons(bool on) { buttons_->setVisible(on); }

void BottomPanel::showGo(const QString& text, bool can, const QString& tip) {
    go_->setText(text);
    go_->setEnabled(can);
    go_->setToolTip(tip);
}

void BottomPanel::showDry(bool can, const QString& tip) {
    dry_->setEnabled(can);
    dry_->setToolTip(tip);
}

QList<QWidget*> BottomPanel::tabs() const { return {go_, dry_, command_, copy_, lcd_, paper_}; }
