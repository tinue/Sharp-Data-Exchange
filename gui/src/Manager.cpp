// The Transfer screen with the SDE Manager (D39), a program on the PC-1600 that keeps files on its
// own drives S1:, S2:, X: and Y:. This is the connection and what goes through it; which files and under
// which names is decided as for files to files (Converting.cpp), with a drive on one side.
#include <QElapsedTimer>
#include <QLocale>

#include "Library.hpp"
#include "Links.hpp"
#include "TransferPage.hpp"

using library::entry;

namespace {

const QString kConnect = "Connect to SDE Manager";

QString bytes(qint64 n) { return QLocale(QLocale::English).toString(n) + (n == 1 ? " byte" : " bytes"); }

}  // namespace

PlacePanel* TransferPage::deviceSide() const {
    return isDevice(from_->where()) ? from_ : isDevice(to_->where()) ? to_ : nullptr;
}

bool TransferPage::besideFloppy() const {
    const PlacePanel* side = deviceSide();
    return side && (side == from_ ? to_ : from_)->where() == Where::Floppy;
}

// ── Whether it is in use, and connected ───────────────────────────────────

void TransferPage::manage() {
    const PlacePanel* side = deviceSide();
    const QString was = std::exchange(managed_, {});
    if (side) {
        // A floppy image goes to a computer with such drives only this way.
        const QString key = besideFloppy() ? deviceKey() : link_ == "manager" ? linkFor_ : QString();
        const QJsonObject c = entry(choice(), "key", key).toObject();
        if (!c["drives"].toArray().isEmpty()) managed_ = key;
        else if (link_ == "manager") resetLink();
    }
    if (!managed_.isEmpty()) {
        if (!port_.isEmpty() && !entry(links_->now()["ports"], "port", port_).isObject()) port_.clear();   // it is gone
        plan_ = dry_ = examined_ = {};
        file_.clear();
    }
    if (managed_ != was) lost_.clear();
    if (online_ && reached() != reached_) online_ = false;
    if (!online_) drives_ = {};
    const auto usable = [this](const QString& d) {
        const QJsonValue v = entry(drives_, "drive", d);
        return v.isObject() && !v["problem"].isObject();
    };
    if (!usable(drive_)) {
        drive_ = usable(lastDrive_) ? lastDrive_ : QString();
        for (const QJsonValue& d : std::as_const(drives_))
            if (drive_.isEmpty() && usable(d["drive"].toString())) drive_ = d["drive"].toString();
    }
    for (PlacePanel* p : {from_, to_}) p->setPocket(p == side ? drive_ : QString(), entry(drives_, "drive", drive_).toObject());
}

// Another port or place is another PC-1600, or none.
QString TransferPage::reached() const {
    const PlacePanel* side = deviceSide();
    if (managed_.isEmpty() || !side) return {};
    if (side->where() == Where::Emulator) return "emulator";
    return port_.isEmpty() ? links_->computer(managed_)["port"].toString() : port_;
}

QJsonObject TransferPage::reach() const {
    const bool emulator = deviceSide()->where() == Where::Emulator;
    QJsonObject r{{"link", emulator ? "emulator" : "serial"}};
    if (!emulator && !port_.isEmpty()) r["port"] = port_;
    if (!emulator && flow_) r["flow_control"] = *flow_;
    return r;
}

QString TransferPage::managerState() const {
    if (asking() && !online_) return "Connecting…";
    if (online_) return "Connected";
    return reached().isEmpty() && !managed_.isEmpty() ? "Not plugged in" : "Not connected";
}

QList<PlacePanel::Drive> TransferPage::drives(const QString& computer) const {
    QList<PlacePanel::Drive> all;
    for (const QString& key : library::strings(links_->computer(computer)["drives"])) {
        const QJsonValue d = entry(drives_, "drive", key), why = d["problem"];
        const bool can = d.isObject() && !why.isObject();
        all.append({key, can,
                    managed_.isEmpty() ? QString("Choose SDE Manager under Channel")
                    : !d.isObject()    ? "Not connected: press " + kConnect
                    : can              ? "Files on " + key
                                       : library::sentence(why)});
    }
    return all;
}

void TransferPage::pickDrive(const QString& key) {
    if (busy() || !onDrive()) return;
    drive_ = lastDrive_ = key;
    channel_->showMade({});
    refresh();
}

// ── Before it is connected ────────────────────────────────────────────────

void TransferPage::lookManager() {
    files_.clear();
    offers_.clear();
    previews_.clear();
    computers_ = {};
    addresses_ = {};
    goTip_ = "Looking at the links…";
    showManager({});
    if (links_->now().isEmpty() || !problem_.isEmpty()) return;
    QJsonObject r = reach();
    r["steps"] = true;
    looking_.start([this, r](const Jobs::Task& task) {
        const QJsonObject a = library::pocket(r, task.canceller(), {});
        task.post([this, a] { showManager(a); });
    });
}

// `steps`: the answer to that request; empty while it isn't there.
void TransferPage::showManager(const QJsonObject& steps) {
    const QString name = nameOf(managed_);
    const bool put = deviceSide() == to_;
    channel_->showWay(put ? "Files" : name, put ? name : "Files");
    showCarriers();
    channel_->showForms({}, online_ ? "No drive can be used now." : "What can be done with the files shows once it is connected.");
    channel_->showAddresses({}, {}, {}, false);
    channel_->offerRun({});
    showDrives(steps["steps"].toArray());
    if (!put) to_->tree()->setResults({});
    if (put) showPicked();
    else to_->setNote(plural(to_->tree()->fileCount(), "file", "files"));

    const QJsonValue unreachable = steps.contains("error") ? steps["error"] : steps["unreachable"];
    const QString problem = !problem_.isEmpty() ? problem_ + '.' : unreachable.isObject() ? "Not connected: " + library::text(unreachable) + '.' : QString();
    ready_ = !steps.isEmpty() && problem.isEmpty();
    if (!problem.isEmpty()) goTip_ = problem;
    bottom_->showPaper(false);
    bottom_->showCommand({}, "Connecting has no command of its own: each sde command connects by itself.");
    QStringList lines;
    if (online_)
        for (const QJsonValue& d : std::as_const(drives_)) lines.append(library::sentence(d["problem"]));
    else lines = {"The SDE Manager is a program on the " + name + " that keeps files on its drives.", "It is sent if it isn’t running yet."};
    if (lost_.isEmpty()) bottom_->setLines(lines);
    bottom_->showProgress(!lost_.isEmpty() ? "Failed" : online_ ? "Connected" : "Not connected", {}, lost_.isEmpty() ? 0 : 1000, Meter::Bad);
    bottom_->showOutcome(!lost_.isEmpty() ? lost_ : problem, true);
    showButtons();
    tabs_.start();
    emit status(!lost_.isEmpty() ? lost_ : ready_ ? "Ready to connect to the " + name : problem);
}

// The PC-1600 and its drives, in place of what a link says there.
void TransferPage::showDrives(const QJsonArray& steps) {
    PlacePanel* side = deviceSide();
    const bool emulator = side->where() == Where::Emulator;
    PlacePanel::Device d;
    d.key = managed_;
    d.name = nameOf(managed_);
    const QJsonArray all = choice();
    for (const QJsonValue& c : all) d.choice.append({c["key"].toString(), c["name"].toString()});
    d.chip = d.choice.size() > 1 ? "Can be changed" : "";
    if (emulator) d.state = stateText(true, "Running · " + d.name);
    d.drives = drives(managed_);
    d.drive = drive_;
    d.managed = true;
    d.why = online_ ? "Put a disk into the drive, then press Read again here."
                    : "If its display shows SDE MANAGER, only the last step is needed.";
    d.title = "Starting the SDE Manager";
    if (online_) d.title = "No drive to use";
    else
        for (const QJsonValue& s : steps) {
            const QString action = s["action"].toString();
            const QStringList typed = library::strings(s["typed"]);
            if (action == "connect") d.steps.append({"Connect " + s["text"].toString() + '.', {}, {}});
            else if (action == "set-up") d.steps.append({"Set up the port (after each power-on):", typed, {}});
            else d.steps.append({"Type the command that waits for the SDE Manager:", typed, {}});
        }
    if (!d.steps.isEmpty()) d.steps.append({"Press " + kConnect + " here.", {}, {}});
    side->showDevice(d);
}

QString TransferPage::managerGoText() const {
    if (!onDrive()) return online_ ? "Read again" : kConnect;
    const QString verb = deviceSide() == from_ ? "Fetch" : "Send";
    qsizetype n = 0;
    for (const Preview& p : previews_) n += !p.refused;
    return ready_ && n ? verb + ' ' + plural(n, "file", "files") : verb;
}

// ── What goes through it ──────────────────────────────────────────────────

void TransferPage::goManaged() {
    if (!online_) return ask(Ask::Connect, {{"connect", true}});
    if (!onDrive()) return readAgain();
    QJsonArray files;
    qint64 total = 0;
    for (const Preview& p : std::as_const(previews_)) {
        if (p.refused) continue;
        QJsonObject r = p.request;
        r.remove("listing");
        files.append(r);
        for (const QJsonValue& w : p.answer.value("writes").toArray()) total += w["size"].toInteger();
    }
    if (files.isEmpty()) return;
    const bool put = deviceSide() == to_;
    ask(put ? Ask::Put : Ask::Get, {{put ? "put" : "get", files}, {"replace", channel_->replacing()}}, total);
}

void TransferPage::readAgain() {
    if (!busy() && online_) ask(Ask::List, {{"list", true}});
}

void TransferPage::ask(Ask what, QJsonObject r, qint64 total) {
    typing_.stop();
    looking_.cancel();
    planning_.cancel();
    const QJsonObject to = reach();
    for (auto i = to.begin(); i != to.end(); ++i) r[i.key()] = i.value();
    state_ = Running;
    report_ = true;
    ready_ = false;
    lost_.clear();
    done_ = 0;
    total_ = total;
    stop_ = std::make_shared<Canceller>();
    links_->pause(true);
    const QString name = nameOf(managed_);
    const QString doing = what == Ask::Connect ? "Connecting to the " + name : what == Ask::List ? "Reading the drives of the " + name
                        : what == Ask::Put     ? "Sending to " + drive_ : what == Ask::Get ? "Fetching from " + drive_ : "Deleting from " + drive_;
    if (what != Ask::Put && what != Ask::Get) bottom_->setLines({});
    bottom_->showOutcome({});
    bottom_->showProgress(doing + "…", total ? "0 / " + bytes(total) : QString(), 0);
    showCarriers();
    showButtons();
    emit status(doing + "…");
    serving_.start([this, what, r, stop = stop_](const Jobs::Task& task) {
        QElapsedTimer last;
        const QJsonObject a = library::pocket(r, stop->get(), [&](const QJsonObject& e) {
            const bool end = e["done"] == e["total"];
            if (e.contains("done") && !end && last.isValid() && last.elapsed() < 50) return;
            if (e.contains("done")) last.start();
            task.post([this, what, e] { heardFrom(what, e); });
        });
        task.post([this, what, a] { answered(what, a); });
    });
}

void TransferPage::heardFrom(Ask what, const QJsonObject& e) {
    const QString kind = e["event"].toString();
    if (kind == "status" || kind == "warning") bottom_->add(library::sentence(e["message"]));
    if ((kind != "sent" && kind != "received") || stopping()) return;
    // Each file counts from the start; here it is all of them.
    const qint64 now = e["done"].toInteger(), size = e["total"].toInteger();
    const bool all = what == Ask::Put || what == Ask::Get;
    const qint64 done = (all ? done_ : 0) + now, total = all ? total_ : size;
    if (all && now == size) done_ += size;
    const QString doing = what == Ask::Connect ? "Sending the SDE Manager" : what == Ask::Get ? "Fetching" : "Sending";
    const int part = total ? int(qMin<qint64>(1000, 1000 * done / total)) : 0;
    bottom_->showProgress(QString("%1… %2 %").arg(doing).arg(part / 10), QLocale(QLocale::English).toString(done) + " / " + bytes(total), part);
}

void TransferPage::answered(Ask what, const QJsonObject& a) {
    stop_.reset();
    links_->pause(false);
    const bool ok = a["ok"].toBool(), cancelled = a["error"]["code"] == "run.cancelled";
    state_ = ok ? Done : cancelled ? Cancelled : Failed;
    online_ = a["connected"].toBool();
    reached_ = reached();
    // This computer stays chosen, also when another interface is plugged in.
    if (online_) (deviceSide() == from_ ? receiver_ : deviceOf_[besideFloppy() ? QString() : file_]) = managed_;
    for (const QJsonValue& d : a["drives"].toArray()) {
        qsizetype i = 0;
        while (i < drives_.size() && drives_.at(i)["drive"] != d["drive"]) ++i;
        if (i < drives_.size()) drives_[i] = d;
        else drives_.append(d);
    }
    const QString why = library::sentence(a["error"]);
    // What was planned for the target, before it is shown again with the files that are there now.
    QList<Result> written;
    QStringList failed;
    for (const QJsonValue& f : a["failed"].toArray()) failed.append(f["name"].toString());
    int went = 0;
    for (const Preview& p : std::as_const(previews_)) {
        if (p.refused || failed.contains(p.request["input"].toString().section(':', -1))) continue;
        ++went;
        for (const QJsonValue& w : p.answer.value("writes").toArray()) {
            Result r;
            r.name = w["name"].toString();
            r.size = w["size"].toInteger();
            r.state = FileRow::Written;
            written.append(r);
        }
    }
    if (!online_) lost_ = cancelled ? QString("Cancelled.") : why + '.';
    apply(pairs(from_->where(), to_->where()));
    if (!online_ || what == Ask::Connect || what == Ask::List) {
        look();
        if (!online_) return;
        if (!ok) bottom_->showOutcome(cancelled ? QString("Cancelled.") : why + '.', true);
        return void(emit status(onDrive() ? "Connected: files on " + drive_ : "Connected, but no drive can be used"));
    }

    // As after a conversion: the report stays until something is selected or changed.
    QStringList lines;
    for (const QJsonValue& m : a["report"].toArray()) lines.append(brief(library::sentence(m)));
    for (const QJsonValue& f : a["failed"].toArray()) lines.append("Not written: " + f["name"].toString() + ", " + brief(library::text(f["problem"])));
    if (!ok) lines.append(cancelled ? "Cancelled" : why);
    previews_.clear();
    goTip_ = "This is done: select or change something";
    bottom_->setLines(lines);
    const bool bad = !ok || !failed.isEmpty();
    bottom_->showProgress(cancelled ? "Cancelled" : bad ? "Failed" : "Done", {}, 1000, cancelled ? Meter::Stopped : bad ? Meter::Bad : Meter::Good);
    QString end;
    if (what == Ask::Delete) end = ok ? "Deleted from " + drive_ : why;
    else if (cancelled) end = "Cancelled. Files that were done before stay";
    else if (!ok) end = why;
    else end = plural(went, "file", "files") + (what == Ask::Put ? " stored on " : " fetched from ") + drive_
             + (failed.isEmpty() ? QString() : QString(", %1 not written").arg(failed.size()));
    bottom_->showOutcome(end.endsWith(':') ? end : end + '.', bad);   // not "S2:."
    for (PlacePanel* p : {from_, to_})
        if (p->listed()) p->tree()->reload();
    if (ok && what != Ask::Delete) {
        // What came of a file is known only now: how large it is, the list says.
        for (Result& r : written)
            for (const FileRow& f : to_->tree()->files())
                if (f.name == r.name) r.size = f.size;
        to_->tree()->setResults(written);
    } else {
        to_->tree()->setResults({});
    }
    showConvertCounts();
    showButtons();
    emit status(end);
}
