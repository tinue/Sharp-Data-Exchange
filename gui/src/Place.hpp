// Where files are: a folder, a folder used as a host drive, one side of a floppy image (D26), or a drive
// of a PC-1600 (D39).
#pragma once

#include <QDir>
#include <QString>
#include <QStringList>

struct Place {
    QString folder;      // of a floppy image: the folder it is in
    QString image;       // the image file; empty for a folder
    int side = 0;
    bool host = false;   // the folder has the host drive rules
    QString pocket = {}; // a drive of a PC-1600: "S2:"; it has no folder

    static Place in(const QString& folder, bool host = false) { return {folder, {}, 0, host}; }
    static Place on(const QString& image, int side);

    bool floppy() const { return !image.isEmpty(); }
    bool onPocket() const { return !pocket.isEmpty(); }
    bool disk() const { return floppy() || onPocket(); }   // not a folder of this computer
    bool drive() const { return disk() || host; }
    bool isNull() const { return folder.isEmpty() && !onPocket(); }
    QString address() const;                     // a drive as the library and sde name it: "P.floppy.yaml:0:"
    QString path(const QString& name) const;     // a file there, for the library to read
    QString shown() const;                       // "~/progs", "Progs, side 0"
    bool operator==(const Place&) const = default;
};

QString shownPath(const QString& path);          // with ~ for the home folder
// `text` without the folder or image `at` in its paths, which are written with `/` or `separator`: on
// Windows the library may use either.
QString withoutPlace(QString text, const Place& at, QChar separator = QDir::separator());
// Puts a place first in a list of recent ones, which keeps `keep`.
void remember(QStringList& recent, const QString& path, int keep);
inline constexpr char kImageSuffix[] = ".floppy.yaml";
