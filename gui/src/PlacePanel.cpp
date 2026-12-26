#include "PlacePanel.hpp"

#include <QCheckBox>
#include <QDir>
#include <QFile>
#include <QFileDialog>
#include <QGridLayout>
#include <QGuiApplication>
#include <QJsonArray>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QMenu>
#include <QScrollArea>
#include <QSettings>
#include <QStackedWidget>
#include <QVBoxLayout>

#include "FileTree.hpp"
#ifdef Q_OS_MACOS
#include "FolderOrImage.hpp"
#endif
#include "Library.hpp"
#include "Theme.hpp"

static constexpr int kFilters = 5;   // kept for the menu

QString keyOf(Where w) { return QStringList{"folder", "floppy", "pocket", "emulator"}[int(w)]; }

PlacePanel::PlacePanel(Side side, QWidget* parent)
    : Panel(side == From ? "From" : "To", side == From ? Panel::Source : Panel::Target, parent), side_(side) {
    setMinimumWidth(330);
    auto* v = new QVBoxLayout(this);
    v->setContentsMargins(10, 12, 10, 8);
    v->setSpacing(8);
    auto* row = new QHBoxLayout;
    row->setSpacing(0);
    const QStringList names{"Folder", "Floppy image", "Pocket computer", "Emulator"};
    for (int i = 0; i < 4; ++i) {
        QPushButton* b = button(names[i], i == 0 ? "left" : i == 3 ? "right" : "mid");
        b->setProperty("place", true);
        if (side == From) b->setProperty("side", "source");
        b->setCheckable(true);
        b->setAutoExclusive(true);
        b->setAccessibleName(title() + ": " + names[i]);
        b->setFont(theme::body(11, QFont::DemiBold));
        connect(b, &QPushButton::clicked, this, [this, i] {
            if (Where(i) != where_) emit picked(Where(i));
            places_[int(where_)]->setChecked(true);   // unless it could be taken
        });
        row->addWidget(b, 1);
        places_.append(b);
    }
    v->addLayout(row);
    pages_ = new QStackedWidget;
    pages_->addWidget(files());
    pages_->addWidget(device());
    v->addWidget(pages_, 1);
    show(Where::Folder, {});
}

QWidget* PlacePanel::files() {
    auto* w = new QWidget;
    auto* v = new QVBoxLayout(w);
    v->setContentsMargins(0, 0, 0, 0);
    v->setSpacing(6);
    location_ = new QWidget;
    auto* h = new QHBoxLayout(location_);
    h->setContentsMargins(0, 0, 0, 0);
    h->setSpacing(6);
    box_ = new PlaceBox(title() + ": location");
    box_->setMinimumWidth(90);
    h->addWidget(box_, 1);
    browse_ = button("…");
    browse_->setAccessibleName(title() + ": choose a folder or a floppy image");
    browse_->setToolTip("Choose a folder or a floppy image");
    browse_->setFixedWidth(34);
    h->addWidget(browse_);
    v->addWidget(location_);
    filesPage_ = v;
    list_ = new QWidget;
    v->addWidget(list_, 1);
    v = new QVBoxLayout(list_);
    v->setContentsMargins(0, 0, 0, 0);
    v->setSpacing(6);
    connect(browse_, &QPushButton::clicked, this, [this] { chooseEither(places_[int(Where::Floppy)]->isEnabled() || where_ == Where::Floppy); });
    connect(box_, &QComboBox::activated, this, [this](int i) {
        const QString path = box_->itemData(i).toString();
        where_ == Where::Floppy ? setImage(path, box_->itemData(i, Qt::UserRole + 1).toInt()) : setFolder(path);
        emit placed();
    });

    // The row that is kept for the catalog's switch, "Programs | Files".
    auto* row = new QHBoxLayout;
    auto* head = new QLabel("Files");
    head->setFont(theme::heading(11));
    row->addWidget(head);
    note_ = label("small", theme::body(12));
    note_->setWordWrap(false);
    note_->setFixedHeight(22);
    note_->setAlignment(Qt::AlignRight | Qt::AlignVCenter);
    note_->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
    row->addWidget(note_, 1);
    again_ = button("Read again");
    again_->setProperty("compact", true);
    again_->setAccessibleName(title() + ": read the drives again");
    again_->setToolTip("Read the drives again, after another disk was put in");
    connect(again_, &QPushButton::clicked, this, &PlacePanel::readAgain);
    row->addWidget(again_);
    v->addLayout(row);

    tree_ = new FileTree(side_ == From ? FileTree::Source : FileTree::Target);
    v->addWidget(tree_, 1);
    if (side_ == From) {
        filterRow_ = new QWidget;
        auto* h = new QHBoxLayout(filterRow_);
        h->setContentsMargins(0, 0, 0, 0);
        h->setSpacing(6);
        auto* l = new QLabel("Sho&w");
        filter_ = new QLineEdit;
        filter_->setAccessibleName(title() + ": which files are shown");
        filter_->setFont(theme::mono(12));
        filter_->setClearButtonEnabled(true);
        filter_->setProperty("greys", true);
        l->setBuddy(filter_);
        filters_ = button("▾");
        filters_->setProperty("compact", true);
        filters_->setAccessibleName(title() + ": filters");
        filters_->setToolTip("All files, and the filters used last");
        h->addWidget(l);
        h->addWidget(filter_, 1);
        h->addWidget(filters_);
        v->addWidget(filterRow_);
        // The list follows while it is typed.
        typing_.setSingleShot(true);
        typing_.setInterval(150);
        connect(&typing_, &QTimer::timeout, this, [this] { setFilter(filter_->text(), false); });
        connect(filter_, &QLineEdit::textEdited, &typing_, qOverload<>(&QTimer::start));
        connect(filter_, &QLineEdit::editingFinished, this, [this] { setFilter(filter_->text(), true); });
        // On to the files: Select All is for them now.
        connect(filter_, &QLineEdit::returnPressed, this, [this] { tree_->setFocus(); });
        filter_->installEventFilter(this);   // Escape
        connect(filters_, &QPushButton::clicked, this, &PlacePanel::chooseFilter);
    }
    if (side_ == To) {
        hostBox_ = new QCheckBox("Host drive rules: 8.3 names, disk form");
        connect(hostBox_, &QCheckBox::clicked, this, [this](bool on) {
            host_ = on;
            showPlace();
            emit placed();
        });
        v->addWidget(hostBox_);
        named_ = new QWidget;
        auto* named = new QHBoxLayout(named_);
        named->setContentsMargins(0, 0, 0, 0);
        auto* l = new QLabel("File &name");
        name_ = new QLineEdit;
        name_->setAccessibleName("File name");
        name_->setFont(theme::mono(12));
        l->setBuddy(name_);
        named->addWidget(l);
        named->addWidget(name_, 1);
        v->addWidget(named_);
        connect(name_, &QLineEdit::textEdited, this, &PlacePanel::nameTyped);
        setNaming(false);
    }
    foot_ = label("small", theme::body(12));
    foot_->setFixedHeight(32);   // two lines, always
    foot_->setAlignment(Qt::AlignTop | Qt::AlignLeft);
    v->addWidget(foot_);
    return w;
}

QWidget* PlacePanel::device() {
    auto* w = new QWidget;
    auto* v = new QVBoxLayout(w);
    v->setContentsMargins(0, 0, 0, 0);
    v->setSpacing(6);
    auto* head = new QHBoxLayout;
    what_ = new QLabel;
    what_->setFont(theme::heading(11));
    chip_ = label("small", theme::body(12, QFont::DemiBold));
    chip_->setWordWrap(false);
    head->addWidget(what_);
    head->addStretch(1);
    head->addWidget(chip_);
    v->addLayout(head);
    plate_ = new Faceplate;
    v->addWidget(plate_);
    machine_ = new QComboBox;
    machine_->setAccessibleName(title() + ": pocket computer");
    connect(machine_, &QComboBox::activated, this, [this](int i) { emit machinePicked(machine_->itemData(i).toString()); });
    v->addWidget(machine_);
    devicePage_ = v;
    drives_ = new QWidget;
    auto* row = new QHBoxLayout(drives_);
    row->setContentsMargins(0, 0, 0, 0);
    row->setSpacing(0);
    v->addWidget(drives_);
    drives_->hide();
    state_ = new QLabel;
    state_->setFont(theme::body(12));
    state_->setTextFormat(Qt::RichText);
    state_->setFixedHeight(18);
    v->addWidget(state_);
    why_ = label("small", theme::body(12));
    why_->setFixedHeight(32);
    why_->setAlignment(Qt::AlignTop | Qt::AlignLeft);
    v->addWidget(why_);
    title_ = new QLabel;
    title_->setFont(theme::heading(11));
    v->addWidget(title_);
    auto* area = new QScrollArea;
    area->setObjectName("steps");
    area->setFrameShape(QFrame::NoFrame);
    area->setWidgetResizable(true);
    area->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    area->setFocusPolicy(Qt::NoFocus);
    auto* list = new QWidget;
    auto* lv = new QVBoxLayout(list);
    lv->setContentsMargins(0, 0, 4, 0);
    lv->addWidget(steps_ = new StepList);
    lv->addStretch(1);
    area->setWidget(list);
    area_ = area;
    v->addWidget(area, 1);
    return w;
}

void PlacePanel::resizeEvent(QResizeEvent* e) {
    sizePlate();
    Panel::resizeEvent(e);
}

// The picture goes first where the list needs the room.
void PlacePanel::sizePlate() {
    plate_->setFixedHeight(qBound(56, height() * 22 / 100, 150));
    plate_->setVisible(!isDevice(where_) || !listed() || height() >= 520);
}

void PlacePanel::show(Where w, const QJsonObject& reasons) {
    where_ = w;
    reasons_ = reasons;
    for (int i = 0; i < places_.size(); ++i) {
        const QJsonValue why = reasons[keyOf(Where(i))];
        const bool off = why.isObject() && Where(i) != w;
        places_[i]->setChecked(Where(i) == w);
        places_[i]->setEnabled(!busy_ && !off);
        places_[i]->setToolTip(busy_ ? "Not while a transfer runs" : off ? library::sentence(why) : QString());
    }
    pages_->setCurrentIndex(isDevice(w));
    const bool device = isDevice(w), drive = device && listed();
    (drive ? devicePage_ : filesPage_)->addWidget(list_, 1);   // moves it, if it is on the other
    for (QWidget* x : std::initializer_list<QWidget*>{state_, why_, title_, area_}) x->setVisible(!drive);
    for (QWidget* x : std::initializer_list<QWidget*>{hostBox_, named_})
        if (x) x->setVisible(!drive);
    again_->setVisible(drive);
    again_->setEnabled(!busy_);
    enableDrives();
    sizePlate();
    tree_->setActive(listed());
    if (listed()) showPlace();
}

void PlacePanel::setPocket(const QString& drive, const QJsonObject& listing) {
    pocket_ = drive;
    if (!drive.isEmpty()) tree_->setListing(listing);
}

void PlacePanel::setBusy(bool busy) {
    if (busy == busy_) return;
    busy_ = busy;
    show(where_, reasons_);
    location_->setEnabled(!busy);
    // Its list can still be scrolled while drive X: is served.
    machine_->setEnabled(!busy && machine_->count() > 1);
    if (hostBox_) hostBox_->setEnabled(!busy && hostCan_);
    if (name_) name_->setEnabled(!busy && naming_);
}

// ── Folder and floppy image ───────────────────────────────────────────────

static bool isHostDrive(const QString& folder) {
    const QJsonArray drives = library::drive({{"host-drives", true}}).value("host_drives").toArray();
    return std::any_of(drives.begin(), drives.end(), [&](const QJsonValue& d) { return QFileInfo(d["folder"].toString()) == QFileInfo(folder); });
}

void PlacePanel::setFolder(const QString& folder) {
    const QString path = QDir::cleanPath(folder);
    remember(folders_, path, keep_);
    // The folder the settings name as a host drive has its rules (D26).
    if (side_ == To) host_ = isHostDrive(path);
    if (where_ == Where::Folder) showPlace(true);
}

void PlacePanel::setImage(const QString& image, int disk) {
    remember(images_, QDir::cleanPath(image), keep_);
    disk_ = disk;
    if (where_ == Where::Floppy) showPlace(true);
}

Place PlacePanel::place(Where w) const {
    if (isDevice(w)) return Place{{}, {}, 0, false, pocket_};
    if (w == Where::Floppy) return hasImage() ? Place::on(images_.first(), disk_) : Place();
    // Without a disk drive for the files the rules rest; the choice stays.
    return Place::in(folders_.value(0), side_ == To ? host_ && hostCan_ && !naming_ : served_);
}

void PlacePanel::showPlace(bool again) {
    const Place p = place(where_);
    if (filter_) showFilter();
    if (isDevice(where_)) return tree_->setPlace(p);
    box_->clear();
    if (where_ == Where::Floppy) {
        for (const QString& image : std::as_const(images_))
            for (int d : {0, 1}) {
                box_->addItem(Place::on(image, d).shown(), image);
                box_->setItemData(box_->count() - 1, d, Qt::UserRole + 1);
                box_->setItemData(box_->count() - 1, image, Qt::ToolTipRole);
            }
        box_->setCurrentIndex(disk_);
    } else {
        for (const QString& f : std::as_const(folders_)) {
            box_->addItem(shownPath(f), f);
            box_->setItemData(box_->count() - 1, f, Qt::ToolTipRole);
        }
        box_->setCurrentIndex(0);
    }
    box_->setToolTip(p.floppy() ? p.image : p.folder);
    again && tree_->place() == p ? tree_->reload() : tree_->setPlace(p);
}

// ── Which files are listed ────────────────────────────────────────────────

void PlacePanel::showFilter() {
    const bool folder = where_ == Where::Folder;
    if (!typing_.isActive()) {
        const QString text = served_ ? QString() : shown_;
        if (filter_->text() != text) filter_->setText(text);
    }
    filter_->setPlaceholderText(served_ || !folder ? "All files" : "Sharp files (bas, bin, asm, …)");
    for (QWidget* w : std::initializer_list<QWidget*>{filter_, filters_}) w->setEnabled(!busy_ && !served_);
    QString tip = "For example DWX.* or *.BAS, *.BIN";
    if (served_) tip = "Drive X: has all files";
    else if (folder) tip += "\nEmpty: files that end in " + library::strings(library::trySettings({})["extensions"]).join(", ");
    filter_->setToolTip(tip);
}

bool PlacePanel::eventFilter(QObject* o, QEvent* e) {
    if (o != filter_ || e->type() != QEvent::KeyPress || static_cast<QKeyEvent*>(e)->key() != Qt::Key_Escape) return Panel::eventFilter(o, e);
    setFilter({}, true);
    return true;
}

// `done`: it isn't being typed any more.
void PlacePanel::setFilter(const QString& text, bool done) {
    if (served_) return;
    typing_.stop();
    shown_ = done ? text.trimmed() : text;
    if (filter_->text() != shown_) filter_->setText(shown_);
    if (done && !shown_.isEmpty() && shown_ != "*") {
        recentFilters_.removeAll(shown_);
        recentFilters_.prepend(shown_);
        recentFilters_ = recentFilters_.first(qMin(recentFilters_.size(), qsizetype(kFilters)));
    }
    tree_->setFilter(shown_, done);
}

void PlacePanel::chooseFilter() {
    QMenu menu(this);
    const auto add = [&](const QString& name, const QString& filter) {
        QAction* a = menu.addAction(name);
        a->setCheckable(true);
        a->setChecked(filter == shown_);
        a->setData(filter);
    };
    if (where_ == Where::Folder) add("Sharp files", {});
    add("All files", where_ == Where::Folder ? "*" : "");
    if (!recentFilters_.isEmpty()) menu.addSeparator();
    for (const QString& f : std::as_const(recentFilters_)) add(QString(f).replace('&', "&&"), f);
    if (const QAction* a = menu.exec(filters_->mapToGlobal(QPoint(0, filters_->height())))) setFilter(a->data().toString(), true);
}

bool PlacePanel::chooseFolder() {
    const QString d = QFileDialog::getExistingDirectory(this, title() + ": folder", folder());
    if (d.isEmpty()) return false;
    setFolder(d);
    return true;
}

bool PlacePanel::chooseImage() {
    const QString f = QFileDialog::getOpenFileName(this, title() + ": floppy image", hasImage() ? images_.first() : folder(),
                                                   "Floppy images (*.floppy.yaml)");
    if (f.isEmpty()) return false;
    setImage(f, 0);
    return true;
}

// A folder or a floppy image; which of them it is now doesn't matter.
void PlacePanel::chooseEither(bool images) {
    const auto done = [this](Where w) { w == where_ ? emit placed() : emit picked(w); };
    if (!images) {
        if (chooseFolder()) done(Where::Folder);
        return;
    }
#ifdef Q_OS_MACOS
    if (QGuiApplication::platformName() == "cocoa") {
        const QString chosen = chooseFolderOrImage(title() + ": choose a folder or a floppy image (.floppy.yaml)",
                                                   where_ == Where::Floppy ? QFileInfo(images_.value(0)).path() : folder());
        if (chosen.isEmpty()) return;
        const bool isFolder = QFileInfo(chosen).isDir();
        isFolder ? setFolder(chosen) : setImage(chosen, 0);
        done(isFolder ? Where::Folder : Where::Floppy);
        return;
    }
#endif
    // The dialogs of the other systems offer one or the other.
    QMenu menu(this);
    const QAction* one = menu.addAction("Folder…");
    const QAction* other = menu.addAction("Floppy image…");
    const QAction* kind = menu.exec(browse_->mapToGlobal(QPoint(0, browse_->height())));
    if (kind == one && chooseFolder()) done(Where::Folder);
    if (kind == other && chooseImage()) done(Where::Floppy);
}

void PlacePanel::setHost(bool on, bool can, const QString& why) {
    hostCan_ = can || on;
    hostBox_->setChecked(on);
    hostBox_->setEnabled(can && !busy_);
    hostBox_->setToolTip(why);
}

void PlacePanel::setServed(bool on) {
    if (on == served_) return;
    served_ = on;
    // The selection is kept and comes back in the list with the subfolders.
    if (on) tree_->setChoosing(false);
    tree_->setServed(on);
    if (!isDevice(where_)) showPlace();
    if (!on) tree_->setChoosing(true);
}

void PlacePanel::setLimits(int levels, int most) { tree_->setLimits(levels, most); }

void PlacePanel::setNote(const QString& text) {
    note_->setText(text);
    note_->setToolTip(text);
}

void PlacePanel::setFoot(const QString& text, bool alarm) {
    foot_->setText(text);
    foot_->setToolTip(text);
    theme::set(foot_, "alarm", alarm);
}

QString PlacePanel::fileName() const { return name_->text().trimmed(); }

void PlacePanel::setNaming(bool on) {
    naming_ = on;
    name_->setEnabled(on && !busy_);
    name_->setPlaceholderText(on ? "from the header, e.g. LANDER.bas" : "");
    name_->setToolTip(on ? "Empty: the name in the header" : "To change a name, click the pencil beside it in the list");
}

void PlacePanel::exchange(PlacePanel* other) {
    std::swap(folders_, other->folders_);
    std::swap(images_, other->images_);
    std::swap(disk_, other->disk_);
    for (PlacePanel* p : {this, other})
        if (p->side_ == To) p->host_ = isHostDrive(p->folder());
}

// ── Pocket computer and emulator ──────────────────────────────────────────

void PlacePanel::showDevice(const Device& d) {
    what_->setText(where_ == Where::Emulator ? "Calc-U-1600" : "Pocket computer");
    chip_->setText(d.chip);
    plate_->show(d.key, d.name);
    machine_->clear();
    for (const auto& [key, name] : d.choice) machine_->addItem(name, key);
    if (d.choice.isEmpty()) machine_->addItem(d.name.isEmpty() ? "—" : d.name, d.key);
    machine_->setCurrentIndex(qMax(0, machine_->findData(d.key)));
    machine_->setEnabled(!busy_ && d.choice.size() > 1);
    machine_->setToolTip(d.why);
    state_->setText(d.state);
    why_->setText(d.why);
    why_->setToolTip(d.why);
    title_->setText(d.title);
    steps_->show(d.steps);
    device_ = d;
    showDrives();
}

void PlacePanel::showDrives() {
    QStringList names{"Memory"}, shown;
    for (const Drive& d : std::as_const(device_.drives)) names.append(d.key);
    for (const QPushButton* b : std::as_const(driveButtons_)) shown.append(b->text());
    if (device_.drives.isEmpty()) names.clear();
    if (names != shown) {
        clearLayout(drives_->layout());
        driveButtons_.clear();
        for (const QString& name : std::as_const(names)) {
            QPushButton* b = button(name, driveButtons_.isEmpty() ? "left" : driveButtons_.size() == names.size() - 1 ? "right" : "mid");
            b->setProperty("place", true);
            if (side_ == From) b->setProperty("side", "source");
            b->setCheckable(true);
            b->setAccessibleName(title() + ": " + name);
            b->setFont(theme::body(11, QFont::DemiBold));
            const QString key = driveButtons_.isEmpty() ? QString() : name;
            connect(b, &QPushButton::clicked, this, [this, key] {
                enableDrives();   // checked is what is shown, not what was clicked
                if (!key.isEmpty() && key != device_.drive) emit drivePicked(key);
            });
            static_cast<QHBoxLayout*>(drives_->layout())->addWidget(b, 1);
            driveButtons_.append(b);
        }
    }
    drives_->setVisible(!names.isEmpty());
    enableDrives();
}

void PlacePanel::enableDrives() {
    for (qsizetype i = 0; i < driveButtons_.size(); ++i) {
        const bool memory = i == 0;
        const Drive d = memory ? Drive{{}, !device_.managed, device_.managed ? "The other channels reach the memory" : "Programs go into the memory"}
                               : device_.drives.value(i - 1);
        driveButtons_[i]->setChecked(memory ? !device_.managed : d.key == device_.drive);
        driveButtons_[i]->setEnabled(d.can && !busy_);
        driveButtons_[i]->setToolTip(busy_ ? "Not while a transfer runs" : d.tip);
    }
}

// ── What is kept ──────────────────────────────────────────────────────────

void PlacePanel::setRecent(int keep, bool forget) {
    keep_ = keep;
    // The first one is in use.
    const auto trim = [](QStringList& l, qsizetype n) { l = l.first(qMin(l.size(), n)); };
    trim(folders_, forget ? 1 : keep);
    if (forget) recentFilters_.clear();
    trim(images_, !forget ? keep : where_ == Where::Floppy ? 1 : 0);
    if (listed()) showPlace();
}

void PlacePanel::restore(QSettings& s, const QString& key) {
    folders_ = s.value(key).toStringList();
    folders_.removeIf([](const QString& d) { return !QDir(d).exists(); });
    if (folders_.isEmpty()) folders_.append(QDir::homePath());
    images_ = s.value(key + "Images").toStringList();
    images_.removeIf([](const QString& f) { return !QFile::exists(f); });
    disk_ = s.value(key + "Side", 0).toInt();
    if (side_ == To) host_ = s.value("convert/host", isHostDrive(folders_.first())).toBool();
    else recentFilters_ = s.value("convert/filters").toStringList();   // none is on at the start: files would seem to be missing
    showPlace();
}

void PlacePanel::save(QSettings& s, const QString& key) const {
    s.setValue(key, folders_);
    s.setValue(key + "Images", images_);
    s.setValue(key + "Side", disk_);
    side_ == To ? s.setValue("convert/host", host_) : s.setValue("convert/filters", recentFilters_);
}
