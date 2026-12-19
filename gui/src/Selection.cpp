#include "Selection.hpp"

#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QRegularExpression>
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
    if (offer["conversion"].toString() == "copy") return "same name";
    const QJsonArray w = offer["writes"].toArray();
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
    for (const QJsonValue& v : examined["devices"].toArray()) d.append({v["key"].toString(), v["name"].toString()});
    return d;
}

bool File::isSource() const { return examined["kind"]["code"].toString() == "kind.assembly"; }

QString File::kind() const {
    const QString k = library::sentence(examined["kind"]);
    return k.isEmpty() ? QString("Other file") : k;
}

Computers computers(const QList<File>& files, const QString& chosen) {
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

Addresses addresses(const QList<File>& files, const QString& conversion) {
    Addresses a;
    const File* code = nullptr;
    int n = 0;
    for (const File& f : files) {
        if (f.isSource() || f.bareBytes()) {
            code = &f;
            ++n;
        }
    }
    if (n == 0) {
        a.why = "Only for assembly source and bytes without a header";
        return a;
    }
    if (n > 1) {
        a.why = "Several files: each keeps its own addresses";
        return a;
    }
    const QString held = offerOf(*code, conversion)["addresses"].toString();
    a.name = code->name;
    a.load = held == "load" || held == "load-run";
    a.run = held == "load-run";
    if (!a.load) a.why = code->isSource() && code->examined["load"].isNull() && conversion != "copy" ? "Each output of the source has its own addresses"
                                                                            : "This target holds no addresses";
    else if (!a.run) a.why = "This target holds no run address";
    a.required = a.load && code->bareBytes();
    a.fromSource = a.load && code->isSource();
    if (a.fromSource) {
        const auto hex = [&](const char* key) {
            const QJsonValue v = code->examined[QLatin1String(key)];
            return v.isDouble() ? formatAddress(quint32(v.toDouble())) : QString();
        };
        a.loadDefault = hex("load");
        a.runDefault = hex("run");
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

QJsonObject request(const File& file, const QString& wanted, const Choice& choice, const Addresses& a, const QString& dir) {
    QJsonObject r{{"input", file.path}, {"dir", dir}};
    if (choice.conversion == "copy") {
        r["copy"] = true;
        return r;
    }
    const QJsonValue format = offerOf(file, choice.conversion)["format"];
    if (format.isString()) r["format"] = format;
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

QString command(const QList<QJsonObject>& requests, const QString& dir) {
    QStringList options, inputs;   // in step
    for (const QJsonObject& r : requests) {
        if (r["copy"].toBool()) continue;
        QString o;
        if (r.contains("format")) o += " -f " + r["format"].toString();
        if (r.contains("device")) o += " -d " + r["device"].toString();
        if (r.contains("start_address")) o += " --start-address " + formatAddress(quint32(r["start_address"].toDouble()));
        if (r.contains("run_address")) o += " --run-address " + formatAddress(quint32(r["run_address"].toDouble()));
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
    const QString to = ' ' + shellPath(dir.endsWith('/') ? dir : dir + '/');
    for (qsizetype i = 0; i < options.size(); ++i) commands.append("sde convert" + inputs[i] + options[i] + to);
    return commands.join(" && ");
}

}  // namespace selection
