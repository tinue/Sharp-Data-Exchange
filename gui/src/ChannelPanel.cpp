#include "ChannelPanel.hpp"

#include <QButtonGroup>
#include <QCheckBox>
#include <QGridLayout>
#include <QLabel>
#include <QLineEdit>
#include <QScrollArea>
#include <QTimer>
#include <QVBoxLayout>
#include <algorithm>

#include "Theme.hpp"

static QLabel* heading(const QString& text) {
    auto* l = new QLabel(text);
    l->setFont(theme::heading(11));
    return l;
}

// At once: the group is filled again.
static void clear(QButtonGroup* group, QLayout* layout) {
    for (QAbstractButton* b : group->buttons()) group->removeButton(b);
    clearLayout(layout);
}

// Takes the place it has even while it isn't shown.
static void keepPlace(QWidget* w) {
    QSizePolicy p = w->sizePolicy();
    p.setRetainSizeWhenHidden(true);
    w->setSizePolicy(p);
}

ChannelPanel::ChannelPanel(QWidget* parent) : Panel("Channel", Panel::Plain, parent) {
    setMinimumWidth(290);
    swap_ = button("⇄ Swap");
    swap_->setProperty("compact", true);
    swap_->setParent(this);
    swap_->setAccessibleName("Swap From and To");
    connect(swap_, &QPushButton::clicked, this, &ChannelPanel::swapped);

    auto* all = new QVBoxLayout(this);
    all->setContentsMargins(4, 14, 2, 6);
    auto* area = area_ = new QScrollArea;
    area->setObjectName("channel");
    area->setFrameShape(QFrame::NoFrame);
    area->setWidgetResizable(true);
    area->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    area->setFocusPolicy(Qt::NoFocus);
    all->addWidget(area);
    content_ = new QWidget;
    area->setWidget(content_);
    auto* v = new QVBoxLayout(content_);
    v->setContentsMargins(6, 2, 8, 2);
    v->setSpacing(6);

    auto* way = new QHBoxLayout;
    way->setSpacing(6);
    from_ = label("pill", theme::body(12, QFont::DemiBold));
    to_ = label("pill", theme::body(12, QFont::DemiBold));
    from_->setAccessibleName("What goes");
    to_->setAccessibleName("Where it goes");
    for (QLabel* l : {from_, to_}) {
        l->setAlignment(Qt::AlignCenter);
        l->setFixedHeight(42);   // always two lines: "PC-1360 machine code, CE-140F header"
        l->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
    }
    way->addWidget(from_, 1);
    way->addWidget(new QLabel("→"));
    way->addWidget(to_, 1);
    v->addLayout(way);
    made_ = label("small", theme::body(12));
    made_->setAccessibleName("Changed by itself");
    made_->setWordWrap(false);
    made_->setFixedHeight(16);
    made_->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
    theme::set(made_, "alarm", true);
    v->addWidget(made_);

    v->addWidget(heading("Carried by"));
    carrierArea_ = new QWidget;
    auto* cv = new QVBoxLayout(carrierArea_);
    cv->setContentsMargins(0, 0, 0, 0);
    cv->setSpacing(0);
    carriers_ = new QVBoxLayout;
    carriers_->setSpacing(4);
    cv->addLayout(carriers_);
    cv->addStretch(1);
    v->addWidget(carrierArea_);
    carrierGroup_ = new QButtonGroup(this);

    settingRow_ = new QWidget;
    auto* s = new QHBoxLayout(settingRow_);
    s->setContentsMargins(0, 0, 0, 0);
    settingName_ = new QLabel;
    settingName_->setMinimumWidth(48);
    setting_ = new QComboBox;
    setting_->setMinimumContentsLength(3);   // with RTS/CTS beside it, in the smallest window
    setting_->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
    s->addWidget(settingName_);
    s->addWidget(setting_, 1);
    flow_ = new QCheckBox("RTS/CTS");
    s->addWidget(flow_);
    v->addWidget(settingRow_);
    connect(setting_, &QComboBox::activated, this, [this](int i) { emit settingPicked(setting_->itemData(i).toString()); });
    connect(flow_, &QCheckBox::clicked, this, &ChannelPanel::flowPicked);

    connectArea_ = new QWidget;
    auto* cl = new QVBoxLayout(connectArea_);
    cl->setContentsMargins(0, 2, 0, 0);
    cl->setSpacing(6);
    cl->addWidget(stepsTitle_ = heading("First, on the pocket computer"));
    cl->addWidget(intro_ = label("small", theme::body(12)));
    cl->addWidget(steps_ = new StepList);
    connect_ = button("", "primary");
    connect_->setObjectName("connect");
    cl->addWidget(connect_);
    connectNote_ = label("small", theme::body(12));
    connectNote_->setObjectName("connectNote");
    connectNote_->setMinimumHeight(16);
    connectNote_->setAlignment(Qt::AlignTop | Qt::AlignLeft);
    cl->addWidget(connectNote_);
    v->addWidget(connectArea_);
    connectArea_->hide();
    connect(connect_, &QPushButton::clicked, this, &ChannelPanel::connectClicked);

    driveRow_ = new QWidget;
    auto* d = new QGridLayout(driveRow_);
    d->setContentsMargins(0, 0, 0, 0);
    d->setHorizontalSpacing(0);
    d->setVerticalSpacing(4);
    one_ = button("Transfer one file", "left");
    whole_ = button("Serve the whole folder", "right");
    int column = 0;
    for (QPushButton* b : {one_, whole_}) {
        b->setProperty("side", "source");
        b->setProperty("place", true);
        b->setCheckable(true);
        b->setAutoExclusive(true);
        b->setFont(theme::body(11, QFont::DemiBold));
        d->addWidget(b, 0, column++);
        connect(b, &QPushButton::clicked, this, [this, b] { emit wholePicked(b == whole_); });
    }
    // D30 and O19: no library support yet, and when a saved file is converted back is not decided.
    auto* onTheFly = new QCheckBox("Convert on the fly");
    onTheFly->setEnabled(false);
    onTheFly->setToolTip("Not possible yet: each file passes as it is stored");
    d->addWidget(onTheFly, 1, 0, 1, 2);
    v->addWidget(driveRow_);

    v->addWidget(formsTitle_ = heading("Send as"));
    formArea_ = new QWidget;
    auto* fv = new QVBoxLayout(formArea_);
    fv->setContentsMargins(0, 0, 0, 0);
    fv->setSpacing(4);
    forms_ = new QVBoxLayout;
    forms_->setSpacing(4);
    fv->addLayout(forms_);
    instead_ = label("small", theme::body(12));
    fv->addWidget(instead_);
    fv->addStretch(1);
    v->addWidget(formArea_);
    formGroup_ = new QButtonGroup(this);

    addressArea_ = new QWidget;
    auto* g = new QGridLayout(addressArea_);
    g->setContentsMargins(0, 0, 0, 0);
    g->setHorizontalSpacing(8);
    g->setVerticalSpacing(4);
    load_ = new QLineEdit;
    run_ = new QLineEdit;
    int c = 0;
    for (const auto& [field, name] : {std::pair{load_, "&Load address"}, std::pair{run_, "&Run address"}}) {
        auto* l = new QLabel(name);
        l->setBuddy(field);
        field->setFont(theme::mono(13));
        field->setMaxLength(10);
        field->setAccessibleName(QString(name).remove('&'));
        g->addWidget(l, 0, c);
        g->addWidget(field, 1, c++);
        connect(field, &QLineEdit::textEdited, this, [this] { emit addressTyped(load_->text(), run_->text()); });
    }
    addressNote_ = label("small", theme::body(12));
    addressNote_->setFixedHeight(32);
    addressNote_->setAlignment(Qt::AlignTop | Qt::AlignLeft);
    g->addWidget(addressNote_, 2, 0, 1, 2);
    moveRun_ = button("");
    moveRun_->setProperty("compact", true);
    moveRun_->setObjectName("moveRun");
    keepPlace(moveRun_);
    moveRun_->hide();
    g->addWidget(moveRun_, 3, 0, 1, 2, Qt::AlignLeft);
    connect(moveRun_, &QPushButton::clicked, this, &ChannelPanel::runMoved);
    v->addWidget(addressArea_);

    replace_ = new QCheckBox("Replace existing files");
    connect(replace_, &QCheckBox::toggled, this, &ChannelPanel::replacePicked);
    v->addWidget(replace_);
    v->addStretch(1);
    setParts({});
}

// Between the sides, on the frame.
void ChannelPanel::resizeEvent(QResizeEvent* e) {
    Panel::resizeEvent(e);
    const QSize s = swap_->sizeHint();
    swap_->setGeometry((width() - s.width()) / 2, 0, s.width(), s.height());
    swap_->raise();
}

void ChannelPanel::setParts(const Parts& p) {
    settingRow_->setVisible(!p.setting.isEmpty());
    driveRow_->setVisible(p.drive);
    formsTitle_->setVisible(p.files);
    formArea_->setVisible(p.files);
    addressArea_->setVisible(p.files && p.addresses);
    replace_->setVisible(p.files && p.replace);
    formsTitle_->setText(p.forms);
    cardLines_ = p.cardLines;
    // A card is 42 high, 58 with two lines of text.
    carrierArea_->setMinimumHeight(p.carriers * 36 - 4);   // of one line each
    formArea_->setMinimumHeight(p.room * (p.cardLines == 1 ? 46 : 62) - 4);
}

void ChannelPanel::showWay(const QString& from, const QString& to) {
    from_->setText(from);
    to_->setText(to);
    from_->setToolTip(from);
    to_->setToolTip(to);
}

void ChannelPanel::showCarriers(const QList<Carrier>& carriers, bool cards) {
    QStringList keys{cards ? "cards" : "links"};
    for (const Carrier& c : carriers) keys.append(c.key + (cards ? c.about : ""));
    if (keys != carrierKeys_) {
        carrierKeys_ = keys;
        clear(carrierGroup_, carriers_);
        for (const Carrier& c : carriers) {
            QRadioButton* card;
            if (cards) {
                auto* o = new OfferCard(c.title, c.about);
                o->setLines(carriers.size() > 1 ? 2 : 1);
                card = o;
            } else {
                card = new LinkCard(c.title);
            }
            card->setProperty("carrier", c.key);
            carrierGroup_->addButton(card);
            carriers_->addWidget(card);
            card->show();
            connect(card, &QAbstractButton::clicked, this, [this, key = c.key] { emit carrierPicked(key); });
        }
    }
    const QList<QAbstractButton*> buttons = carrierGroup_->buttons();
    carrierGroup_->setExclusive(false);
    for (qsizetype i = 0; i < carriers.size(); ++i) {
        const Carrier& c = carriers[i];
        QAbstractButton* b = buttons[i];
        b->setChecked(c.on);
        b->setEnabled(c.refused.isEmpty());
        if (auto* l = qobject_cast<LinkCard*>(b)) {
            l->setUsual(c.usual);
            l->show(c.refused.isEmpty() ? c.state : QString(), c.there && c.refused.isEmpty(), c.detail, c.refused);
        } else {
            static_cast<OfferCard*>(b)->setHint(c.usual && carriers.size() > 1 ? "DEFAULT" : "");
            b->setToolTip(c.refused.isEmpty() ? c.about : c.refused);
        }
    }
    carrierGroup_->setExclusive(true);
}

void ChannelPanel::showSetting(const QString& name, const QList<std::pair<QString, QString>>& entries, const QString& now, bool can, const QString& tip) {
    settingName_->setText(name);
    setting_->setAccessibleName(name);
    setting_->clear();
    for (const auto& [text, data] : entries) setting_->addItem(text, data);
    setting_->setCurrentIndex(qMax(0, setting_->findData(now)));
    setting_->setEnabled(can);
    setting_->setToolTip(tip.isEmpty() ? setting_->currentText() : tip);
}

void ChannelPanel::showFlow(bool shown, bool on, bool can, const QString& tip) {
    flow_->setVisible(shown);
    flow_->setChecked(on);
    flow_->setEnabled(can);
    flow_->setToolTip(tip);
}

void ChannelPanel::showConnect(const Connect& c) {
    connectArea_->setVisible(!c.button.isEmpty());
    connect_->setText(c.button);
    connect_->setEnabled(c.can);
    // The steps push it down, and they may come after it.
    const QString note = c.steps.isEmpty() ? QString() : c.note;
    const bool news = !note.isEmpty() && note != seen_;
    seen_ = note;
    connectNote_->setText(c.note);
    theme::set(connectNote_, "alarm", c.alarm);
    stepsTitle_->setVisible(!c.steps.isEmpty());
    intro_->setVisible(!c.steps.isEmpty());
    intro_->setText(c.intro);
    steps_->setVisible(!c.steps.isEmpty());
    steps_->show(c.steps);
    // How far it is, or why not, must be seen; once the rows have their places.
    if (news) QTimer::singleShot(0, this, [this] {
        content_->layout()->activate();
        area_->ensureWidgetVisible(connectNote_, 0, 4);
    });
}

void ChannelPanel::showDrive(bool whole, bool can, const QString& tip, const QString& oneTip) {
    (whole ? whole_ : one_)->setChecked(true);
    whole_->setEnabled(can);
    one_->setEnabled(can && oneTip.isEmpty());
    whole_->setToolTip(tip);
    one_->setToolTip(oneTip.isEmpty() ? tip : oneTip);
}

void ChannelPanel::showForms(const QList<Form>& forms, const QString& instead) {
    if (forms != shown_) {
        shown_ = forms;
        const QList<QAbstractButton*> old = formGroup_->buttons();
        const bool focused = std::any_of(old.begin(), old.end(), [](const QAbstractButton* b) { return b->hasFocus(); });
        clear(formGroup_, forms_);
        for (const Form& f : forms) {
            auto* card = new OfferCard(f.title, f.refused.isEmpty() ? f.about : f.refused);
            card->setProperty("form", f.key);
            card->setLines(cardLines_);
            card->setHint(f.hint);
            card->setEnabled(f.refused.isEmpty());
            card->setChecked(f.on);
            formGroup_->addButton(card);
            forms_->addWidget(card);
            card->show();   // not only with the next event
            if (focused && f.on) card->setFocus();
            connect(card, &QAbstractButton::clicked, this, [this, key = f.key] { emit formPicked(key); });
        }
    }
    instead_->setText(instead);
    instead_->setVisible(!instead.isEmpty());
}

void ChannelPanel::showAddresses(const Field& load, const Field& run, const QString& note, bool alarm) {
    const auto show = [](QLineEdit* f, const Field& to) {
        if (f->text() != to.text) f->setText(to.text);
        f->setPlaceholderText(to.placeholder);
        f->setEnabled(to.can);
        f->setToolTip(to.tip);
    };
    show(load_, load);
    show(run_, run);
    addressNote_->setText(note);
    addressNote_->setToolTip(note);
    theme::set(addressNote_, "alarm", alarm);
}

void ChannelPanel::offerRun(const QString& address) {
    moveRun_->setText("Move the run address too: &&" + address);
    moveRun_->setVisible(!address.isEmpty());
}

void ChannelPanel::showMade(const QString& text) {
    made_->setText(text);
    made_->setToolTip(text);
}

void ChannelPanel::setBusy(bool busy) {
    // All but the button that connects: it cancels that, too.
    for (QWidget* w : content_->findChildren<QWidget*>(Qt::FindDirectChildrenOnly))
        if (w != connectArea_) w->setEnabled(!busy);
    if (busy) setSwap(false, "Not while a transfer runs");
}

void ChannelPanel::setSwap(bool can, const QString& tip) {
    swap_->setEnabled(can);
    swap_->setToolTip(tip);
}

bool ChannelPanel::replacing() const { return replace_->isChecked(); }
QString ChannelPanel::made() const { return made_->text(); }
