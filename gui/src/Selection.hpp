// What holds for the selected files together: their computers, the conversions that fit all
// of them, the address fields, the requests and the command. No widgets, and no rules about
// file formats: those come with each file's examination (library.md, `sde_io_examine`).
#pragma once

#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>
#include <optional>

#include "Place.hpp"

namespace selection {

struct Device {
    QString key;    // pc1600
    QString name;   // PC-1600
    bool drive = false;   // it has a disk drive
    bool operator==(const Device&) const = default;
};

// One selected file.
struct File {
    QString name;
    QString path;
    QJsonObject examined;

    QList<Device> devices() const;
    bool isSource() const;   // an assembly source: it names its computer itself
    bool bareBytes() const { return examined["bare_bytes"].toBool(); }
    QString kind() const;    // "BASIC listing"
    // The computer without a disk drive that the file is for; empty if it can go onto a drive.
    QString driveless() const;
};

// Which computer the files are for.
struct Computers {
    // The files fit several, and the user may pick one of these.
    QList<Device> choice;
    bool canChoose() const { return choice.size() > 1; }
    // Per file, the key to ask the library for; empty: the library decides.
    QStringList wanted;
    // The file whose computer the others follow; empty if none does.
    QString followed;
};
// With `onDrive`, only computers that have one are a choice.
Computers computers(const QList<File>& files, const QString& chosen, bool onDrive = false);

// A conversion that fits all files.
struct Offer {
    QString conversion;   // the library's name: "tokenize"
    QString title;
    QString about;
    QString what;         // what comes out: "tokenized BASIC"
};
QList<Offer> offers(const QList<File>& files);

// The address fields. An unused one is off, with the reason.
struct Addresses {
    bool load = false;
    bool run = false;
    bool required = false;      // the load address
    bool fromSource = false;    // the defaults are those of an assembly source
    QString loadDefault, runDefault;
    QString ownLoad, ownRun;    // to show, not to change: what the file holds
    QString why;                // why a field is off, or what becomes of the file's addresses
    QString name;               // the file they belong to
};
Addresses addresses(const QList<File>& files, const QString& conversion);

// An address as typed: hex, with or without `&`, `0x` or `$`.
std::optional<quint32> parseAddress(const QString& text);
QString formatAddress(quint32 address);
// What is wrong with addresses as typed; empty ones are none.
QString addressError(const QString& load, const QString& run);

// What the user chose.
struct Choice {
    QString conversion;
    QString load, run;   // as typed; empty: the source's
};

// The names the files get in the target where they aren't the usual ones, else empty: those
// `typed`, and on a drive those proposed for names that aren't 8.3, each another.
QStringList names(const QList<File>& files, const QString& conversion, const QStringList& typed, const Place& target);

// The request of `sde_io_plan` for one file to `target`, under its usual name or `name`.
QJsonObject request(const File& file, const QString& wanted, const Choice& choice, const Addresses& a, const Place& target,
                    const QString& name = {});

// The `sde convert` commands that do the same as `requests`, one per set of options and name; empty
// if there is none (a copy between folders). `force`: the requests that replace a file on a
// drive, which sde does only when told.
QString command(const QList<QJsonObject>& requests, const Place& target, const QList<bool>& force = {});
QString driveArgument(const Place& drive);   // a floppy side or a host drive, as sde takes it
QString shellPath(const QString& path);      // a path, also with a side and a name after it

}  // namespace selection
