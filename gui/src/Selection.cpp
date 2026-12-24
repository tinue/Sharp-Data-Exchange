#include "Selection.hpp"

#include <QJsonArray>
#include <QRegularExpression>
#include <QSet>
#include <algorithm>

#include "Library.hpp"

namespace selection {

namespace {

QJsonObject offerOf(const File& f, const QString& conversion) {
    return library::entry(f.examined["offers"], "conversion", conversion).toObject();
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
            if (fixed && d.contains(fixed->devices().first())) want = fixed->devices().first().key;
            else if (!fixed && valid) want = chosen;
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
        Offer o{conversion, library::text(v["title"]), library::text(v["about"]), {}};
        bool all = true;
        for (const File& f : files) {
            const QJsonObject offer = offerOf(f, conversion);
            if (offer.isEmpty()) {
                all = false;
                break;
            }
            const QJsonArray w = offer["writes"].toArray();
            const QString what = conversion == "copy" ? f.kind()
                               : w.size() == 1        ? library::sentence(w[0]["what"])
                                                      : QString("Files from the tape");
            if (&f == &files.first()) {
                o.what = what;
            } else {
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
    const auto hex = [](const File* f, const char* key) { return formatAddress(f->examined[QLatin1String(key)]); };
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
            a.name = own[0]->shown();
            a.path = own[0]->path;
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
    a.name = code->shown();
    a.path = code->path;
    a.runIsLoad = code->examined["run_is_load"].toBool();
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

QString addressError(const QString& load, const QString& run) {
    const auto bad = [](const QString& t) { return !t.trimmed().isEmpty() && !parseAddress(t); };
    if (bad(load)) return "The load address is not a hexadecimal number.";
    if (bad(run)) return "The run address is not a hexadecimal number.";
    return {};
}

QString formatAddress(quint32 address) { return QString("%1").arg(address, 4, 16, QChar('0')).toUpper(); }
QString formatAddress(const QJsonValue& address) { return address.isDouble() ? formatAddress(quint32(address.toInteger())) : QString(); }

bool isOther(const QString& typed, const QString& own) { return !typed.trimmed().isEmpty() && parseAddress(typed) != parseAddress(own); }

QString runToOffer(const QString& load, const QString& run, const QString& ownRun) {
    const auto to = parseAddress(load);
    return to && parseAddress(run) == parseAddress(ownRun) ? formatAddress(*to) : QString();
}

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
    if (file.path == a.path) {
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

}  // namespace selection
