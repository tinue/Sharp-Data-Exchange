// What holds for the selected files together: their computers, the conversions that fit all
// of them, the address fields, the requests and the command. No widgets, and no rules about
// file formats: those come with each file's examination (library.md, `sde_io_examine`).
#pragma once

#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>
#include <optional>

namespace selection {

struct Device {
    QString key;    // pc1600
    QString name;   // PC-1600
    bool operator==(const Device&) const = default;
};

// One selected file.
struct File {
    QString name;
    QString path;
    QJsonObject examined;

    QList<Device> devices() const;
    bool fixed() const { return devices().size() == 1; }
    bool isSource() const;   // an assembly source: it names its computer itself
    bool bareBytes() const { return examined["bare_bytes"].toBool(); }
    QString kind() const;    // "BASIC listing"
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
Computers computers(const QList<File>& files, const QString& chosen);

// A conversion that fits all files.
struct Offer {
    QString conversion;   // the library's name: "tokenize"
    QString title;
    QString about;
    QString result;       // ".bbas", "3 files", "same name"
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

// What the user chose.
struct Choice {
    QString conversion;
    QString load, run;   // as typed; empty: the source's
};

// The request of `sde_io_plan` for one file into `dir`.
QJsonObject request(const File& file, const QString& wanted, const Choice& choice, const Addresses& a, const QString& dir);

// The `sde convert` commands that do the same as `requests`, one per set of options; empty
// if there is none (a copy).
QString command(const QList<QJsonObject>& requests, const QString& dir);
QString shellPath(const QString& path);

}  // namespace selection
