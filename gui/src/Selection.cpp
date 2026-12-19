#include "Selection.hpp"

#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QRegularExpression>
#include <QSet>
#include <algorithm>

#include "Library.hpp"

namespace selection {

namespace {

QJsonObject offerOf(const File& f, const QString& conversion) {
    for (const QJsonValue& o : f.examined["offers"].toArray())
        if (o["conversion"].toString() == conversion) return o.toObject();
    return {};
}

// What a conversion's file is called, without the part it shares with the input.
QString resultOf(const File& f, const QJsonObject& offer) {
    const QJsonArray w = offer["writes"].toArray();
    if (w.isEmpty()) return "same name";   // a copy
    if (w.size() != 1) return QString("%1 files").arg(w.size());
    const QString name = w[0]["name"].toString();
    const QString stem = QFileInfo(f.name).completeBaseName();
    if (name == f.name) return "same name";
    if (name.startsWith(stem) && name.size() > stem.size()) return name.mid(stem.size());
    return name;
}

}  // namespace

QList<Device> File::devices() const {
    QList<Device> d;
    for (const QJsonValue& v : examined["devices"].toArray()) d.append({v["key"].toString(), v["name"].toString(), v["drive"].toBool()});
    return d;
}

bool File::isSource() const { return examined["kind"]["code"].toString() == "kind.assembly"; }

QString File::kind() const {
    const QString k = library::sentence(examined["kind"]);
    return k.isEmpty() ? QString("Other file") : k;
}

QString File::driveless() const {
    const QList<Device> d = devices();
    const bool none = !d.isEmpty() && std::none_of(d.begin(), d.end(), [](const Device& x) { return x.drive; });
    return none ? d.first().name : QString();
}

Computers computers(const QList<File>& files, const QString& chosen, bool onDrive) {
    Computers c;
    const File* fixed = nullptr;
    QList<Device> common;
    bool first = true;
    for (const File& f : files) {
        const QList<Device> d = f.devices();
        if (d.size() == 1 && !fixed) fixed = &f;
        if (d.size() < 2) continue;
        if (first) common = d;
        else common.removeIf([&](const Device& x) { return !d.contains(x); });
        first = false;
    }
    if (onDrive) common.removeIf([](const Device& d) { return !d.drive; });
    if (!fixed) c.choice = common;
    const bool valid = std::any_of(common.begin(), common.end(), [&](const Device& d) { return d.key == chosen; });
    for (const File& f : files) {
        const QList<Device> d = f.devices();
        QString want;
        if (d.size() > 1) {
            if (fixed && d.contains(fixed->devices().first())) {
                want = fixed->devices().first().key;
                c.followed = fixed->name;
            } else if (!fixed && valid) {
                want = chosen;
            }
        }
        c.wanted.append(want);
    }
    return c;
}

QList<Offer> offers(const QList<File>& files) {
    QList<Offer> result;
    if (files.isEmpty()) return result;
    for (const QJsonValue& v : files.first().examined["offers"].toArray()) {
        const QString conversion = v["conversion"].toString();
        Offer o{conversion, library::text(v["title"]), library::text(v["about"]), {}, {}};
        bool all = true;
        for (const File& f : files) {
            const QJsonObject offer = offerOf(f, conversion);
            if (offer.isEmpty()) {
                all = false;
                break;
            }
            const QString r = resultOf(f, offer);
            const QJsonArray w = offer["writes"].toArray();
            const QString what = conversion == "copy" ? f.kind()
                               : w.size() == 1        ? library::sentence(w[0]["what"])
                                                      : QString("Files from the tape");
            if (&f == &files.first()) {
                o.result = r;
                o.what = what;
            } else {
                if (o.result != r) o.result = "per file";
                if (o.what != what) o.what = QString("%1 files").arg(files.size());
            }
        }
        if (all) result.append(o);
    }
    return result;
}

// What becomes of the addresses in the files' own headers.
static QString fate(const QList<const File*>& files, const QString& conversion) {
    bool load = true, run = true, hasRun = false;
    for (const File* f : files) {
        const QString keeps = offerOf(*f, conversion)["keeps"].toString();
        load = load && keeps != "none";
        if (f->examined["run"].isDouble()) {
            hasRun = true;
            run = run && keeps == "load-run";
        }
    }
    const bool one = files.size() == 1;
    if (load && hasRun && !run)
        return one ? "The load address will be copied, the run address will be stripped"
                   : "The load addresses will be copied, the run addresses will be stripped";
    return QString(one && !hasRun ? "The load address will be %1" : "The addresses will be %1").arg(load ? "copied" : "stripped");
}

Addresses addresses(const QList<File>& files, const QString& conversion) {
    Addresses a;
    QList<const File*> open, own;   // addresses can be given; a header has them
    for (const File& f : files) {
        if (f.isSource() || f.bareBytes()) open.append(&f);
        else if (f.examined["load"].isDouble()) own.append(&f);
    }
    const auto hex = [](const File* f, const char* key) {
        const QJsonValue v = f->examined[QLatin1String(key)];
        return v.isDouble() ? formatAddress(quint32(v.toDouble())) : QString();
    };
    if (open.isEmpty() && own.isEmpty()) {
        if (files.size() > 1) a.why = "These files have no addresses";
        else if (files.size() == 1) {
            const File& f = files[0];
            if (offerOf(f, "decode")["writes"].toArray().size() > 1) a.why = "Several files on the tape: each keeps its own addresses";
            else a.why = f.examined["problem"].isObject() ? "No addresses found" : "This file has no addresses";
        }
        return a;
    }
    if (open.isEmpty()) {
        a.why = fate(own, conversion);
        if (own.size() == 1) {
            a.name = own[0]->name;
            a.ownLoad = hex(own[0], "load");
            a.ownRun = hex(own[0], "run");
            if (files.size() > 1) a.why = a.name + ": " + a.why;
        }
        return a;
    }
    if (open.size() > 1) {
        a.why = "Several files: each keeps its own addresses";
        return a;
    }
    const File* code = open[0];
    const QString held = offerOf(*code, conversion)["addresses"].toString();
    a.name = code->name;
    a.load = held == "load" || held == "load-run";
    a.run = held == "load-run";
    a.required = a.load && code->bareBytes();
    a.fromSource = a.load && code->isSource();
    if (code->isSource()) {
        a.ownLoad = hex(code, "load");
        a.ownRun = hex(code, "run");
    }
    if (a.fromSource) {
        a.loadDefault = a.ownLoad;
        a.runDefault = a.ownRun;
    }
    if (a.load) {
        if (!a.run) a.why = "This target holds no run address";
    } else if (code->bareBytes()) {
        a.why = "Bytes without a header: no addresses are added";
    } else if (!a.ownLoad.isEmpty()) {
        a.why = "The addresses stay in the source";
    } else {
        a.why = code->examined["problem"].isObject() ? "The source does not assemble" : "Each output of the source has its own addresses";
    }
    return a;
}

std::optional<quint32> parseAddress(const QString& text) {
    static const QRegularExpression form("^(?:&|\\$|0[xX])?([0-9A-Fa-f]{1,6})$");
    const auto m = form.match(text.trimmed());
    if (!m.hasMatch()) return {};
    return m.captured(1).toUInt(nullptr, 16);
}

QString formatAddress(quint32 address) { return QString("%1").arg(address, 4, 16, QChar('0')).toUpper(); }

QStringList names(const QList<File>& files, const QString& conversion, const QStringList& typed, const Place& target) {
    QStringList result = typed;
    QSet<QString> used;
    const auto usual = [&](const File& f) { return offerOf(f, conversion)["writes"][0]["name"].toString(); };
    const auto proposed = [&](const File& f) { return target.drive() && offerOf(f, conversion)["proposed"].toBool(); };
    for (qsizetype i = 0; i < files.size(); ++i)
        if (!typed[i].isEmpty() || !proposed(files[i])) used.insert((typed[i].isEmpty() ? usual(files[i]) : typed[i]).toUpper());
    for (qsizetype i = 0; i < files.size(); ++i) {
        if (!typed[i].isEmpty() || !proposed(files[i])) continue;
        const QString name = usual(files[i]);
        const qsizetype dot = name.lastIndexOf('.');
        const QString stem = dot < 0 ? name : name.left(dot), ext = dot < 0 ? QString() : name.mid(dot);
        // CHANGER1.BIN, CHANGER2.BIN, …
        result[i] = name;
        for (int n = 2; used.contains(result[i].toUpper()); ++n) result[i] = stem.left(8 - QString::number(n).size()) + QString::number(n) + ext;
        used.insert(result[i].toUpper());
    }
    return result;
}

QJsonObject request(const File& file, const QString& wanted, const Choice& choice, const Addresses& a, const Place& target, const QString& name) {
    QJsonObject r{{"input", file.path}};
    if (target.drive()) r["drive"] = target.address() + name;
    else if (!name.isEmpty()) r["file"] = target.path(name);
    else r["dir"] = target.folder;
    if (choice.conversion == "copy") {
        r["copy"] = true;
        return r;
    }
    const QJsonObject offer = offerOf(file, choice.conversion);
    if (offer["format"].isString()) r["format"] = offer["format"];
    if (offer["device"].isString()) r["device"] = offer["device"];
    if (!wanted.isEmpty() && !file.isSource()) r["device"] = wanted;
    if (file.name == a.name) {
        const auto given = [](const QString& typed, const QString& own) {
            const auto v = parseAddress(typed);
            return v && v != parseAddress(own) ? v : std::nullopt;
        };
        if (a.load)
            if (const auto v = given(choice.load, a.loadDefault)) r["start_address"] = qint64(*v);
        if (a.run)
            if (const auto v = given(choice.run, a.runDefault)) r["run_address"] = qint64(*v);
    }
    return r;
}

QString shellPath(const QString& path) {
    QString p = path;
#ifdef Q_OS_WIN
    p = QDir::toNativeSeparators(p);
    static const QRegularExpression plain("^[\\w\\-.,:\\\\/~+@]+$", QRegularExpression::UseUnicodePropertiesOption);
    return plain.match(p).hasMatch() ? p : '"' + p + '"';
#else
    // The shell expands `~` only outside quotes.
    QString home;
    if (p.startsWith(QDir::homePath() + '/')) {
        home = "~/";
        p = p.mid(QDir::homePath().size() + 1);
    }
    static const QRegularExpression plain("^[\\w\\-.,:/+@]*$", QRegularExpression::UseUnicodePropertiesOption);
    if (!plain.match(p).hasMatch()) p = '\'' + p.replace('\'', "'\\''") + '\'';
    return home + p;
#endif
}

// The target as an argument of sde, with the file's name if it isn't the usual one.
static QString destination(const Place& target, const QString& name) {
    if (target.floppy()) return shellPath(target.address() + name);
    if (!target.host) return shellPath((target.folder.endsWith('/') ? target.folder : target.folder + '/') + name);
    // sde reads the ~ itself: the shell doesn't, after `host:`.
    QString to = "host:" + shownPath(target.folder) + ':' + name;
    static const QRegularExpression plain("^[\\w\\-.,:/\\\\+@~]*$", QRegularExpression::UseUnicodePropertiesOption);
    if (plain.match(to).hasMatch()) return to;
#ifdef Q_OS_WIN
    return '"' + to + '"';
#else
    return '\'' + to.replace('\'', "'\\''") + '\'';
#endif
}

QString command(const QList<QJsonObject>& requests, const Place& target, const QList<bool>& force) {
    QStringList options, inputs;   // in step
    for (qsizetype i = 0; i < requests.size(); ++i) {
        const QJsonObject& r = requests[i];
        const bool fromFloppy = r["input"].toString().contains(".floppy.yaml:", Qt::CaseInsensitive);
        const bool copy = r["copy"].toBool();
        if (copy && !target.drive() && !fromFloppy) continue;   // no sde needed
        QString o;
        // From drive to drive a file is copied anyway.
        if (copy && !(target.drive() && fromFloppy)) o += " --raw";
        if (r.contains("format")) o += " -f " + r["format"].toString();
        if (r.contains("device")) o += " -d " + r["device"].toString();
        if (r.contains("start_address")) o += " --start-address " + formatAddress(quint32(r["start_address"].toDouble()));
        if (r.contains("run_address")) o += " --run-address " + formatAddress(quint32(r["run_address"].toDouble()));
        if (force.value(i) && target.drive()) o += " --force";
        const QString name = target.drive() ? r["drive"].toString().mid(target.address().size()) : QFileInfo(r["file"].toString()).fileName();
        o += ' ' + destination(target, name);
        const QString in = ' ' + shellPath(r["input"].toString());
        const qsizetype at = options.indexOf(o);
        if (at < 0) {
            options.append(o);
            inputs.append(in);
        } else {
            inputs[at] += in;
        }
    }
    QStringList commands;
    for (qsizetype i = 0; i < options.size(); ++i) commands.append("sde convert" + inputs[i] + options[i]);
    return commands.join(" && ");
}

}  // namespace selection
