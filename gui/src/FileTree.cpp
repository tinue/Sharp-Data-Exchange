#include "FileTree.hpp"

#include <QApplication>
#include <QCollator>
#include <QDir>
#include <QHeaderView>
#include <QJsonArray>
#include <QKeyEvent>
#include <QLineEdit>
#include <QLocale>
#include <QPainter>
#include <QHash>
#include <QStyledItemDelegate>
#include <algorithm>

#include "Library.hpp"
#include "Theme.hpp"

namespace {

constexpr int kRow = 26;
constexpr int kMostFolders = 1000;   // searched for one list: it is read again whenever the window is activated
constexpr int kMostWatched = 100;    // the others are read again then, too

// The home folder is where the application starts, and those above it hold it: searching them
// takes long, and macOS asks for each private folder in it.
bool holdsHome(const QString& folder) {
    return (QDir::homePath() + '/').startsWith(folder.endsWith('/') ? folder : folder + '/');
}

QCollator nameOrder() {
    // Without a locale (C) Qt compares character by character: 1360 would come before 2.
    const QLocale locale;
    QCollator order(locale.language() == QLocale::C ? QLocale(QLocale::English) : locale.collation());
    order.setNumericMode(true);
    order.setCaseSensitivity(Qt::CaseInsensitive);
    return order;
}

FileRow rowOf(const QFileInfo& f, const QString& name) {
    FileRow r;
    r.name = name;
    r.path = f.absoluteFilePath();
    r.size = f.size();
    r.modified = f.lastModified();
    return r;
}

// Paints the whole row: the design's colours are the same on every platform.
// Only a name that Convert is going to use is changed in the list.
bool hasPencil(const FileRow& r) { return !r.input.isEmpty(); }

class RowDelegate : public QStyledItemDelegate {
public:
    RowDelegate(const FileModel* m, bool target, QAbstractItemView* view)
        : QStyledItemDelegate(view), model_(m), view_(view), target_(target) {}

    QSize sizeHint(const QStyleOptionViewItem&, const QModelIndex&) const override { return {40, kRow}; }

    void paint(QPainter* p, const QStyleOptionViewItem& o, const QModelIndex& i) const override {
        const auto& c = theme::colours();
        const FileRow& r = model_->rows[i.row()];
        const bool sel = o.state & QStyle::State_Selected;
        QColor bg = i.row() % 2 ? c.altRow : c.field, ink = c.fg;
        switch (r.state) {
            case FileRow::New:
            case FileRow::Written: bg = c.newBg; break;
            case FileRow::Arriving:
            case FileRow::Replaces: bg = c.replBg; break;
            case FileRow::Refused: bg = c.errBg; break;
            case FileRow::There:
                if (r.unreadable) bg = c.errBg;
                break;
        }
        if (sel) {
            bg = c.band2;
            ink = c.bandInk;
        }
        p->save();
        p->setRenderHint(QPainter::Antialiasing);
        p->fillRect(o.rect, bg);
        const bool current = view_->hasFocus() && view_->currentIndex().row() == i.row();
        QRect in = o.rect.adjusted(4, 0, -6, 0);
        const bool strong = sel || r.state != FileRow::There;
        switch (i.column()) {
            case FileModel::Mark: {
                if (current) p->fillRect(QRect(o.rect.left(), o.rect.top(), 3, o.rect.height()), c.accent);
                const QPointF m(o.rect.left() + 16, o.rect.center().y() + 0.5);
                if (target_ || !model_->choosing) {
                    const QColor dot = r.state == FileRow::There      ? (r.unreadable ? c.errDot : c.hair)
                                     : r.state == FileRow::Replaces   ? c.replDot
                                     : r.state == FileRow::Arriving   ? c.accent
                                     : r.state == FileRow::Refused    ? c.errDot
                                                                      : c.newDot;
                    p->setPen(Qt::NoPen);
                    p->setBrush(dot);
                    p->drawEllipse(m, 4, 4);
                } else if (!model_->single) {
                    p->setPen(sel ? c.accent : c.edge);
                    p->setBrush(sel ? QBrush(c.accent) : Qt::NoBrush);
                    p->drawRoundedRect(QRectF(m.x() - 7, m.y() - 7, 14, 14), 3, 3);
                    if (sel) {
                        p->setPen(QPen(c.onAccent, 1.8));
                        p->drawPolyline(QPolygonF({m + QPointF(-3.5, 0), m + QPointF(-1, 2.5), m + QPointF(3.5, -3)}));
                    }
                }
                break;
            }
            case FileModel::Name:
                if (hasPencil(r)) {
                    drawPencil(p, FileTree::pencil(o.rect), sel ? c.bandInk : c.fg2);
                    in.setRight(FileTree::pencil(o.rect).left() - 1);
                }
                text(p, in, shownPath(r.name), theme::mono(13, strong ? QFont::DemiBold : QFont::Normal), ink,
                     r.name.contains('/') ? Qt::ElideLeft : Qt::ElideMiddle);   // of a path the end counts
                break;
            case FileModel::Holds: {
                if (r.holds.isEmpty()) break;
                const theme::Marker m = theme::marker(r.holdsCode);
                p->setPen(m.ink);
                p->setBrush(m.fill);
                p->drawRoundedRect(QRectF(in.left() + 0.5, in.center().y() - 4.5, 10, 10), 2, 2);
                text(p, in.adjusted(17, 0, 0, 0), r.holds, theme::body(12), ink);
                break;
            }
            case FileModel::Size:
                text(p, in, FileTree::sizeText(r.size), theme::mono(12), sel ? c.bandInk2 : c.fg2, Qt::ElideRight, Qt::AlignRight);
                break;
            case FileModel::Last: {
                const QString s = i.data(Qt::DisplayRole).toString();
                QColor col = sel ? c.bandInk : c.fg2;
                if (!sel && target_)
                    col = r.state == FileRow::Refused || (r.state == FileRow::There && r.unreadable) ? c.errInk : r.state == FileRow::Replaces || r.state == FileRow::Arriving ? c.replInk : c.okInk;
                else if (!sel && r.unreadable) col = c.errInk;
                else if (!sel && model_->saved(r)) col = c.okInk;
                else if (!sel && r.needsAddress && model_->choosing) col = c.legend;
                text(p, in, s, theme::body(12, target_ || r.unreadable || (r.needsAddress && model_->choosing) ? QFont::DemiBold : QFont::Normal), col);
                break;
            }
            default: break;
        }
        p->restore();
    }

    QWidget* createEditor(QWidget* parent, const QStyleOptionViewItem&, const QModelIndex&) const override {
        const auto& c = theme::colours();
        auto* e = new QLineEdit(parent);
        e->setAccessibleName("Name in the target");
        e->setFont(theme::mono(13));
        e->setStyleSheet(QString("QLineEdit { background: %1; color: %2; border: 2px solid %3; padding: 0; }")
                             .arg(c.field.name(), c.fg.name(), c.accent.name()));
        return e;
    }

    void updateEditorGeometry(QWidget* e, const QStyleOptionViewItem& o, const QModelIndex&) const override { e->setGeometry(o.rect); }

private:
    static void drawPencil(QPainter* p, const QRect& r, const QColor& c) {
        p->save();
        p->translate(QRectF(r).center());
        p->rotate(45);
        p->setPen(QPen(c, 1.2, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
        p->setBrush(Qt::NoBrush);
        p->drawPolygon(QPolygonF({{-1.8, -6}, {1.8, -6}, {1.8, 3}, {0, 6.5}, {-1.8, 3}}));
        p->drawLine(QPointF(-1.8, -3.5), QPointF(1.8, -3.5));
        p->restore();
    }
    static void text(QPainter* p, const QRect& r, const QString& s, const QFont& f, const QColor& c,
                     Qt::TextElideMode elide = Qt::ElideRight, Qt::Alignment a = Qt::AlignLeft) {
        p->setFont(f);
        p->setPen(c);
        p->drawText(r, int(a | Qt::AlignVCenter), QFontMetrics(f).elidedText(s, elide, r.width()));
    }
    const FileModel* model_;
    QAbstractItemView* view_;
    bool target_;
};

}  // namespace

// ── The model ─────────────────────────────────────────────────────────────

FileModel::FileModel(bool target, QObject* parent) : QAbstractTableModel(parent), target_(target) {}

void FileModel::reset(QList<FileRow> r) {
    beginResetModel();
    rows = std::move(r);
    endResetModel();
}

QVariant FileModel::data(const QModelIndex& i, int role) const {
    if (!i.isValid() || i.row() >= rows.size()) return {};
    const FileRow& r = rows[i.row()];
    if (role == Qt::ToolTipRole) {
        if (r.unreadable && r.state == FileRow::There)
            return "The pocket computer can’t see this file: its name is not 8.3 (NAME.EXT). Rename it to use it there.";
        if (!r.input.isEmpty()) return QString(r.tip + " Double-click the name to change it.").trimmed();
        if (!r.tip.isEmpty()) return r.tip;
        return i.column() == Name ? shownPath(r.name) : i.column() == Holds ? r.holds : QString();
    }
    if (role == Qt::EditRole && i.column() == Name) return r.name;
    if (role != Qt::DisplayRole && role != Qt::AccessibleTextRole) return {};
    switch (i.column()) {
        case Name: return shownPath(r.name);
        case Holds: return r.holds;
        case Size: return FileTree::sizeText(r.size);
        case Last:
            if (!target_ && r.unreadable) return "unreadable";
            if (served) return saved(r) ? "saved" : "X:" + r.name.toUpper();
            if (!target_) return r.needsAddress && choosing ? QString("needs address") : r.computers;
            switch (r.state) {
                case FileRow::New: return "new";
                case FileRow::Replaces: return "replaces";
                case FileRow::Refused: return "refused";
                case FileRow::Written: return "written";
                case FileRow::Arriving: return "arrives here";
                case FileRow::There: return r.unreadable ? QVariant("unreadable") : QVariant();
            }
            return {};
        default: return {};
    }
}

Qt::ItemFlags FileModel::flags(const QModelIndex& i) const {
    Qt::ItemFlags f = QAbstractTableModel::flags(i);
    if (target_ && i.isValid() && i.column() == Name && hasPencil(rows[i.row()])) f |= Qt::ItemIsEditable;
    return f;
}

bool FileModel::setData(const QModelIndex& i, const QVariant& v, int role) {
    if (role == Qt::EditRole && i.isValid()) emit nameEdited(rows[i.row()], v.toString().trimmed());
    return false;
}

QVariant FileModel::headerData(int section, Qt::Orientation o, int role) const {
    if (o != Qt::Horizontal) return {};
    if (role == Qt::TextAlignmentRole) return int(section == Size ? Qt::AlignRight | Qt::AlignVCenter : Qt::AlignLeft | Qt::AlignVCenter);
    if (role != Qt::DisplayRole) return {};
    switch (section) {
        case Name: return "Name";
        case Holds: return "Holds";
        case Size: return "Size";
        case Last: return target_ ? "State" : served ? "Drive X:" : "For";
        default: return {};
    }
}

// ── The view ──────────────────────────────────────────────────────────────

FileTree::FileTree(Role role, QWidget* parent) : QTreeView(parent), role_(role), model_(new FileModel(role == Target, this)) {
    setObjectName("files");
    setAccessibleName(role == Source ? "Files on the left" : "Files on the right");
    setModel(model_);
    setItemDelegate(new RowDelegate(model_, role == Target, this));
    setRootIsDecorated(false);
    setUniformRowHeights(true);
    setAllColumnsShowFocus(true);
    setSelectionBehavior(SelectRows);
    setSelectionMode(role == Source ? ExtendedSelection : SingleSelection);
    setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    setContextMenuPolicy(Qt::ActionsContextMenu);
    setEditTriggers(DoubleClicked | EditKeyPressed);
    // Later: the rows can't change under the open editor.
    connect(model_, &FileModel::nameEdited, this, &FileTree::nameEdited, Qt::QueuedConnection);
    setMinimumHeight(140);
    QHeaderView* h = header();
    h->setFont(theme::heading(11));
    h->setSectionsMovable(false);
    h->setStretchLastSection(false);
    h->setMinimumSectionSize(28);
    h->setSectionResizeMode(FileModel::Name, QHeaderView::Stretch);
    h->setSectionsClickable(false);
    setColumnWidth(FileModel::Mark, 30);
    setColumnWidth(FileModel::Size, role == Source ? 62 : 72);
    setColumnWidth(FileModel::Last, role == Target ? 76 : 96);

    soon_.setSingleShot(true);
    soon_.setInterval(300);
    connect(&watcher_, &QFileSystemWatcher::directoryChanged, &soon_, qOverload<>(&QTimer::start));
    const auto changed = [this] { active_ ? reload() : void(stale_ = true); };
    connect(&soon_, &QTimer::timeout, this, changed);
    // Editing a file in place doesn't change its folder.
    connect(qApp, &QGuiApplication::applicationStateChanged, this,
            [changed](Qt::ApplicationState s) { if (s == Qt::ApplicationActive) changed(); });
    connect(selectionModel(), &QItemSelectionModel::selectionChanged, this, [this] {
        if (settling_) return;
        before_.clear();   // now something else is selected
        noteChosen();
    });
}

QString FileTree::sizeText(qint64 bytes) {
    if (bytes < 0) return "—";
    if (bytes < 1024) return QString("%1 B").arg(bytes);
    const bool mb = bytes >= 1024 * 1024;
    return QLocale().toString(double(bytes) / (mb ? 1024 * 1024 : 1024), 'f', 1) + (mb ? " MB" : " KB");
}

QRect FileTree::pencil(const QRect& cell) { return QRect(cell.right() - 16, cell.top(), 14, cell.height()); }

void FileTree::mousePressEvent(QMouseEvent* e) {
    const QModelIndex from = currentIndex(), to = indexAt(e->position().toPoint());
    if (role_ == Source && model_->choosing && !model_->single && e->button() == Qt::LeftButton && (e->modifiers() & Qt::ShiftModifier) && from.isValid() && to.isValid()) {
        // From the file clicked last to this one, added to what is selected.
        const int a = std::min(from.row(), to.row()), b = std::max(from.row(), to.row());
        selectionModel()->select({model_->index(a, 0), model_->index(b, FileModel::Columns - 1)}, QItemSelectionModel::Select);
        selectionModel()->setCurrentIndex(to, QItemSelectionModel::NoUpdate);
        e->accept();
        return;
    }
    QTreeView::mousePressEvent(e);
}

void FileTree::mouseReleaseEvent(QMouseEvent* e) {
    QTreeView::mouseReleaseEvent(e);
    const QModelIndex i = indexAt(e->position().toPoint());
    if (e->button() == Qt::LeftButton && i.column() == FileModel::Name && hasPencil(model_->rows[i.row()])
        && state() != EditingState && pencil(visualRect(i)).contains(e->position().toPoint()))
        edit(i);
}

const FileRow* FileTree::current() const {
    const int i = currentIndex().row();
    return i >= 0 && i < model_->rows.size() && !model_->rows[i].path.isEmpty() ? &model_->rows[i] : nullptr;
}

bool FileTree::editName() {
    const QModelIndex i = model_->index(currentIndex().row(), FileModel::Name);
    if (!(model_->flags(i) & Qt::ItemIsEditable)) return false;
    edit(i);
    return true;
}

bool FileTree::finishEditing() {
    if (state() != EditingState) return false;
    // The editor's own focus-out does the rest.
    if (auto* e = viewport()->findChild<QLineEdit*>()) {
        commitData(e);
        closeEditor(e, QAbstractItemDelegate::NoHint);
    }
    return true;
}

void FileTree::closeEditor(QWidget* editor, QAbstractItemDelegate::EndEditHint) {
    // Not on to the next row's name, as Tab would.
    QTreeView::closeEditor(editor, QAbstractItemDelegate::NoHint);
    if (late_) showRows();
}

void FileTree::resizeEvent(QResizeEvent* e) {
    // The name goes first: what is in the file is cut before it is (the tooltip has it all).
    const int room = viewport()->width() - columnWidth(FileModel::Mark) - columnWidth(FileModel::Size) - columnWidth(FileModel::Last);
    setColumnWidth(FileModel::Holds, qBound(44, room - qMax(role_ == Target ? 116 : 104, room * 52 / 100), 250));
    QTreeView::resizeEvent(e);
}

// A click, and Space, toggles one file and leaves the others selected (D9); Shift selects a
// range. Nothing else changes the selection.
QItemSelectionModel::SelectionFlags FileTree::selectionCommand(const QModelIndex& i, const QEvent* e) const {
    if (role_ != Source) return QTreeView::selectionCommand(i, e);
    const QItemSelectionModel::SelectionFlags none = QItemSelectionModel::NoUpdate;
    if (!e || !i.isValid()) return none;
    if (!model_->choosing) return QItemSelectionModel::Rows;
    const bool key = e->type() == QEvent::KeyPress;
    if (!key && e->type() != QEvent::MouseButtonPress) return none;
    if (model_->single) {
        // Again on the same one, with Space or Ctrl: none.
        const bool again = key ? static_cast<const QKeyEvent*>(e)->key() == Qt::Key_Space
                               : bool(static_cast<const QMouseEvent*>(e)->modifiers() & Qt::ControlModifier);
        if (again && selectionModel()->isRowSelected(i.row())) return QItemSelectionModel::Clear;
        return QItemSelectionModel::ClearAndSelect | QItemSelectionModel::Rows;
    }
    if (key && static_cast<const QKeyEvent*>(e)->key() == Qt::Key_Space)
        return QItemSelectionModel::Toggle | QItemSelectionModel::Rows;
    // With Shift the files passed are added. Else only the cursor moves; with NoUpdate it
    // would stay on macOS.
    if (key && (static_cast<const QInputEvent*>(e)->modifiers() & Qt::ShiftModifier))
        return QItemSelectionModel::Select | QItemSelectionModel::Rows;
    if (key) return QItemSelectionModel::Rows;
    // The context menu is for the file clicked, too.
    const bool left = static_cast<const QMouseEvent*>(e)->button() == Qt::LeftButton;
    return (left ? QItemSelectionModel::Toggle : QItemSelectionModel::Select) | QItemSelectionModel::Rows;
}

void FileTree::setChoosing(bool on) {
    if (on == model_->choosing) return;
    if (!on) {
        kept_.clear();
        for (const FileRow& r : chosen()) kept_.append(r.name);
        clearSelection();
    }
    model_->choosing = on;
    setSelectionMode(on ? ExtendedSelection : NoSelection);
    if (on) choose(kept_);
    viewport()->update();
}

void FileTree::setSingle(bool on) {
    if (on == model_->single) return;
    if (on) {
        many_.clear();
        for (const FileRow& r : chosen()) many_.append(r.name);
    }
    const FileRow* last = current();
    const QString one = last && many_.contains(last->name) ? last->name : many_.value(0);
    model_->single = on;
    choose(on ? one.isEmpty() ? QStringList() : QStringList{one} : many_);
    viewport()->update();
}

void FileTree::setServed(bool on) {
    if (on == model_->served) return;
    model_->served = on;
    model_->before.clear();
    emit model_->headerDataChanged(Qt::Horizontal, FileModel::Last, FileModel::Last);
    header()->viewport()->update();
    viewport()->update();
    if (!filter_.isEmpty()) reload();   // served is everything
}

void FileTree::noteServed() {
    model_->before = {{QString(), QDateTime()}};   // not empty: an empty folder is served, too
    for (const FileRow& r : std::as_const(files_)) model_->before.insert(r.name, r.modified);
}

QList<QStringList> FileTree::chosenFits() const {
    QList<QStringList> all;
    const FileRow* last = current();
    for (const FileRow& r : chosen()) {
        if (last && last->name == r.name) all.prepend(r.fits);
        else all.append(r.fits);
    }
    return all;
}

void FileTree::setPlace(const Place& place) {
    if (place == place_) return;
    const bool elsewhere = place.path({}) != place_.path({});
    if (const QStringList w = watcher_.directories() + watcher_.files(); !w.isEmpty()) watcher_.removePaths(w);
    place_ = place;
    if (!place.folder.isEmpty() && QDir(place.folder).exists()) watcher_.addPath(place.folder);
    results_.clear();
    if (elsewhere) {
        clearSelection();
        many_.clear();
        kept_.clear();
        before_.clear();
        revealed_.clear();
    }
    reload();
}

void FileTree::setListing(const QJsonObject& listing) {
    if (listing == listing_) return;
    listing_ = listing;
    if (!place_.pocket.isEmpty()) reload();
}

void FileTree::setActive(bool on) {
    active_ = on;
    if (!on || !stale_) return;
    stale_ = false;
    reload();
    look();
}

int FileTree::unreadable() const {
    return int(std::count_if(files_.begin(), files_.end(), [](const FileRow& r) { return r.unreadable; }));
}

void FileTree::setLimits(int levels, int most) {
    if (levels == levels_ && most == most_) return;
    levels_ = levels;
    most_ = most;
    reload();
}

void FileTree::setFilter(const QString& text, bool done) {
    if (text != asked_) {
        if (before_.isEmpty())
            for (const FileRow& r : chosen()) before_.append(r.path);
        asked_ = text;
        filter_ = Filter(text);
        revealed_.clear();
        reload();
    }
    if (done) before_.clear();
}

void FileTree::count(qsizetype all, qsizetype listed) {
    if (listed < all) counted_ = QString("%1 of %2 files").arg(listed).arg(all);
    if (!listed && all && !filter_.isEmpty()) missing_ = "No file matches " + asked_.trimmed();
}

void FileTree::reveal(const QString& name) {
    revealed_ = place_.path(name);
    reload();
    choose({name});
}

// The files of the folder and its subfolders, level by level. A file that is selected stays in the
// list: one that comes in before it must not push it out.
QList<FileRow> FileTree::search() {
    QSet<QString> kept;
    if (!revealed_.isEmpty()) kept.insert(revealed_);
    const QStringList endings = filter_.isEmpty() ? library::strings(library::trySettings({})["extensions"]) : QStringList();
    const auto wanted = [&](const QFileInfo& f) { return filter_.isEmpty() ? endings.contains(f.suffix().toLower()) : filter_.matches(f.fileName()); };
    QStringList selected = before_;
    for (const FileRow& r : chosen()) selected.append(r.path);
    for (const QString& path : std::as_const(selected))
        if (wanted(QFileInfo(path))) kept.insert(path);
    const QCollator order = nameOrder();
    const auto sort = [&](QFileInfoList& l) {
        std::stable_sort(l.begin(), l.end(), [&](const QFileInfo& a, const QFileInfo& b) { return order.compare(a.fileName(), b.fileName()) < 0; });
    };
    struct Folder {
        QString path, name;   // name: from the folder shown, with a slash at the end
        int level;
    };
    const bool home = holdsHome(place_.folder);
    const int levels = home ? 0 : levels_;
    QList<Folder> folders{{place_.folder, {}, 0}};
    QList<FileRow> found;
    bool more = false, unsearched = false;
    qsizetype all = 0;
    qsizetype at = 0;
    for (; at < folders.size() && !more; ++at) {
        const Folder in = folders[at];
        // Sorted are only those that are listed: a folder can hold thousands of others.
        QFileInfoList files = QDir(in.path).entryInfoList(QDir::Files);
        files.removeIf([&](const QFileInfo& f) {
            // Not a device or a pipe, like an emulator's serial port: looking into it takes bytes from it.
            if (!f.isFile()) return true;
            ++all;
            return !wanted(f) && !kept.contains(f.absoluteFilePath());
        });
        sort(files);
        for (const QFileInfo& f : std::as_const(files)) {
            if (found.size() >= most_ && !kept.contains(f.absoluteFilePath())) {
                more = true;
                continue;
            }
            found.append(rowOf(f, in.name + f.fileName()));
            kept.remove(f.absoluteFilePath());
        }
        if (in.level >= levels || more) continue;
        QFileInfoList subfolders = QDir(in.path).entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot | QDir::NoSymLinks);
        sort(subfolders);
        for (const QFileInfo& d : std::as_const(subfolders)) {
            if (d.isBundle()) continue;   // macOS shows it as one file
            if (folders.size() >= kMostFolders) {
                unsearched = true;
                break;
            }
            folders.append({d.absoluteFilePath(), in.name + d.fileName() + '/', in.level + 1});
        }
    }
    // Those kept that lie behind the last folder searched.
    const QString top = place_.path({});
    const QString base = top.endsWith('/') ? top : top + '/';
    QStringList rest(kept.begin(), kept.end());
    rest.sort();
    for (const QString& path : std::as_const(rest))
        if (const QFileInfo f(path); path.startsWith(base) && f.isFile()) found.append(rowOf(f, path.mid(base.size())));

    if (more || unsearched) all = found.size();   // not known
    count(all, found.size());
    if (more) missing_ = QString("Only the first %1 files are shown. Choose a subfolder, or show more: Settings, Folders.").arg(most_);
    else if (unsearched) missing_ = "Too many subfolders: not all were searched. Choose one of them.";
    else if (home && levels_ > 0) missing_ = "Subfolders are not searched from here. Choose one of them.";
    else if (found.isEmpty() && all && filter_.isEmpty()) missing_ = "No files for a pocket computer here. “*” under Show lists the others.";

    QStringList watch;
    for (qsizetype i = 0; i < qMin(at, qsizetype(kMostWatched)); ++i) watch.append(folders[i].path);
    const QStringList watched = watcher_.directories();
    const auto without = [](QStringList l, const QStringList& other) {
        l.removeIf([&](const QString& p) { return other.contains(p) || !QFileInfo::exists(p); });
        return l;
    };
    if (const QStringList gone = without(watched, watch); !gone.isEmpty()) watcher_.removePaths(gone);
    if (const QStringList fresh = without(watch, watched); !fresh.isEmpty()) watcher_.addPaths(fresh);
    return found;
}

void FileTree::reload() {
    QList<FileRow> found;
    const qint64 wasFree = free_;
    const QString hadTrouble = trouble_, wasMissing = missing_, wasCounted = counted_;
    free_ = -1;
    trouble_.clear();
    missing_.clear();
    counted_.clear();
    QJsonObject drive;
    const bool pocket = !place_.pocket.isEmpty();
    if (pocket) {
        drive = listing_;
    } else if (place_.drive()) {
        drive = library::drive({{"list", place_.address()}});
        if (!drive.value("ok").toBool()) trouble_ = library::sentence(drive.value("error"));
    }
    if (place_.floppy() || pocket) {
        // An emulator or sde replaces the file: watch the new one.
        if (!pocket && !watcher_.files().contains(place_.image)) watcher_.addPath(place_.image);
        if (drive.value("free").isDouble()) free_ = qint64(drive.value("free").toDouble());
        if (!pocket && trouble_.isEmpty() && !drive.value("formatted").toBool())
            trouble_ = QString("Side %1 is not formatted. Format it on the pocket computer first").arg(place_.side);
        const QJsonArray files = drive.value("files").toArray();
        const bool some = role_ == Source && !model_->served && !filter_.isEmpty();
        for (const QJsonValue& f : files) {
            if (some && !filter_.matches(f["name"].toString())) continue;
            FileRow r;
            r.name = f["name"].toString();
            r.path = place_.path(r.name);
            r.size = qint64(f["size"].toDouble());
            if (!pocket) r.modified = QFileInfo(place_.image).lastModified();
            found.append(r);
        }
        if (some) count(files.size(), found.size());
    } else if (role_ == Source && !place_.isNull() && !place_.drive()) {
        found = search();
    } else if (!place_.isNull()) {
        // macOS spells an umlaut in two ways.
        const auto plain = [](const QString& n) { return n.normalized(QString::NormalizationForm_C); };
        QHash<QString, QString> hidden;   // and a name each could have
        for (const QJsonValue& n : drive.value("unreadable").toArray()) hidden.insert(plain(n["name"].toString()), n["to"].toString());
        for (const QFileInfo& f : QDir(place_.folder).entryInfoList(QDir::Files)) {
            // Not a device or a pipe, like an emulator's serial port: looking into it takes bytes from it.
            if (!f.isFile()) continue;
            FileRow r = rowOf(f, f.fileName());
            r.proposal = hidden.value(plain(r.name));
            r.unreadable = !r.proposal.isEmpty();
            found.append(r);
        }
    }
    if (role_ == Target || place_.drive()) {
        const QCollator order = nameOrder();
        std::stable_sort(found.begin(), found.end(), [&](const FileRow& a, const FileRow& b) { return order.compare(a.name, b.name) < 0; });
    }
    const bool same = found.size() == files_.size()
        && std::equal(found.begin(), found.end(), files_.begin(), [](const FileRow& a, const FileRow& b) { return a.sameFile(b); });
    if (same) {
        if (free_ != wasFree || trouble_ != hadTrouble || missing_ != wasMissing || counted_ != wasCounted) emit filesChanged();
        return;
    }
    // What was found out about an unchanged file stays.
    QHash<QString, const FileRow*> before;
    for (const FileRow& old : std::as_const(files_)) before.insert(old.path, &old);
    for (FileRow& r : found) {
        const FileRow* old = before.value(r.path);
        if (!old || r.size != old->size || r.modified != old->modified) continue;
        const FileRow now = r;
        r = *old;
        r.unreadable = now.unreadable;
        r.proposal = now.proposal;
    }
    files_ = found;
    showRows();
    if (!before_.isEmpty()) {
        QStringList names;
        for (const FileRow& r : std::as_const(files_))
            if (before_.contains(r.path)) names.append(r.name);
        settling_ = true;
        choose(names);
        settling_ = false;
    }
    look();
    noteChosen();
    emit filesChanged();
}

// Looks into the files that are new, one after the other.
void FileTree::look() {
    if (!active_) {
        stale_ = true;
        return;
    }
    // What is in a file on the PC-1600 shows once it has been fetched.
    if (!place_.pocket.isEmpty()) return;
    QStringList paths;
    for (const FileRow& r : std::as_const(files_))
        if (r.holds.isEmpty()) paths.append(r.path);
    if (paths.isEmpty()) return;
    jobs_.start([this, paths](const Jobs::Task& task) {
        for (const QString& path : paths) {
            if (task.cancelled()) return;
            const QJsonObject x = library::examine({{"input", path}, {"brief", true}}, task.canceller());
            FileRow r;
            r.holds = library::sentence(x["kind"]);
            r.holdsCode = x["kind"]["code"].toString();
            if (r.holds.isEmpty()) r.holds = x["ok"].toBool() ? "Other file" : "—";
            const QJsonArray d = x["devices"].toArray();
            if (d.size() == 1) r.computers = d[0]["name"].toString();
            else if (d.size() > 1) r.computers = QString("any of %1").arg(d.size());
            for (const QJsonValue& c : d) r.fits.append(c["key"].toString());
            r.needsAddress = x["bare_bytes"].toBool();
            r.tip = library::sentence(library::problem(x));
            task.post([this, path, r] {
                const auto fill = [&](FileRow& to) {
                    to.holds = r.holds;
                    to.holdsCode = r.holdsCode;
                    to.computers = r.computers;
                    to.fits = r.fits;
                    to.needsAddress = r.needsAddress;
                    to.tip = r.tip;
                };
                for (FileRow& f : files_)
                    if (f.path == path) fill(f);
                for (int i = 0; i < model_->rows.size(); ++i)
                    if (model_->rows[i].path == path && (model_->rows[i].state == FileRow::There || model_->rows[i].holds.isEmpty())) {
                        fill(model_->rows[i]);
                        model_->rowChanged(i);
                    }
                emit lookedInto();
            });
        }
    });
}

void FileTree::setResults(const QList<Result>& results) {
    if (results == results_) return;
    results_ = results;
    showRows();
}

// The folder's files with the results: a replaced file in its place, new ones at the end.
void FileTree::showRows() {
    late_ = state() == EditingState;
    if (late_) return;
    QStringList names;
    for (const FileRow& r : chosen()) names.append(r.name);
    const QString current = currentIndex().isValid() ? model_->rows.value(currentIndex().row()).name : QString();
    QList<FileRow> rows = files_;
    int firstResult = -1;
    for (const Result& x : std::as_const(results_)) {
        const auto there = std::find_if(rows.begin(), rows.end(), [&](const FileRow& r) { return r.name == x.name && r.state == FileRow::There; });
        if (x.state == FileRow::Arriving) {   // above the others; the name may be taken
            FileRow r;
            r.name = x.name;
            r.state = x.state;
            r.tip = x.tip;
            rows.prepend(r);
            firstResult = 0;
            continue;
        }
        // Written, and since renamed or deleted.
        if (there == rows.end() && x.state == FileRow::Written) continue;
        FileRow r;
        if (there != rows.end()) r = *there;
        r.name = x.name;
        r.state = x.state;
        if (!x.holds.isEmpty()) {
            r.holds = x.holds;
            r.holdsCode = x.holdsCode;
        }
        r.size = x.size;
        r.tip = x.tip;
        r.input = x.input;
        const int at = int(there - rows.begin());
        if (there != rows.end()) *there = r;
        else rows.append(r);
        if (firstResult < 0) firstResult = at;
    }
    const int scroll = model_->rows.isEmpty() ? 0 : indexAt(QPoint(1, 1)).row();
    settling_ = true;
    model_->reset(rows);
    choose(names);
    for (int i = 0; i < rows.size(); ++i)
        if (rows[i].name == current) selectionModel()->setCurrentIndex(model_->index(i, 0), QItemSelectionModel::NoUpdate);
    if (firstResult >= 0) scrollTo(model_->index(firstResult, 0));
    else if (scroll > 0) scrollTo(model_->index(qMin(scroll, int(rows.size()) - 1), 0), PositionAtTop);
    settling_ = false;
}

void FileTree::choose(const QStringList& names) {
    QItemSelection s;
    const QSet<QString> wanted(names.begin(), names.end());
    for (int i = 0; i < model_->rows.size(); ++i)
        if (wanted.contains(model_->rows[i].name)) s.select(model_->index(i, 0), model_->index(i, FileModel::Columns - 1));
    selectionModel()->select(s, QItemSelectionModel::ClearAndSelect);
}

QList<FileRow> FileTree::chosen() const {
    QList<int> at;
    for (const QModelIndex& i : selectionModel()->selectedRows()) at.append(i.row());
    std::sort(at.begin(), at.end());
    QList<FileRow> r;
    for (int i : at)
        if (i < model_->rows.size() && !model_->rows[i].path.isEmpty()) r.append(model_->rows[i]);
    return r;
}

void FileTree::noteChosen() {
    const QList<FileRow> now = chosen();
    const bool same = now.size() == lastChosen_.size()
        && std::equal(now.begin(), now.end(), lastChosen_.begin(), [](const FileRow& a, const FileRow& b) { return a.sameFile(b); });
    if (same) return;
    lastChosen_ = now;
    emit chosenChanged();
}
