// The files of a folder, as the source and the target list them: name, what each holds, size,
// and the computers it is for (source) or what will become of it (target).
#pragma once

#include <QAbstractTableModel>
#include <QDateTime>
#include <QFileSystemWatcher>
#include <QTimer>
#include <QTreeView>

#include "Jobs.hpp"

struct FileRow {
    enum State { There, New, Replaces, Refused, Written };
    QString name;
    QString path;
    qint64 size = -1;
    QDateTime modified;
    QString holds;       // "BASIC listing"; empty until it was looked into
    QString holdsCode;   // "kind.listing"
    QString computers;   // "PC-1600", "any of 6"
    bool needsAddress = false;
    State state = There;
    QString tip;
    bool sameFile(const FileRow& o) const { return path == o.path && size == o.size && modified == o.modified; }
};

// A file a conversion is going to write, or has just written.
struct Result {
    QString name;
    QString holds, holdsCode;
    qint64 size = -1;
    FileRow::State state = FileRow::New;
    QString tip;
};

class FileModel : public QAbstractTableModel {
    Q_OBJECT
public:
    enum Column { Mark, Name, Holds, Size, Last, Columns };
    FileModel(bool target, QObject* parent);
    int rowCount(const QModelIndex& parent = {}) const override { return parent.isValid() ? 0 : int(rows.size()); }
    int columnCount(const QModelIndex& = {}) const override { return Columns; }
    QVariant data(const QModelIndex& i, int role) const override;
    QVariant headerData(int section, Qt::Orientation o, int role) const override;
    void reset(QList<FileRow> r);
    void rowChanged(int row) { emit dataChanged(index(row, 0), index(row, Columns - 1)); }
    QList<FileRow> rows;

private:
    bool target_;
};

class FileTree : public QTreeView {
    Q_OBJECT
public:
    enum Role { Source, Target };
    explicit FileTree(Role role, QWidget* parent = nullptr);

    QString folder() const { return folder_; }
    void setFolder(const QString& path);
    void reload();                        // what changed in the folder
    QList<FileRow> chosen() const;        // the selected files that exist
    void choose(const QStringList& names);
    void setResults(const QList<Result>& results);
    int fileCount() const { return int(files_.size()); }
    static QString sizeText(qint64 bytes);

signals:
    void chosenChanged();    // other files are selected, or a selected one has changed
    void filesChanged();

protected:
    QItemSelectionModel::SelectionFlags selectionCommand(const QModelIndex& i, const QEvent* e) const override;
    void resizeEvent(QResizeEvent* e) override;

private:
    void showRows();
    void look();
    void noteChosen();
    Role role_;
    FileModel* model_;
    QString folder_;
    QList<FileRow> files_;       // what is in the folder
    QList<Result> results_;
    QList<FileRow> lastChosen_;
    bool settling_ = false;
    QFileSystemWatcher watcher_;
    QTimer soon_;
    Jobs jobs_;
};
