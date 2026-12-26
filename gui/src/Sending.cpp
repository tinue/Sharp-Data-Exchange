// The Transfer screen with a pocket computer or the emulator on one side: from the choices to the
// plan, the transfer, and a folder or floppy side served as the disk drive X:.
#include <QDir>
#include <QElapsedTimer>
#include <QFileDialog>
#include <QFileInfo>
#include <QLocale>
#include <QMessageBox>
#include <QPushButton>
#include <QSaveFile>
#include <QTemporaryDir>

#include "Library.hpp"
#include "Links.hpp"
#include "TransferPage.hpp"

namespace {

QString number(qint64 n) { return QLocale(QLocale::English).toString(n); }
QString bytes(qint64 n) { return number(n) + (n == 1 ? " byte" : " bytes"); }
// What the dry run says would be sent.
QJsonObject tried(const QJsonObject& run) { return run["report"].toArray().last().toObject()["values"].toObject(); }

}  // namespace

using library::entry;

// ── What is chosen ────────────────────────────────────────────────────────

QString TransferPage::file() const {
    const QList<FileRow> rows = from_->tree()->chosen();
    return way_ == Receive || rows.isEmpty() ? QString() : rows.first().path;
}

QString TransferPage::fileName() const { return QFileInfo(file_).fileName(); }
QString TransferPage::nameOf(const QString& computer) const { return links_->computer(computer)["name"].toString(); }
QString TransferPage::deviceName() const { return nameOf(deviceKey()); }

// The computers that could be on the other side.
QJsonArray TransferPage::choice() const {
    const QJsonObject& now = links_->now();
    const PlacePanel* side = deviceSide();
    const bool emulator = side && side->where() == Where::Emulator, floppy = besideFloppy(), managed = !managed_.isEmpty();
    const QStringList models = library::strings(now["emulator"]["models"]);
    const QJsonArray fits = examined_.value("devices").toArray();
    QJsonArray some;
    for (const QJsonValue& c : now["computers"].toArray()) {
        const QString key = c["key"].toString();
        if (!file_.isEmpty() && !serves_ && !floppy && !managed && !fits.isEmpty() && !entry(fits, "key", key).isObject()) continue;
        if (emulator && (models.isEmpty() ? !c["emulated"].toBool() : !models.contains(key))) continue;
        // As the disk drive X:, or onto and off drives of its own.
        const bool serve = c["links"].toArray().contains("interface"), drives = !c["drives"].toArray().isEmpty();
        if (floppy ? !drives && (!serve || side == from_ || emulator) : serves_ && !serve) continue;
        some.append(c);
    }
    return some;
}

QString TransferPage::deviceKey() const {
    if (!managed_.isEmpty()) return managed_;
    const bool floppy = besideFloppy();
    if (!serves_ && !floppy && plan_.value("device").isString()) return plan_.value("device").toString();
    const QJsonArray all = choice();
    for (const QString& key : {isDevice(from_->where()) ? receiver_ : deviceOf_.value(serves_ || floppy ? QString() : file_), floppy ? QString() : examined_.value("device").toString()})
        if (entry(all, "key", key).isObject()) return key;
    // Its floppy image as the drive X: if the interface for that is there.
    if (floppy && !links_->now()["interfaces"].toArray().isEmpty())
        for (const QJsonValue& c : all)
            if (c["links"].toArray().contains("interface")) return c["key"].toString();
    return all.first()["key"].toString();
}

// Those of the plan, else the computer's without a file.
QJsonArray TransferPage::carriers() const {
    if (!serves_ && managed_.isEmpty() && plan_.value("carriers").isArray()) return plan_.value("carriers").toArray();
    const PlacePanel* side = deviceSide();
    if (!side) return {};
    const QString key = QString(side == from_ ? "receive" : "send") + (besideFloppy() ? "_floppy" : "");
    if (side->where() == Where::Pocket) return links_->computer(deviceKey())[key].toArray();
    const QJsonArray all = links_->now()["emulator"][key].toArray();
    // It doesn't tell which model runs.
    return all.isEmpty() ? QJsonArray{QJsonObject{{"link", "emulator"}, {"usual", true}}} : all;
}

QString TransferPage::link() const {
    if (serves_) return "interface";
    if (!managed_.isEmpty()) return "manager";
    if (!link_.isEmpty()) return link_;
    if (plan_.value("link").isString()) return plan_.value("link").toString();
    const QJsonArray all = carriers();
    for (const QJsonValue& c : all)
        if (c["usual"].toBool()) return c["link"].toString();
    return {};
}

QJsonObject TransferPage::form() const {
    return way_ == Receive ? entry(plan_.value("forms"), "format", plan_.value("format").toString()).toObject()
                           : entry(plan_.value("forms"), "form", plan_.value("form").toString()).toObject();
}

QJsonObject TransferPage::request() const {
    const bool receive = way_ == Receive;
    QJsonObject r{{"place", keyOf(receive ? from_->where() : to_->where())}};
    const QString device = receive ? receiver_ : deviceOf_.value(file_);
    if (!device.isEmpty()) r["device"] = device;
    if (!link_.isEmpty()) r["link"] = link_;
    if (!port_.isEmpty()) r["port"] = port_;
    if (flow_ && link() == "serial") r["flow_control"] = *flow_;
    if (receive) {
        r["get"] = to_->fileName().isEmpty() ? to_->folder() : QDir(to_->folder()).filePath(to_->fileName());
        if (!writeAs_.isEmpty()) r["format"] = writeAs_;
        return r;
    }
    r["put"] = file_;
    const QJsonObject chosen = formOf_.value(file_);
    if (chosen["format"].isString()) r["format"] = chosen["format"];
    if (chosen["raw"].toBool()) r["raw"] = true;
    // Both, if one is not the file's own: a new header has no other source for them.
    const Given g = given();
    const auto load = selection::parseAddress(g.load), run = selection::parseAddress(g.run);
    if (load && !r.contains("raw") && (load != selection::parseAddress(g.ownLoad) || run != selection::parseAddress(g.ownRun))) {
        r["start_address"] = qint64(*load);
        if (run) r["run_address"] = qint64(*run);
    }
    return r;
}

TransferPage::Given TransferPage::given() const {
    const Typed t = typed_.value(file_);
    const QString load = selection::formatAddress(examined_.value("load")), run = selection::formatAddress(examined_.value("run"));
    return {load, run, t.load.value_or(load), t.run.value_or(run)};
}

// ── From the choices to the plan ──────────────────────────────────────────

bool TransferPage::dropMisfits() {
    bool any = false;
    // A link belongs to the computer it was chosen for (D36).
    const QString device = deviceKey();
    const QJsonValue mine = entry(plan_.value("carriers"), "link", link_);
    if (!link_.isEmpty() && !device.isEmpty() && (device != linkFor_ || mine["refused"].isObject())) {
        resetLink();
        any = true;
    }
    if (flow_ && !device.isEmpty() && !links_->computer(device)["flow_control"].isBool()) {
        flow_.reset();
        any = true;
    }
    const QString kind = link() == "serial" ? "ports" : link() == "interface" ? "interfaces" : way_ == Receive ? "inputs" : "outputs";
    if (!port_.isEmpty() && !entry(links_->now()[kind], link() == "audio" ? "name" : "port", port_).isObject()) {
        port_.clear();   // it is gone
        any = true;
    }
    return any;
}

void TransferPage::lookTransfer() {
    const QString now = file();
    if (now != file_) examined_ = {};
    file_ = now;
    goTip_ = way_ == Receive ? "Looking at the links…" : "Looking at the file…";
    if (links_->now().isEmpty() || (way_ != Receive && file_.isEmpty()) || !problem_.isEmpty()) {
        planned({}, {}, {}, {});
        return;
    }
    QJsonObject r = asked_ = request();
    const bool put = way_ != Receive;
    if (put) r["dry_run"] = true;
    looking_.start([this, r, put](const Jobs::Task& task) {
        QJsonObject x;
        if (put) x = library::examine({{"input", r["put"]}, {"brief", true}}, task.canceller());
        QStringList log;
        const auto keep = [&](const QJsonObject& e) {
            const QString name = e["event"].toString();
            if (name == "diagnostics" || name == "status" || name == "warning") log += library::lines(e);
        };
        // What is sent is tried as a dry run, so that what can't be sent shows now.
        const library::Done t = library::transfer(r, !put, task.canceller(), keep, keep);
        task.post([=, this] { planned(x, t.plan, t.run, log); });
    });
    showButtons();
}

void TransferPage::planned(const QJsonObject& examined, const QJsonObject& plan, const QJsonObject& run, const QStringList& log) {
    examined_ = examined;
    plan_ = plan["ok"].toBool() ? plan : QJsonObject();
    dry_ = run;
    lines_.clear();
    for (const QString& l : log) lines_.append(brief(l));
    const bool chosen = !link_.isEmpty();
    // What was asked may depend on the answer: RTS/CTS is only for a serial cable.
    if (!plan.isEmpty()) {
        const bool dropped = dropMisfits();
        if (dropped || request() != asked_) {
            if (chosen && link_.isEmpty()) shownLink_ = "?";   // said below, once it is known
            return look();
        }
    }
    error_ = {};
    if (plan.contains("error")) error_ = plan["error"].toObject();
    else if (run.contains("error")) error_ = run["error"].toObject();
    // Raw bytes can't go onto a tape: back to the usual form.
    if (error_.value("code") == "put.not-for-tape" && formOf_.remove(file_)) {
        channel_->showMade("The form is the usual one again: a tape needs a header");
        return look();
    }
    if (error_.isEmpty() && plan_.value("problem").isObject()) error_ = plan_.value("problem").toObject();
    showTransfer();
}

void TransferPage::showTransfer() {
    // A link that changed with the computer is named once.
    if (!plan_.isEmpty()) {
        const QString place = keyOf(way_ == Receive ? from_->where() : to_->where()) + QString::number(way_);
        const bool same = shownFor_.startsWith(place);
        if (same && shownFor_ != place + deviceKey() && link() != shownLink_ && link_.isEmpty())
            channel_->showMade("Carried by: " + Links::nameOf(link()) + ", the default for the " + deviceName());
        shownFor_ = place + deviceKey();
        shownLink_ = link();
    }
    const bool put = way_ != Receive;
    const QString bad = transferAddressError();
    const bool unreachable = error_.isEmpty() && plan_.value("unreachable").isObject();
    ready_ = !plan_.isEmpty() && error_.isEmpty() && !unreachable && bad.isEmpty() && problem_.isEmpty();

    const QString kind = library::sentence(examined_.value("kind"));
    const QString device = deviceName().isEmpty() ? "—" : deviceName();
    if (put) channel_->showWay(file_.isEmpty() ? "—" : kind.isEmpty() ? "Other file" : kind, way_ == Load ? "Calc-U-1600" : device);
    else channel_->showWay(from_->where() == Where::Emulator ? "Calc-U-1600" : device, plan_.isEmpty() ? "—" : library::text(form()["title"]));
    showCarriers();
    showForms();
    showTransferAddresses();
    showDevice();
    if (!put) {
        showArriving();
        if (ready_)
            lines_ = {QString("%1 → %2 → %3 → %4").arg(plan_.value("port_name").toString(), device, library::text(form()["title"]).toLower(),
                                                      shownPath(asked_.value("get").toString()))};
        to_->setNote({});
        to_->setFoot("The file is named after the name in its header, unless you give one.", false);
    }

    bottom_->showPaper(false);
    const QString said = library::sentence(error_);
    lines_.removeAll(said);   // said at the right
    // What is handed over is not reported by the library as a link is.
    if (put && lines_.isEmpty() && !plan_.isEmpty())
        lines_ = {QString("%1: %2 → %3 → %4 → %5").arg(fileName(), kind, device, library::text(form()["title"]).toLower(), way_ == Load ? "Calc-U-1600" : Links::nameOf(link()))};
    bottom_->setLines(put && file_.isEmpty() ? QStringList("Nothing selected: pick a file on the left.") : lines_);
    bottom_->showCommand(bad.isEmpty() ? plan_.value("command").toString() : QString(),
                         !plan_.isEmpty() && bad.isEmpty() && link() == "direct" ? "Loading directly has no command line." : "");
    QString outcome;
    if (!problem_.isEmpty()) outcome = problem_ + '.';
    else if (!bad.isEmpty()) outcome = bad;
    else if (!error_.isEmpty()) outcome = said + '.';
    else if (unreachable) outcome = "Not connected: " + library::text(plan_.value("unreachable")) + '.';
    bottom_->showOutcome(outcome, !outcome.isEmpty());
    const QJsonObject t = tried(dry_);
    bottom_->showProgress(ready_                     ? put ? "Ready" : link() == "audio" ? "Not listening yet" : "Not started"
                          : put && file_.isEmpty()   ? "Nothing selected" : "Not ready",
                          !ready_ || !put || link() == "direct" ? QString()
                          : t.contains("seconds")               ? QString("0 / %1 s").arg(t["seconds"].toDouble(), 0, 'f', 1)
                          : t.contains("bytes")                 ? "0 / " + bytes(t["bytes"].toInteger()) : QString(), 0);
    goTip_ = put && file_.isEmpty() ? QString("Select files on the left")
           : form()["needs_load"].toBool() && !bad.isEmpty() ? QString("Give the load address first") : outcome;
    showButtons();
    tabs_.start();
    emit status(put && file_.isEmpty() ? "Pick a file to send"
                : !ready_              ? outcome
                : way_ == Load         ? "Ready to load " + fileName() + " into Calc-U-1600"
                : put                  ? "Ready to send " + fileName() + " to the " + device
                                       : "Ready to receive from the " + device);
}

// ── The channel ───────────────────────────────────────────────────────────

void TransferPage::showCarriers() {
    const QJsonObject& now = links_->now();
    const QJsonObject k = links_->computer(deviceKey());
    const QString used = link();
    const bool put = !isDevice(from_->where()), emulator = deviceSide()->where() == Where::Emulator;
    // As planned: the port in use, not only the usual one.
    const QString planned = plan_.value("link") == used && !serves_ ? plan_.value("port_name").toString() : QString();
    const QJsonArray interfaces = now["interfaces"].toArray();
    QList<ChannelPanel::Carrier> all;
    for (const QJsonValue& v : carriers()) {
        ChannelPanel::Carrier c;
        c.key = v["link"].toString();
        c.title = Links::nameOf(c.key);
        c.usual = v["usual"].toBool();
        c.on = c.key == used;
        c.refused = library::sentence(v["refused"]);
        const QString port = c.on ? planned : QString();
        if (c.key == "serial") {
            c.detail = port.isEmpty() ? k["port_name"].toString() : port;
            c.there = !c.detail.isEmpty();
            c.state = c.there ? "Plugged in" : k["port_problem"].isObject() ? "Choose a port" : "Not plugged in";
        } else if (c.key == "audio") {
            c.detail = port.isEmpty() ? k[put ? "audio_output" : "audio_input"].toString() : port;
            c.there = !c.detail.isEmpty();
            c.state = c.there ? "Available" : "Not connected";
            c.detail += (c.there ? "\n" : "") + QString("Needs the %1 cassette interface").arg(k["cassette"].toString());
        } else if (c.key == "interface") {
            c.there = !interfaces.isEmpty();
            c.state = !c.there ? "Not plugged in" : !serves_ ? "Plugged in" : serving() ? "On" : "Off";
            c.detail = "Sharp Pocket Interface" + (c.there ? " · " + interfaces.first()["name"].toString() : QString());
        } else if (c.key == "manager") {
            const QString drives = library::strings(k["drives"]).join(", ");
            c.there = c.on && online_;
            c.state = c.on ? managerState() : !emulator && k["port_name"].toString().isEmpty() ? "Not plugged in" : "Off";
            c.detail = "Keeps files on " + drives + " of the " + k["name"].toString();
        } else if (c.key == "direct") {
            c.title = "Load directly";
            c.state = "To its memory";
            c.detail = "Straight into the running machine’s memory, like dropping the file on its window.";
        } else {
            c.title = put ? "Through its serial port" : "Its serial port";
            c.state = put ? "You load it there" : "You save it there";
            c.detail = put ? "You type the load command in the emulator, as on the real machine."
                          : "Calc-U-1600 sends what is saved to its serial port.";
        }
        all.append(c);
    }
    channel_->showCarriers(all);

    // The settings of the one in use.
    QList<std::pair<QString, QString>> entries;
    const auto automatic = [&](const QString& usual, const char* none) { entries.append({usual.isEmpty() ? QString(QLatin1String(none)) : usual + " (auto)", ""}); };
    const QString shown = port_.isEmpty() ? planned : QString();
    if (used == "serial" || used == "manager") {
        automatic(shown.isEmpty() ? k["port_name"].toString() : shown, "No port plugged in");
        for (const QJsonValue& p : now["ports"].toArray()) {
            const QStringList owners = library::strings(p["computers"]);
            entries.append({p["name"].toString() + (owners.isEmpty() ? "" : " (" + owners.join(", ") + ")"), p["port"].toString()});
        }
    } else if (used == "audio") {
        automatic(shown.isEmpty() ? k[put ? "audio_output" : "audio_input"].toString() : shown, "No device");
        for (const QJsonValue& d : now[put ? "outputs" : "inputs"].toArray()) entries.append({d["name"].toString(), d["name"].toString()});
    } else {
        automatic(interfaces.first()["name"].toString(), "Not plugged in");
        for (const QJsonValue& i : interfaces) entries.append({i["name"].toString(), i["port"].toString()});
    }
    const QString setting = used == "audio" ? put ? "Output" : "Input" : used == "interface" ? "Interface" : "Port";
    channel_->showSetting(setting, entries, port_, entries.size() > 1, entries.size() > 1 ? QString() : entries.first().first);
    const bool can = (used == "serial" || (used == "manager" && !emulator)) && k["flow_control"].isBool();
    channel_->showFlow(true, can && flow_.value_or(k["flow_control"].toBool()), can,
                       can && used == "manager" ? "Only for sending the SDE Manager: it does without these lines"
                       : can              ? "The pocket computer holds the transfer off while its buffer is full"
                       : used == "serial" ? "Only the PC-1600 has these lines" : "Only a serial cable has these lines");
    const bool floppy = from_->where() == Where::Floppy;
    const auto x = std::find_if(all.begin(), all.end(), [](const ChannelPanel::Carrier& c) { return c.key == "interface"; });
    const bool canServe = x != all.end() && x->refused.isEmpty();
    const QString one = "A floppy image is served as a whole";
    channel_->showDrive(way_ == Send && used == "interface", serves_, canServe, canServe ? "The folder is drive X: until Stop: the pocket computer reads and saves files there" : x == all.end() ? QString() : x->refused,
                        floppy ? one : QString());
}

void TransferPage::showForms() {
    if (serves_) return;   // each file passes as it is stored
    QList<ChannelPanel::Form> cards;
    const QJsonArray all = plan_.value("forms").toArray();
    const bool receive = way_ == Receive;
    const QString key = receive ? "format" : "form", used = form()[key].toString();
    const auto said = [](const QJsonValue& v) { return v.isString() ? v.toString() : library::sentence(v); };
    for (const QJsonValue& f : all) {
        ChannelPanel::Form c{f[key].toString(), said(f["title"]), "", said(f["about"]), f[key].toString() == used, library::sentence(f["refused"])};
        if (f["raw"].toBool()) c.hint = "--raw";
        cards.append(c);
    }
    channel_->showForms(cards, !cards.isEmpty() || receive ? "" : file_.isEmpty() ? "Select files on the left." : "This can’t be sent.");
}

QString TransferPage::transferAddressError() const {
    const QJsonObject f = form();
    if (way_ == Receive || f["addresses"].toString("none") == "none") return {};
    const auto [ownLoad, ownRun, load, run] = given();
    if (const QString bad = selection::addressError(load, run); !bad.isEmpty()) return bad;
    if (!load.trimmed().isEmpty()) return {};
    if (f["needs_load"].toBool()) return fileName() + " has no header: give the load address.";
    return !run.trimmed().isEmpty() && run != ownRun ? "A run address needs a load address." : QString();
}

void TransferPage::showTransferAddresses() {
    if (way_ == Receive || serves_) return;
    const QJsonObject f = form();
    const QString takes = f["addresses"].toString("none");
    const Given g = given();
    const bool can = takes != "none", canRun = takes == "load-run", needs = f["needs_load"].toBool();
    const QString load = can ? g.load : QString(), run = canRun ? g.run : QString();
    const bool source = examined_.value("kind")["code"] == "kind.assembly";
    const bool moved = can && !g.ownLoad.isEmpty() && selection::isOther(load, g.ownLoad);
    const QString none = file_.isEmpty() ? "Select a file on the left"
                       : f["raw"].toBool() ? "Bytes as they are need no address" : "This file has no addresses";
    const QString bad = can ? transferAddressError() : QString();
    const QString only = "Another address changes only the header, not the code.";
    const QString note = !can           ? none + '.'
                       : !bad.isEmpty() ? bad
                       : moved          ? QString("Changed: the %1 says &%2. Only the header changes.").arg(source ? "source" : "header", g.ownLoad)
                       : needs          ? "The file has no header."
                       : source         ? "From the source (.org, .entry). " + only
                                        : "From the header. " + only;
    channel_->showAddresses({load, needs ? "required, e.g. 40C5" : "", can ? "Where the bytes load" : none, can},
                            {run, canRun ? "optional" : "", canRun ? "Where the program starts" : can ? "This form has no place for a run address" : none, canRun},
                            note, !bad.isEmpty() || moved);
    channel_->offerRun(moved && canRun && examined_.value("run_is_load").toBool() ? selection::runToOffer(load, run, g.ownRun) : QString());
}

// ── The pocket computer ───────────────────────────────────────────────────

void TransferPage::showDevice() {
    PlacePanel* side = way_ == Receive ? from_ : to_;
    const bool emulator = side->where() == Where::Emulator, receive = way_ == Receive;
    PlacePanel::Device d;
    d.key = deviceKey();
    d.name = nameOf(d.key);
    const QJsonArray all = choice();
    for (const QJsonValue& c : all) d.choice.append({c["key"].toString(), c["name"].toString()});
    const bool several = d.choice.size() > 1;
    d.chip = d.key.isEmpty() ? "" : several ? "Can be changed" : receive && emulator ? "Fixed by the emulator" : !file_.isEmpty() && !serves_ ? "Fixed by the file" : "";
    if (emulator) {
        const QJsonObject e = links_->now()["emulator"].toObject();
        const QString model = nameOf(library::strings(e["models"]).value(0));
        d.state = stateText(e["running"].toBool(), !e["running"].toBool() ? "Not running" : "Running" + (model.isEmpty() ? QString() : " · " + model));
    }
    const QString chosen = receive ? receiver_ : deviceOf_.value(serves_ ? QString() : file_);
    if (serves_) d.why = "One of the pocket computers with a disk drive X:.";
    else if (!problem_.isEmpty()) d.why = problem_ + '.';
    else if (receive && emulator) d.why = "Calc-U-1600 runs a " + d.name + '.';
    else if (receive) d.why = "It must be the one that sends" + (chosen.isEmpty() ? " (" + library::text(plan_.value("device_why")) + ")." : QString("."));
    else if (file_.isEmpty()) d.why = "The file picked decides which it can be.";
    else if (!chosen.isEmpty()) d.why = "Chosen here.";
    else if (plan_.value("device_why").isObject()) d.why = fileName() + ": " + library::text(plan_.value("device_why")) + '.';
    d.drives = drives(d.key);
    d.title = serves_ ? "Drive X: on the " + d.name : emulator ? receive ? "Saving in Calc-U-1600" : "In Calc-U-1600" : (receive ? "Saving on the " : "Loading on the ") + (d.name.isEmpty() ? "pocket computer" : d.name);
    d.steps = steps();
    side->showDevice(d);
}

QList<PlacePanel::Step> TransferPage::steps() const {
    QList<PlacePanel::Step> all;
    if (serves_) {
        // Examples: a file it can load, and a new name to save under.
        QString name = "NAME";
        QStringList taken;
        for (const FileRow& r : from_->tree()->files()) {
            const QString f = r.name.toUpper();
            taken.append(f);
            if (name == "NAME" && f.endsWith(".BAS") && !r.unreadable) name = f.chopped(4);
        }
        QString other;
        for (int n = 2; other.isEmpty() || taken.contains(other + ".BAS"); ++n) other = name.left(4) + QString::number(n);
        return {{"Once drive X: is on, list, load or save files, for example:", {"FILES \"X:\"", "LOAD \"X:" + name + '"', "SAVE \"X:" + other + '"'}, {}},
                {"Files it saves appear on the left.", {}, {}}};
    }
    const QJsonArray planned = plan_.value("steps").toArray();
    const QString by = link();
    const bool put = way_ != Receive;
    if (by == "direct" && !plan_.isEmpty()) {
        for (const QJsonValue& s : planned)
            all.append({s["action"] == "prepare" ? "Before: " + s["text"].toString() : s["text"].toString(), library::strings(s["typed"]), {}});
        all.append({"Press Load into Calc-U-1600 here.", {}, {}});
        const QString next = library::text(plan_.value("next"));
        if (!next.isEmpty()) all.append({"After: " + next + (plan_.value("start").toArray().isEmpty() ? "." : ":"), library::strings(plan_.value("start")), {}});
        return all;
    }
    const bool lent = by == "interface";   // the file is there before the command is typed
    const QString press = by == "audio" ? "Press Play tape here" : "Press Send here";
    for (const QJsonValue& s : planned) {
        const QString action = s["action"].toString(), text = s["text"].toString();
        const QStringList typed = library::strings(s["typed"]);
        if (action == "connect") all.append({"Connect " + text + '.', {}, {}});
        else if (action == "set-up") all.append({"Set up the port (after each power-on):", typed, {}});
        else {
            if (!put) all.append({"Press Receive here first.", {}, {}});
            else if (lent) all.append({press + " first.", {}, {}});
            all.append({put ? "Type the load command, then wait:" : "Then save the program:", typed, text.isEmpty() ? "" : put ? text : "Or: " + text});
        }
    }
    if (put && !lent && !planned.isEmpty()) all.append({press + '.', {}, {}});
    return all;
}

void TransferPage::showArriving(const QString& name) {
    if (way_ != Receive) return;
    const QString typed = to_->fileName();
    Result r;
    r.name = !name.isEmpty() ? name : typed.isEmpty() ? "(from header)" : typed;
    r.state = FileRow::Arriving;
    r.tip = "The file that is received next";
    to_->tree()->setResults({r});
}

QString TransferPage::goText() const {
    if (serves_) return stopping() ? "Stopping…" : serving() ? "Stop drive X:" : "Start drive X:";
    if (busy() && !connecting()) return stopping() ? "Stopping…" : "Cancel";
    if (!managed_.isEmpty()) return managerGoText();
    if (way_ == Convert) {
        qsizetype n = 0;
        for (const Preview& p : previews_) n += !p.refused;
        const QString verb = conversion() == "copy" ? "Copy" : "Convert";
        return ready_ && n ? verb + ' ' + plural(n, "file", "files") : verb;
    }
    if (way_ == Receive) return "Receive";
    if (link() == "direct") return "Load into Calc-U-1600";
    if (link() == "audio") return "Play tape";
    const QJsonObject t = tried(dry_);
    if (ready_ && t.contains("lines")) return QString("Send %1 lines").arg(number(t["lines"].toInteger()));
    if (ready_ && t.contains("bytes")) return "Send " + bytes(t["bytes"].toInteger());
    return "Send";
}

// ── The transfer ──────────────────────────────────────────────────────────

void TransferPage::start() {
    state_ = Running;
    done_ = total_ = 0;
    const bool put = way_ != Receive, tape = !put && link() == "audio";
    bottom_->setLines(lines_);
    bottom_->showOutcome({});
    bottom_->showProgress(way_ == Load && link() == "direct" ? "Loading" : put ? "Sending" : tape ? "Waiting for the lead-in tone…" : "Waiting for the " + deviceName(), {}, 0);
    if (tape) bottom_->showTape({});
    showArriving();
    links_->pause(true);
    showButtons();
    emit status(put ? QString("Sending %1 to the %2…").arg(fileName(), deviceName()) : "Waiting for the " + deviceName() + "…");

    // Exactly what is shown: the same computer and channel, whatever was unplugged since.
    QJsonObject r = request();
    r["device"] = plan_.value("device");
    r["link"] = plan_.value("link");
    // Received into a folder of its own, so that nothing half-done or unasked lands in the user's.
    std::shared_ptr<QTemporaryDir> into;
    if (!put) {
        into = std::make_shared<QTemporaryDir>();
        r["get"] = to_->fileName().isEmpty() ? into->path() : into->filePath(to_->fileName());
    }
    running_.start([this, r, into, put](const Jobs::Task& task) {
        QElapsedTimer last;
        const auto show = [&](const QJsonObject& e) {
            const QString name = e["event"].toString();
            if (name == "diagnostics" || name == "note" || name == "detail") return;   // already in the preview
            if (name == "sent" || name == "received" || name == "tape" || name == "playing") {
                // As often as the eye can follow.
                if (last.isValid() && last.elapsed() < 50 && e["done"] != e["total"]) return;
                last.start();
            }
            task.post([this, e] { progress(e); });
        };
        const library::Done t = library::transfer(r, false, task.canceller(), [&](const QJsonObject& e) { if (!put) show(e); }, show);
        const QJsonObject a = t.answer();
        task.post([=, this] {
            const bool ok = a["ok"].toBool();
            finish(ok ? Done : Failed, a);
            if (ok && into) received(into->path());
        });
    });
}

void TransferPage::progress(const QJsonObject& e) {
    const QString name = e["event"].toString();
    if (name == "sent" || name == "received") {
        done_ = e["done"].toInteger();
        total_ = e["total"].toInteger();
        const QString what = name == "sent" ? "Sending" : "Receiving";
        bottom_->showProgress(total_ ? QString("%1… %2 %").arg(what).arg(100 * done_ / total_) : what,
                              total_ ? number(done_) + " / " + bytes(total_) : bytes(done_), total_ ? int(1000 * done_ / total_) : 0);
        if (total_) emit status(QString("%1 the %2… %3 %").arg(name == "sent" ? "Sending to" : "Receiving from", deviceName()).arg(100 * done_ / total_));
    } else if (name == "playing") {
        const double done = e["done"].toDouble(), seconds = e["seconds"].toDouble();
        bottom_->showProgress("Playing", QString("%1 / %2 s").arg(done * seconds, 0, 'f', 1).arg(seconds, 0, 'f', 1), int(1000 * done));
        done_ = qint64(done * 1000);
    } else if (name == "tape") {
        BottomPanel::Tape t;
        t.found = e["found"].toBool();
        if (e["level"].isDouble()) t.level = e["level"].toDouble();
        if (e["done"].isDouble()) {
            done_ = e["done"].toInteger();
            QString what = library::text(e["kind"]);
            if (const QString n = e["name"].toString(); !n.isEmpty()) what += (what.isEmpty() ? "" : " ") + ("“" + n + "”");
            t.header = what.isEmpty() ? "read" : what;
            t.data = bytes(done_);
            showArriving(to_->fileName().isEmpty() ? e["name"].toString() : QString());
            emit status("Receiving " + (what.isEmpty() ? "from tape" : what) + "… " + bytes(done_));
        }
        bottom_->showTape(t);
        bottom_->showProgress(t.found ? "Receiving" : "Waiting for the lead-in tone…", t.data, 0);
    } else if (e.contains("message")) {
        bottom_->add(brief(library::sentence(e["message"])));
    }
}

void TransferPage::cancel() {
    if (!busy()) return;
    if (asking()) {
        if (stopping()) return;
        stop_->cancel();   // the manager still closes its file, or deletes it if it is not complete
        connecting() ? void(connectNote_ = "Stopping…") : bottom_->showProgress("Stopping…", {}, 1000, Meter::Stopped);
        showButtons();
        emit status("Stopping…");
        return;
    }
    if (serving()) {
        if (stopping()) return;
        stop_->cancel();   // it goes on until the open files are written
        bottom_->showProgress("Stopping…", {}, 1000, Meter::Good);
        showButtons();
        emit status("Stopping drive X:…");
        return;
    }
    running_.cancel();   // what it still reports is dropped
    finish(Cancelled, {});
}

void TransferPage::finish(State state, const QJsonObject& answer) {
    state_ = state;
    report_ = true;
    links_->pause(false);
    const bool put = way_ != Receive, direct = link() == "direct";
    const QString name = direct ? "Calc-U-1600" : "the " + deviceName();
    if (state == Done) {
        bottom_->showProgress("Done", {}, 1000, Meter::Good);
        if (put) {
            QStringList said;
            for (const QJsonValue& m : answer["report"].toArray()) said.append(brief(library::sentence(m)));
            for (const QString& s : std::as_const(said)) bottom_->add(s);
            const QStringList typed = library::strings(plan_.value("start"));
            // Whether Calc-U-1600 took it, only its window shows.
            QString end = direct ? said.value(0) + '.' : "Sent to " + name + '.';
            if (plan_.value("next").isObject()) end += ' ' + library::sentence(plan_.value("next")) + (typed.isEmpty() ? "." : ": " + typed.join(", "));
            else if (!typed.isEmpty()) end += " To start it, type: " + typed.join(", ");
            bottom_->showOutcome(end);
            emit status(fileName() + (direct ? " handed to " : " sent to ") + name);
        }
    } else if (state == Cancelled) {
        bottom_->showProgress("Cancelled", {}, 1000, Meter::Stopped);
        bottom_->add("Cancelled");
        if (way_ == Convert) bottom_->showOutcome("Cancelled. Files that were done before stay.", true);
        else if (direct) bottom_->showOutcome("Cancelled.", true);
        else if (put)
            bottom_->showOutcome((done_ ? "It got only a part of the file. " : "Nothing was sent. ")
                                     + QString("The %1 may still be waiting: press BREAK on it.").arg(deviceName()), true);
        else {
            bottom_->showOutcome(done_ ? "Nothing was saved: the file was not complete. If " + name + " is still saving, press BREAK on it." : "Nothing was saved.", true);
        }
        emit status(put ? "Cancelled" : "Stopped: nothing was saved");
        if (way_ == Convert) {
            goTip_ = "Select or change something";
            to_->tree()->reload();
        }
    } else {
        bottom_->showProgress("Failed", {}, 1000, Meter::Bad);
        QString title = put ? "It was not sent" : "Nothing was saved";
        if (put && done_) title = link() == "audio" ? "The tape was not played to its end" : QString("Only %1 of %2 were sent").arg(number(done_), bytes(total_));
        bottom_->showOutcome(title + ": " + library::text(answer["error"]) + '.', true);
        emit status("Failed: " + title.left(1).toLower() + title.mid(1));
    }
    if (way_ == Receive && state != Done) showArriving();
    showButtons();
}

// A name that is taken: asked unless files may be replaced, since what was received can't be had
// again without another save.
void TransferPage::received(const QString& from) {
    QStringList saved, failed;
    const QString folder = to_->folder();
    for (const QFileInfo& f : QDir(from).entryInfoList(QDir::Files, QDir::Name)) {
        const QDir to(folder);
        QString name = f.fileName();
        if (to.exists(name)) {
            bool replace = channel_->replacing();
            if (!replace) {
                QMessageBox ask(QMessageBox::Question, "Receive", QString("%1 is already in %2.").arg(name, shownPath(folder)), QMessageBox::NoButton, this);
                ask.setInformativeText("Replace it with the file received now, or keep both?");
                auto* yes = ask.addButton("Replace", QMessageBox::DestructiveRole);
                auto* both = ask.addButton("Keep Both", QMessageBox::AcceptRole);
                ask.setDefaultButton(both);
                ask.setEscapeButton(both);
                ask.exec();
                replace = ask.clickedButton() == yes;
            }
            if (replace) {
                // The old one goes only once the new one is there.
                QFile got(f.filePath());
                QSaveFile there(to.filePath(name));
                const bool ok = got.open(QIODevice::ReadOnly) && there.open(QIODevice::WriteOnly)
                    && there.write(got.readAll()) == got.size() && there.commit();
                (ok ? saved : failed).append(name);
                if (ok) got.remove();   // else it is there still for another folder
                continue;
            }
            for (int i = 2; to.exists(name); ++i)
                name = QString("%1 %2%3").arg(f.completeBaseName()).arg(i).arg(f.suffix().isEmpty() ? "" : '.' + f.suffix());
        }
        (QFile::rename(f.filePath(), to.filePath(name)) ? saved : failed).append(name);
    }
    to_->tree()->reload();
    QList<Result> rows;
    for (const QString& n : std::as_const(saved)) {
        bottom_->add("Saved " + n);
        Result r;
        r.name = n;
        r.state = FileRow::Written;
        r.size = QFileInfo(QDir(folder).filePath(n)).size();
        rows.append(r);
    }
    to_->tree()->setResults(rows);
    if (failed.isEmpty()) {
        bottom_->showOutcome("Saved " + saved.join(", ") + '.');
        emit status(saved.join(", ") + " saved");
        return;
    }
    // Not lost: it stays where it was received until it can be saved.
    QMessageBox::warning(this, "Receive", failed.join(", ") + " can't be written to " + shownPath(folder) + ". Choose another folder.");
    const QString d = QFileDialog::getExistingDirectory(this, "Choose the folder to save to", QDir::homePath());
    if (!d.isEmpty()) {
        to_->setFolder(d);
        return received(from);
    }
    bottom_->showProgress("Failed", {}, 1000, Meter::Bad);
    bottom_->showOutcome("Nothing was saved: " + failed.join(", ") + " could not be written.", true);
}

void TransferPage::dryRun() {
    if (!canDry()) return;
    QJsonObject r = request();
    r["dry_run"] = true;
    looking_.start([this, r](const Jobs::Task& task) {
        QStringList log;
        const auto keep = [&](const QJsonObject& e) {
            const QStringList lines = library::lines(e);
            for (const QString& l : lines) log += (e["event"] == "detail" ? "  " : "") + l;
        };
        const library::Done t = library::transfer(r, false, task.canceller(), keep, keep);
        for (const QJsonValue& m : t.run["report"].toArray()) log += library::sentence(m);
        const QJsonValue error = t.plan.contains("error") ? t.plan["error"] : t.run["error"];
        if (error.isObject()) log += library::sentence(error);
        task.post([=, this] {
            report_ = true;
            bottom_->setLines(log);
            bottom_->showProgress("Dry run: nothing was sent", {}, 0);
        });
    });
}

// ── The disk drive X: ─────────────────────────────────────────────────────

// One must be named only if there are several.
QString TransferPage::servePort() const {
    const QJsonArray all = links_->now()["interfaces"].toArray();
    return port_.isEmpty() && all.size() == 1 ? all.first()["port"].toString() : port_;
}

QString TransferPage::serveProblem() const {
    if (links_->now()["interfaces"].toArray().isEmpty()) return "Plug in the Sharp Pocket Interface, and connect it to the 11-pin port.";
    if (servePort().isEmpty()) return "Several interfaces are plugged in: choose one under Channel.";
    const QString& t = from_->tree()->trouble();
    return t.isEmpty() ? QString() : t + '.';
}

void TransferPage::showServe() {
    plan_ = dry_ = {};
    const Place& p = from_->tree()->place();
    channel_->showWay(p.floppy() ? p.shown() : "Folder " + QDir(p.folder).dirName(), deviceName() + ", drive X:");
    showCarriers();
    showForms();
    showTransferAddresses();
    showDevice();
    QJsonObject drive{{"x", p.address()}};
    if (links_->now()["interfaces"].toArray().size() > 1 && !port_.isEmpty()) drive["port"] = port_;
    bottom_->showCommand(library::command({{"drive", drive}}), "");
    bottom_->showPaper(true);
    showPicked();
    if (serving()) return;
    const QString problem = serveProblem();
    ready_ = problem.isEmpty();
    goTip_ = problem;
    // How the last one ended stays until something is changed.
    if (!report_) {
        const int bad = from_->tree()->unreadable(), files = from_->tree()->fileCount() - bad;
        QStringList lines{QString("%1 as drive X:, %2, each as it is stored").arg(p.shown(), plural(files, "file", "files"))};
        if (bad) lines.append(QString("%1 with a name that is not 8.3: not on the drive").arg(bad));
        bottom_->setLines(lines);
        driveNote_.clear();
        bottom_->showProgress("Drive X: is off", {}, 0);
        bottom_->showOutcome({});   // what is missing is said under the button
        emit status(ready_ ? "Ready to serve " + p.shown() + " as drive X:" : "Not ready to serve drive X:");
    }
    showButtons();
}

void TransferPage::serve() {
    state_ = Running;
    report_ = true;
    stop_ = std::make_shared<Canceller>();
    from_->tree()->noteServed();
    bottom_->setLines({});
    driveNote_ = "On: the " + deviceName() + " can read and save files on X:.";
    driveBad_ = false;
    bottom_->showProgress("Drive X: is on", {}, 1000, Meter::Good);
    bottom_->showOutcome({});
    links_->pause(true);
    const QJsonObject r{{"x", from_->tree()->place().address()}, {"port", servePort()}};
    serving_.start([this, r, stop = stop_](const Jobs::Task& task) {
        const QJsonObject a = library::serve(r, stop->get(), [&](const QJsonObject& e) { task.post([this, e] { heard(e); }); });
        task.post([this, a] { served(a); });
    });
    showCarriers();
    showPicked();
    showButtons();
    emit status("Serving " + from_->tree()->place().shown() + " as drive X:");
}

void TransferPage::heard(const QJsonObject& e) {
    const QString kind = e["event"].toString();
    if (kind == "printed") bottom_->print(e["text"].toString());
    else if (kind == "status" || kind == "note" || kind == "warning") bottom_->add(library::sentence(e["message"]));
}

void TransferPage::served(const QJsonObject& a) {
    stop_.reset();
    const bool ok = a["ok"].toBool();
    state_ = ok ? Done : Failed;
    links_->pause(false);
    const QString end = ok ? "Drive X: is no longer served" : library::sentence(a["error"]);
    bottom_->add(end);
    bottom_->showProgress(ok ? "Stopped" : "Failed", {}, 1000, ok ? Meter::Stopped : Meter::Bad);
    driveNote_ = ok ? end + '.' : end + ". Drive X: is no longer served.";
    driveBad_ = !ok;
    bottom_->showOutcome(driveNote_, !ok);
    from_->tree()->reload();
    showServe();
    emit status(end);
    links_->refresh();
}
