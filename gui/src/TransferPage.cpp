#include "TransferPage.hpp"

#include <QApplication>
#include <QClipboard>
#include <QDir>
#include <QDragEnterEvent>
#include <QFile>
#include <QFileDialog>
#include <QFileInfo>
#include <QInputDialog>
#include <QMessageBox>
#include <QMimeData>
#include <QSplitter>
#include <QUrl>
#include <QVBoxLayout>

#include "Library.hpp"
#include "Links.hpp"
#include "Theme.hpp"

TransferPage::TransferPage(Links* links, QWidget* parent) : QWidget(parent), links_(links) {
    setObjectName("central");
    setAttribute(Qt::WA_StyledBackground);
    setAcceptDrops(true);

    from_ = new PlacePanel(PlacePanel::From);
    channel_ = new ChannelPanel;
    to_ = new PlacePanel(PlacePanel::To);
    bottom_ = new BottomPanel;
    columns_ = new QSplitter(Qt::Horizontal);
    columns_->setHandleWidth(12);
    columns_->setChildrenCollapsible(false);
    for (QWidget* w : std::initializer_list<QWidget*>{from_, channel_, to_}) columns_->addWidget(w);
    columns_->setStretchFactor(0, 10);
    columns_->setStretchFactor(1, 8);
    columns_->setStretchFactor(2, 10);
    columns_->setSizes({425, 340, 425});
    rows_ = new QSplitter(Qt::Vertical);
    rows_->setHandleWidth(10);
    rows_->setChildrenCollapsible(false);
    rows_->addWidget(columns_);
    rows_->addWidget(bottom_);
    rows_->setStretchFactor(0, 1);
    rows_->setStretchFactor(1, 0);
    rows_->setSizes({640, 150});
    auto* all = new QVBoxLayout(this);
    all->setContentsMargins(14, 10, 14, 10);
    all->addWidget(rows_);

    typing_.setSingleShot(true);
    typing_.setInterval(250);
    connect(&typing_, &QTimer::timeout, this, [this] { way_ == Convert ? planConvert() : look(); });
    tabs_.setSingleShot(true);
    tabs_.setInterval(0);
    connect(&tabs_, &QTimer::timeout, this, &TransferPage::orderTabs);
    connect(channel_, &ChannelPanel::connectClicked, this, &TransferPage::connectClicked);
    connect(channel_, &ChannelPanel::otherClicked, this, &TransferPage::readAgain);
    watch_.setInterval(200);
    connect(&watch_, &QTimer::timeout, this, &TransferPage::watch);
    watch_.start();

    for (PlacePanel* p : {from_, to_}) {
        const auto side = p == from_ ? PlacePanel::From : PlacePanel::To;
        connect(p, &PlacePanel::picked, this, [this, side](Where w) { pick(side, w); });
        connect(p, &PlacePanel::placed, this, &TransferPage::refresh);
        connect(p, &PlacePanel::machinePicked, this, [this](const QString& key) {
            if (!managed_.isEmpty() && !besideFloppy()) {
                if (key != managed_) leaveManager(key);
                return refresh();
            }
            (isDevice(from_->where()) ? receiver_ : deviceOf_[serves_ || besideFloppy() ? QString() : file_]) = key;
            resetLink();
            besideFloppy() ? refresh() : look();   // another computer may be another way
        });
        connect(p, &PlacePanel::drivePicked, this, &TransferPage::pickDrive);
        connect(p, &PlacePanel::readAgain, this, &TransferPage::readAgain);
    }
    connect(from_->tree(), &FileTree::chosenChanged, this, &TransferPage::refresh);
    // Which computers a file fits decides where it can go.
    connect(from_->tree(), &FileTree::lookedInto, this, [this] {
        const QList<QStringList> fits = from_->tree()->chosenFits();
        if (busy() || settling_ || fits == fits_) return;
        fits_ = fits;
        const QString was = problem_;
        const bool could = to_->place(Where::Folder).host;
        apply(pairs(from_->where(), to_->where()));
        if (problem_ != was || to_->place(Where::Folder).host != could) look();
    });
    connect(from_->tree(), &FileTree::filesChanged, this, [this] {
        if (settling_) return;
        showPicked();
        if (serves_) showServe();
    });
    connect(to_->tree(), &FileTree::filesChanged, this, [this] {
        if (settling_ || way_ != Convert) return;
        // A file that came or went there changes what is new; not the files just written.
        if (ready_) planConvert();
        else showConvertCounts();
    });
    connect(to_->tree(), &FileTree::nameEdited, this, &TransferPage::nameEdited);
    connect(to_, &PlacePanel::nameTyped, this, [this] {
        showArriving();
        ready_ = false;
        showButtons();
        typing_.start();
    });

    connect(channel_, &ChannelPanel::swapped, this, &TransferPage::swap);
    connect(channel_, &ChannelPanel::carrierPicked, this, &TransferPage::pickLink);
    connect(channel_, &ChannelPanel::settingPicked, this, [this](const QString& data) {
        channel_->showMade({});
        (way_ == Convert && managed_.isEmpty() ? machine_ : port_) = data;
        managed_.isEmpty() ? look() : refresh();   // another port is another connection
    });
    connect(channel_, &ChannelPanel::flowPicked, this, [this](bool on) {
        channel_->showMade({});
        flow_ = on;
        look();
    });
    connect(channel_, &ChannelPanel::wholePicked, this, &TransferPage::setWhole);
    connect(channel_, &ChannelPanel::formPicked, this, [this](const QString& key) {
        channel_->showMade({});
        if (way_ == Convert) {
            conversion_ = key;
            showConvert();
            return;
        }
        if (way_ == Receive) writeAs_ = key;
        else {
            formOf_.remove(file_);
            const QJsonArray all = plan_.value("forms").toArray();
            for (const QJsonValue& f : all)
                if (f["form"] == key && f != all.first()) formOf_[file_] = f.toObject();
        }
        look();
    });
    connect(channel_, &ChannelPanel::addressTyped, this, &TransferPage::addressTyped);
    connect(channel_, &ChannelPanel::runMoved, this, &TransferPage::moveRun);
    connect(channel_, &ChannelPanel::replacePicked, this, [this] {
        channel_->showMade({});
        if (way_ == Convert) planConvert();
    });
    connect(bottom_, &BottomPanel::go, this, &TransferPage::go);
    connect(bottom_, &BottomPanel::dryRun, this, &TransferPage::dryRun);
    connect(bottom_, &BottomPanel::copy, this, &TransferPage::copyCommand);
    connect(links_, &Links::changed, this, [this] {
        // Why the drive ended stays: it may be the interface that is gone now.
        if (!serves_ || !report_ || busy()) return refresh();
        apply(pairs(from_->where(), to_->where()));
        showServe();
    });
    resolve();
}

TransferPage::~TransferPage() {
    if (stop_) stop_->cancel();   // serving_ then waits for the open files
}

// ── The places ────────────────────────────────────────────────────────────

QJsonObject TransferPage::pairs(Where from, Where to) const {
    QJsonArray files;
    // The one clicked last is the one that goes to a device.
    if (!serves_)
        for (const QStringList& f : from_->tree()->chosenFits()) files.append(QJsonArray::fromStringList(f));
    if (isDevice(from) || !managed_.isEmpty()) files = {};   // what goes onto a drive, each file's look says
    if (isDevice(to) && files.size() > 1) files = {files.first()};
    return library::pairs({{"from", keyOf(from)}, {"to", keyOf(to)}, {"files", files}, {"emulator", links_->now()["emulator"].toObject()}});
}

void TransferPage::pick(PlacePanel::Side side, Where w) {
    if (busy()) return;
    if (w == Where::Floppy && !panel(side)->hasImage() && !panel(side)->chooseImage()) return;
    want_[side] = w;
    last_ = side;
    if (managed_.isEmpty() || panel(side) == deviceSide()) resetLink();
    else link_ = "manager", linkFor_ = managed_;   // the connection stays
    channel_->showMade({});
    resolve();
}

void TransferPage::resolve() {
    serves_ = false;
    Where at[2] = {want_[0], want_[1]};
    const auto possible = [&] { return pairs(at[0], at[1])["way"].isString(); };
    if (!possible()) {
        at[last_ == PlacePanel::From ? PlacePanel::To : PlacePanel::From] = Where::Folder;
        if (!possible()) at[last_] = Where::Folder;
    }
    settling_ = true;
    from_->show(at[0], {});
    to_->show(at[1], {});
    settling_ = false;
    apply(pairs(at[0], at[1]));
    look();
}

void TransferPage::apply(const QJsonObject& p) {
    settling_ = true;
    const Where from = from_->where(), to = to_->where();
    manage();
    way_ = !managed_.isEmpty() ? Convert : isDevice(from) ? Receive : to == Where::Pocket ? Send : to == Where::Emulator ? Load : Convert;
    problem_ = library::sentence(p["problem"]);
    // A floppy side goes to a pocket computer without drives of its own only as its drive X:.
    serves_ = way_ == Send && (from == Where::Floppy || whole_);

    if (!serves_) from_->setServed(false);
    from_->tree()->setSingle(way_ == Send || way_ == Load);
    if (serves_) from_->setServed(true);
    ChannelPanel::Parts parts;
    parts.forms = QStringList{"Convert to", "Send as", "Load as", "Write as"}[way_];
    parts.cardLines = way_ == Send || way_ == Load ? 2 : 1;
    parts.room = way_ == Convert ? 5 : way_ == Receive ? 3 : 2;   // the most the library offers
    if (!managed_.isEmpty()) {
        parts.forms = isDevice(from) ? "Write as" : "Convert to";
        parts.room = 3;
        parts.files = onDrive();   // before, the room is for what to do on the PC-1600
    }
    parts.setting = !managed_.isEmpty() ? from == Where::Emulator || to == Where::Emulator ? "" : "Port" : way_ == Convert ? "For" : way_ == Load || from == Where::Emulator ? "" : "Port";
    if (serves_) parts.files = false;   // each passes as it is stored
    // What comes from a drive keeps its own.
    parts.addresses = way_ != Receive && (managed_.isEmpty() || !isDevice(from));
    parts.replace = way_ == Convert || way_ == Receive;
    channel_->setParts(parts);

    const QJsonValue noDrive = pairs(from, Where::Floppy)["problem"];
    if (way_ != Convert || isDevice(to)) to_->setHost(false, false, "Host drive rules apply when converting");
    else if (to == Where::Floppy) to_->setHost(true, false, "A floppy image always has the rules of a disk drive");
    else if (noDrive.isObject()) to_->setHost(false, false, library::sentence(noDrive));
    else to_->setHost(to_->hostWanted(), true, "Store files as the pocket computer saves them: 8.3 names, disk form");
    to_->setNaming(way_ == Receive);
    from_->show(from, p["from"].toObject());
    to_->show(to, p["to"].toObject());
    const QJsonValue back = pairs(to, from)["problem"];
    channel_->setSwap(!busy() && !back.isObject(), back.isObject() ? library::sentence(back) : QString("Swap From and To"));
    if (way_ != Convert && way_ != Receive) to_->tree()->setResults({});
    settling_ = false;
    showPicked();
    tabs_.start();
}

void TransferPage::refresh() {
    if (settling_ || busy()) return;
    apply(pairs(from_->where(), to_->where()));
    look();
}

void TransferPage::settingsChanged() {
    from_->tree()->reload();   // the endings that are listed
    refresh();
}

void TransferPage::look() {
    if (settling_ || busy()) return;
    typing_.stop();
    looking_.cancel();
    planning_.cancel();
    ready_ = report_ = false;
    state_ = Idle;
    serves_ ? showServe() : way_ == Convert ? managed_.isEmpty() || onDrive() ? lookConvert() : lookManager() : lookTransfer();
    tabs_.start();
}

void TransferPage::resetLink() {
    link_.clear();
    port_.clear();
    flow_.reset();
    whole_ = false;
}

void TransferPage::pickLink(const QString& key) {
    if (busy() || !deviceSide()) return;
    if (!managed_.isEmpty() && key != "manager") leaveManager(managed_);
    if (key != link()) {
        port_.clear();
        flow_.reset();
    }
    link_ = shownLink_ = key;
    linkFor_ = deviceKey();
    channel_->showMade({});
    const bool whole = std::exchange(whole_, whole_ && key == "interface");
    whole != whole_ || !managed_.isEmpty() || key == "manager" ? refresh() : look();
}

void TransferPage::leaveManager(const QString& device) {
    if (deviceSide() == from_) receiver_ = device;
    else {
        deviceOf_[QString()] = device;   // before a file is picked
        for (const FileRow& f : from_->tree()->chosen()) deviceOf_[f.path] = device;
    }
    resetLink();
}

void TransferPage::setWhole(bool on) {
    if (busy() || way_ != Send) return;
    channel_->showMade({});
    if (on && !serves_) deviceOf_[QString()] = deviceKey();
    whole_ = on;
    if (on && link_ != "interface") {
        linkFor_ = deviceKey();
        link_ = "interface";
    }
    refresh();
}

void TransferPage::swap() {
    if (busy() || pairs(to_->where(), from_->where())["problem"].isObject()) return;
    const Where f = from_->where(), t = to_->where();
    settling_ = true;
    from_->exchange(to_);
    settling_ = false;
    want_[0] = t;
    want_[1] = f;
    last_ = PlacePanel::To;
    if (managed_.isEmpty()) resetLink();
    else link_ = "manager", linkFor_ = managed_;
    channel_->showMade({});
    resolve();
}

void TransferPage::setFolder(PlacePanel::Side side, const QString& folder) {
    if (busy()) return;
    panel(side)->setFolder(folder);
    panel(side)->where() == Where::Folder ? refresh() : pick(side, Where::Folder);
}

void TransferPage::setImage(PlacePanel::Side side, const QString& image, int disk) {
    if (busy()) return;
    panel(side)->setImage(image, disk);
    panel(side)->where() == Where::Floppy ? refresh() : pick(side, Where::Floppy);
}

void TransferPage::setFile(const QString& path) {
    if (busy()) return;
    const QFileInfo f(path);
    if (whole_) setWhole(false);
    setFolder(PlacePanel::From, f.absolutePath());
    from_->tree()->reveal(f.fileName());
}

void TransferPage::chooseFrom() {
    if (!busy()) from_->chooseEither(!from_->hasImage() || !pairs(Where::Floppy, to_->where())["problem"].isObject());
}

void TransferPage::chooseTo() {
    if (!busy()) to_->chooseEither(!pairs(from_->where(), Where::Floppy)["problem"].isObject());
}

void TransferPage::newImage() {
    if (busy()) return;
    const QString suffix = kImageSuffix;
    const auto side = pairs(from_->where(), Where::Floppy)["problem"].isObject() ? PlacePanel::From : PlacePanel::To;
    QString f = QFileDialog::getSaveFileName(this, "New floppy image", QDir(panel(side)->folder()).filePath("Disk" + suffix),
                                             "Floppy images (*.floppy.yaml)", nullptr, QFileDialog::DontConfirmOverwrite);
    if (f.isEmpty()) return;
    if (!f.endsWith(suffix, Qt::CaseInsensitive)) {
        if (f.endsWith(".yaml", Qt::CaseInsensitive)) f.chop(5);
        f += suffix;
    }
    const QJsonObject a = library::drive({{"create", f}});
    if (!a.value("ok").toBool()) {
        QMessageBox::warning(this, "New floppy image", library::sentence(a.value("error")) + '.');
        return;
    }
    setImage(side, f, 0);
}

// ── What is shown for all of them ─────────────────────────────────────────

QString TransferPage::brief(QString text) const {
    for (const PlacePanel* p : {from_, to_})
        if (p->listed()) text = withoutPlace(text, p->tree()->place());
    return text;
}

void TransferPage::showPicked() {
    if (!from_->listed()) return;
    const FileTree* t = from_->tree();
    const QList<FileRow> files = t->chosen();
    if (serves_) from_->setNote(serving() ? "Served as drive X: until Stop" : "All of them, as drive X:");
    else if (way_ != Convert) from_->setNote(files.isEmpty() ? "Pick one file" : "1 file: " + shownPath(files.first().name));
    else from_->setNote(QString("%1 of %2 selected").arg(files.size()).arg(t->fileCount()));
    const int bad = serves_ ? t->unreadable() : 0;
    if (!t->trouble().isEmpty()) from_->setFoot(t->trouble() + '.', true);
    else if (bad) from_->setFoot(plural(bad, "name", "names") + " unreadable: not 8.3, so not on drive X:. Rename " + (bad == 1 ? "it" : "them") + " in the File menu.", true);
    else {
        QStringList foot{t->missing().isEmpty() ? t->counted() : t->missing()};
        if (t->freeBytes() >= 0) foot.append(FileTree::sizeText(t->freeBytes()) + " free");
        foot.removeAll(QString());
        from_->setFoot(foot.join(" · "), false);
    }
}

void TransferPage::showButtons() {
    const bool busy = this->busy();
    from_->setBusy(busy);
    to_->setBusy(busy);
    channel_->setBusy(busy);
    showConnect();
    bottom_->showButtons(!serves_);
    bottom_->showGo(goText(), canGo(), canGo() ? QString() : goTip_);
    bottom_->showDry(canDry(), way_ == Convert || way_ == Receive || serves_ ? "Dry run is for sending"
                               : busy                                       ? "Not while a transfer runs"
                               : canDry()                                   ? "Do everything but send"
                                                                            : "Pick a file first");
    emit changed();
}

bool TransferPage::canDry() const { return (way_ == Send || way_ == Load) && !serves_ && !busy() && !plan_.isEmpty(); }

void TransferPage::orderTabs() {
    QList<QWidget*> order;
    for (QWidget* panel : std::initializer_list<QWidget*>{from_, to_, channel_}) {
        QList<QWidget*> in;
        for (QWidget* w : panel->findChildren<QWidget*>())
            if ((w->focusPolicy() & Qt::TabFocus) && !w->focusProxy() && w->isVisibleTo(this)) in.append(w);
        // As they are read: by rows, then from the left.
        std::stable_sort(in.begin(), in.end(), [&](const QWidget* a, const QWidget* b) {
            const QPoint p = a->mapTo(panel, a->rect().center()), q = b->mapTo(panel, b->rect().center());
            return qAbs(p.y() - q.y()) > 6 ? p.y() < q.y() : p.x() < q.x();
        });
        order += in;
    }
    order.append(bottom_->tabs());
    for (qsizetype i = 1; i < order.size(); ++i) QWidget::setTabOrder(order[i - 1], order[i]);
}

// ── Addresses ─────────────────────────────────────────────────────────────

void TransferPage::addressTyped(const QString& load, const QString& run) {
    channel_->showMade({});
    typed_[way_ == Convert ? addresses_.path : file_] = {load, run};
    ready_ = false;
    way_ == Convert ? showConvertAddresses() : showTransferAddresses();
    goTip_ = "Looking at it…";
    showButtons();
    typing_.start();   // not after each key
}

void TransferPage::moveRun() {
    Typed& t = typed_[way_ == Convert ? addresses_.path : file_];
    t.run = t.load;
    way_ == Convert ? showConvertAddresses() : showTransferAddresses();
    way_ == Convert ? planConvert() : look();
}

// ── The main button ───────────────────────────────────────────────────────

void TransferPage::go() {
    if (busy()) return connecting() ? void() : cancel();
    // A name being edited counts: the preview shows it first.
    if (way_ == Convert && to_->tree()->finishEditing()) return;
    if (!ready_) return;
    serves_ ? serve() : !managed_.isEmpty() ? goManaged() : way_ == Convert ? convert() : start();
}

void TransferPage::copyCommand() {
    if (bottom_->command().isEmpty()) return;
    QApplication::clipboard()->setText(bottom_->command());
    emit status("The command was copied");
}

// ── What is kept for the next time ────────────────────────────────────────

void TransferPage::setRecent(int keep, bool forget) {
    for (PlacePanel* p : {from_, to_}) p->setRecent(keep, forget);
}

void TransferPage::restore(QSettings& s) {
    settling_ = true;
    from_->restore(s, "convert/source");
    to_->restore(s, "convert/target");
    lastDrive_ = s.value("transfer/drive").toString();
    settling_ = false;
    columns_->restoreState(s.value("transfer/columns").toByteArray());
    rows_->restoreState(s.value("transfer/rows").toByteArray());
    refresh();
}

void TransferPage::save(QSettings& s) const {
    from_->save(s, "convert/source");
    to_->save(s, "convert/target");
    s.setValue("transfer/drive", lastDrive_);
    s.setValue("transfer/columns", columns_->saveState());
    s.setValue("transfer/rows", rows_->saveState());
}

// ── Dropping ──────────────────────────────────────────────────────────────

// One folder, image or file.
static QString dropped(const QMimeData* data) {
    const QList<QUrl> urls = data->urls();
    return urls.size() == 1 && urls.first().isLocalFile() ? urls.first().toLocalFile() : QString();
}

void TransferPage::dragEnterEvent(QDragEnterEvent* e) {
    if (!busy() && !dropped(e->mimeData()).isEmpty()) e->acceptProposedAction();
}

void TransferPage::dropEvent(QDropEvent* e) {
    const QString path = dropped(e->mimeData());
    if (path.isEmpty() || busy()) return;
    e->acceptProposedAction();
    const bool right = to_->rect().contains(to_->mapFrom(this, e->position().toPoint())) && !isDevice(to_->where());
    const auto side = right ? PlacePanel::To : PlacePanel::From;
    if (QFileInfo(path).isDir()) setFolder(side, path);
    else if (path.endsWith(kImageSuffix, Qt::CaseInsensitive)) setImage(side, path, 0);
    else setFile(path);
}

// ── Files ─────────────────────────────────────────────────────────────────

FileTree* TransferPage::active() const {
    return to_->listed() && (to_->tree()->hasFocus() || !from_->listed()) ? to_->tree() : from_->tree();
}

void TransferPage::selectAll() { if (way_ == Convert && from_->listed()) from_->tree()->selectAll(); }
void TransferPage::selectNone() { if (from_->listed()) from_->tree()->clearSelection(); }

// Info and Rename are for one file: the one clicked last, whatever else is selected.
std::optional<FileRow> TransferPage::oneFile() const {
    if (const FileRow* r = active()->current()) return *r;
    const QList<FileRow> f = active()->chosen();
    return f.size() == 1 ? std::optional(f[0]) : std::nullopt;
}

void TransferPage::info() {
    const auto f = oneFile();
    if (!f) return;
    library::Log log;
    const QJsonObject x = library::examine({{"input", f->path}, {"brief", true}}, nullptr, &log);
    const QString shown = shownPath(f->name);
    const selection::File file{f->name, f->path, x};
    QStringList t{f->path, QString(), file.kind(), FileTree::sizeText(f->size)};
    QStringList fits;
    for (const auto& d : file.devices()) fits.append(d.name);
    if (!fits.isEmpty()) t.append("Fits " + fits.join(", "));
    if (x["device_why"].isObject()) t.append("Converted for " + library::text(x["device_why"]));
    if (const QString load = selection::formatAddress(x["load"]); !load.isEmpty()) t.append("Load address &" + load);
    if (const QString run = selection::formatAddress(x["run"]); !run.isEmpty()) t.append("Run address &" + run);
    if (const QJsonValue problem = library::problem(x); problem.isObject()) t.append(library::sentence(problem));
    QMessageBox box(QMessageBox::NoIcon, shown, shown, QMessageBox::Ok, this);
    box.setInformativeText(t.join('\n').trimmed());
    if (!log.lines.isEmpty()) box.setDetailedText(log.lines.join('\n'));
    box.exec();
}

void TransferPage::rename() {
    FileTree* tree = active();
    // Both would write the image.
    if (serving() && tree->place().floppy()) return emit status("Stop serving the floppy image to rename its files");
    if (tree == to_->tree() && tree->editName()) return;
    if (!tree->place().pocket.isEmpty()) return emit status("The SDE Manager can’t rename files on " + tree->place().pocket);
    const auto f = oneFile();
    if (!f) return;
    bool ok = false;
    const QString own = f->name.section('/', -1);   // it stays in its subfolder
    const QString name = QInputDialog::getText(this, "Rename", "New name of " + shownPath(f->name), QLineEdit::Normal,
                                               f->unreadable ? f->proposal : own, &ok).trimmed();
    if (ok && !name.isEmpty() && name != own) renameFile(tree, *f, name);
}

void TransferPage::renameFile(FileTree* tree, const FileRow& file, const QString& name) {
    const Place place = tree->place();
    if (place.floppy()) {
        const QJsonObject a = library::drive({{"rename", file.path}, {"to", name}});
        if (!a.value("ok").toBool()) {
            QMessageBox::warning(this, "Rename", file.name + " was not renamed. " + library::sentence(a.value("error")) + '.');
            return;
        }
        tree->reload();
        if (!serves_) tree->choose({name.toUpper()});
        return;
    }
    const QDir dir = QFileInfo(file.path).dir();
    const QString own = file.name.section('/', -1), subfolder = file.name.chopped(own.size());
    // Another case of the same name is the same file on macOS and Windows.
    const bool sameButCase = !name.compare(own, Qt::CaseInsensitive);
    QString why;
    if (name.contains('/') || name.contains('\\')) why = "A file name has no slashes.";
    else if (dir.exists(name) && !sameButCase) why = name + " already exists.";
    else if (!QFile::rename(file.path, dir.filePath(name))) why = "The system refused the name " + name + '.';
    if (!why.isEmpty()) {
        QMessageBox::warning(this, "Rename", shownPath(file.name) + " was not renamed. " + why);
        return;
    }
    serves_ ? tree->reload() : tree->reveal(subfolder + name);
}

void TransferPage::remove() {
    FileTree* tree = active();
    if (!tree->place().pocket.isEmpty() && busy()) return;
    QStringList failed;
    const QList<FileRow> files = tree->chosen();
    if (files.isEmpty()) return;
    // A disk has no trash (D11).
    const bool pocket = !tree->place().pocket.isEmpty(), floppy = tree->place().floppy() || pocket;
    const QString count = plural(files.size(), "file", "files"), where = tree->place().shown();
    // Files stay selected until they are clicked again: not all may be in sight.
    if (floppy || files.size() > 1 || askDelete_) {
        QStringList names;
        for (const FileRow& f : files.first(qMin(files.size(), qsizetype(10)))) names.append(shownPath(f.name));
        if (files.size() > names.size()) names.append("…");
        if (floppy) names.append(pocket ? "\nThe pocket computer has no trash: this can’t be undone." : "\nA floppy image has no trash: this can’t be undone.");
        QMessageBox ask(QMessageBox::Question, "Delete",
                        floppy ? "Delete " + count + " from " + where + '?' : "Move " + count + " to the trash?", QMessageBox::Cancel, this);
        ask.setInformativeText(names.join('\n'));
        QPushButton* yes = ask.addButton(floppy ? "Delete" : "Move to Trash", QMessageBox::DestructiveRole);
        ask.setDefaultButton(QMessageBox::Cancel);
        ask.exec();
        if (ask.clickedButton() != yes) return;
    }
    if (pocket) {
        QJsonArray paths;
        for (const FileRow& f : files) paths.append(f.path);
        return ask(Ask::Delete, {{"delete", paths}});
    }
    for (const FileRow& f : files)
        if (!(floppy ? library::drive({{"delete", f.path}}).value("ok").toBool() : QFile::moveToTrash(f.path))) failed.append(shownPath(f.name));
    tree->reload();
    if (!failed.isEmpty()) QMessageBox::warning(this, "Delete", (floppy ? "Not deleted: " : "Not moved to the trash: ") + failed.join(", "));
    else emit status(count + (floppy ? " deleted from " + where : " moved to the trash"));
}
