// The files of a folder and its subfolders, or of a floppy side: name, what each holds, size, and the computers it is for (source) or
// what will become of it (target). For a device one file is picked, else any number.
#pragma once

#include <QAbstractTableModel>
#include <QDateTime>
#include <QHash>
#include <QFileSystemWatcher>
#include <QJsonObject>
#include <QTimer>
#include <QTreeView>

#include "Jobs.hpp"
#include "Filter.hpp"
#include "Place.hpp"

struct FileRow {
    enum State { There, New, Replaces, Refused, Written, Arriving };
    QString name;        // from the folder shown: "HELLO.BAS", "games/MAZE.BAS"
    QString path;
    qint64 size = -1;
    QDateTime modified;
    QString holds;       // "BASIC listing"; empty until it was looked into
    QString holdsCode;   // "kind.listing"
    QString computers;   // "PC-1600", "any of 6"
    QStringList fits;    // their keys
    bool needsAddress = false;
    bool unreadable = false;   // on a host drive, a name the pocket computer can't see (D27)
    QString proposal;          // then: a name it could see
    State state = There;
    QString tip;
    QString input;             // the source file a planned row is made from, if its name can be chosen
    bool sameFile(const FileRow& o) const { return path == o.path && size == o.size && modified == o.modified && unreadable == o.unreadable; }
};

// A file a conversion is going to write, or has just written.
struct Result {
    QString name;
    QString holds, holdsCode;
    qint64 size = -1;
    FileRow::State state = FileRow::New;
    QString tip;
    QString input;       // as in FileRow
    bool operator==(const Result&) const = default;
};

class FileModel : public QAbstractTableModel {
    Q_OBJECT
public:
    enum Column { Mark, Name, Holds, Size, Last, Columns };
    FileModel(bool target, QObject* parent);
    int rowCount(const QModelIndex& parent = {}) const override { return parent.isValid() ? 0 : int(rows.size()); }
    int columnCount(const QModelIndex& = {}) const override { return Columns; }
    QVariant data(const QModelIndex& i, int role) const override;
    Qt::ItemFlags flags(const QModelIndex& i) const override;
    // Says what was typed; the row changes when the plan or the folder has.
    bool setData(const QModelIndex& i, const QVariant& v, int role) override;
    QVariant headerData(int section, Qt::Orientation o, int role) const override;
    void reset(QList<FileRow> r);
    void rowChanged(int row) { emit dataChanged(index(row, 0), index(row, Columns - 1)); }
    QList<FileRow> rows;
    bool choosing = true, single = false;   // as in FileTree
    bool served = false;
    QHash<QString, QDateTime> before;       // the files of a drive when it was first served

    bool saved(const FileRow& r) const { return served && !before.isEmpty() && before.value(r.name) != r.modified; }

signals:
    void nameEdited(const FileRow& row, const QString& name);

private:
    bool target_;
};

class FileTree : public QTreeView {
    Q_OBJECT
public:
    enum Role { Source, Target };
    explicit FileTree(Role role, QWidget* parent = nullptr);

    const Place& place() const { return place_; }
    void setPlace(const Place& place);    // nothing, if it is the one shown
    void reload();                        // what changed there
    // What is on a drive of a PC-1600, as the library lists it: the drive isn't asked from here.
    void setListing(const QJsonObject& listing);
    // A source folder's list: how many levels of subfolders are searched, and how many files are
    // shown, those nearest to the folder first. A folder used as a drive has all its own files.
    void setLimits(int levels, int most);
    // Which files are listed (D41). Empty: in a folder those with an ending of a pocket computer's file,
    // else all. A selected file that isn't listed any more isn't selected either; while it is being typed
    // (`done` is false) it comes back when it matches again.
    void setFilter(const QString& text, bool done);
    const QString& filter() const { return asked_; }
    // Shows this file whatever the limits and endings say, and selects it.
    void reveal(const QString& name);
    const QString& missing() const { return missing_; }   // what the list leaves out, or empty
    const QString& counted() const { return counted_; }   // "2 of 14 files", if the filter leaves some out
    // Off, on a page that isn't shown: files aren't looked into, and changes wait until it is on again.
    void setActive(bool on);
    int unreadable() const;
    qint64 freeBytes() const { return free_; }       // of a floppy side, else -1
    const QString& trouble() const { return trouble_; }   // why there is no list
    QList<FileRow> chosen() const;        // the selected files that exist
    void choose(const QStringList& names);
    // Off: the whole source is meant, not some of its files. The selection comes back with it.
    void setChoosing(bool on);
    // One file, without checkboxes: the one clicked last. The others come back with `false`.
    void setSingle(bool on);
    // As the pocket computer sees it: X:NAME, unreadable, or saved by it since `noteServed`.
    void setServed(bool on);
    void noteServed();
    QList<QStringList> chosenFits() const;   // the computers of the selected files, the one clicked last first
    void setResults(const QList<Result>& results);
    // The name of the current target row is edited in place, if it is planned.
    bool editName();
    const FileRow* current() const;       // the row clicked last, if it is a file that exists
    bool finishEditing();                 // true if a name was being edited
    static QRect pencil(const QRect& nameCell);
    const QList<FileRow>& files() const { return files_; }   // those that are there
    int fileCount() const { return int(files_.size()); }
    static QString sizeText(qint64 bytes);

signals:
    void lookedInto();       // a file's kind and computers are known now
    void chosenChanged();    // other files are selected, or a selected one has changed
    void filesChanged();
    void nameEdited(const FileRow& row, const QString& name);

protected:
    void mousePressEvent(QMouseEvent* e) override;
    void mouseReleaseEvent(QMouseEvent* e) override;
    void closeEditor(QWidget* editor, QAbstractItemDelegate::EndEditHint hint) override;
    QItemSelectionModel::SelectionFlags selectionCommand(const QModelIndex& i, const QEvent* e) const override;
    void resizeEvent(QResizeEvent* e) override;

private:
    QList<FileRow> search();
    void count(qsizetype all, qsizetype listed);
    void showRows();
    void look();
    void noteChosen();
    Role role_;
    FileModel* model_;
    Place place_;
    QJsonObject listing_;
    qint64 free_ = -1;
    QString trouble_, missing_, counted_;
    int levels_ = 5, most_ = 20;
    QString asked_;              // the filter as typed
    Filter filter_;
    QStringList before_;         // the paths of those selected before it was typed
    QString revealed_;           // its path
    QList<FileRow> files_;       // what is there
    QList<Result> results_;
    QList<FileRow> lastChosen_;
    QStringList kept_;           // selected before choosing went off
    QStringList many_;           // selected before only one could be
    bool settling_ = false;
    bool active_ = true, stale_ = false;
    bool late_ = false;          // the rows have changed while a name was edited
    QFileSystemWatcher watcher_;
    QTimer soon_;
    Jobs jobs_;
};
