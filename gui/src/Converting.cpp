// The Transfer screen, files to files: from the selection to the preview, and converting.
#include <QFileInfo>
#include <QMessageBox>

#include "Library.hpp"
#include "TransferPage.hpp"

using selection::File;

namespace {

// A row of the target from what a plan says it writes.
Result resultOf(const QJsonValue& write, FileRow::State state) {
    Result r;
    r.name = write["name"].toString();
    r.holds = library::sentence(write["what"]);
    r.holdsCode = write["what"]["code"].toString();
    r.size = qint64(write["size"].toDouble());
    r.state = state;
    return r;
}

}  // namespace

void TransferPage::lookConvert() {
    previews_.clear();
    QList<File> files;
    for (const FileRow& r : from_->tree()->chosen()) files.append({r.name, r.path, {}});
    if (!managed_.isEmpty()) {
        showCarriers();
        showDrives();
    } else {
        channel_->showCarriers({{"here", "This computer", "Converts the files", "", true, true, true, ""}});
        channel_->showDrive(false, false, false, {}, {});
    }
    if (files.isEmpty()) {
        files_.clear();
        offers_.clear();
        computers_ = {};
        showConvert();
        return;
    }
    goTip_ = "Looking at the files…";
    showButtons();
    emit status(QString("Looking at %1…").arg(plural(files.size(), "file", "files")));
    const QString drive = problem_.isEmpty() ? to_->tree()->place().address() : QString();
    looking_.start([this, files, chosen = managed_.isEmpty() ? machine_ : managed_, drive](const Jobs::Task& task) mutable {
        const auto examine = [&](File& f, const QString& device) {
            QJsonObject r{{"input", f.path}};
            if (!drive.isEmpty()) r["drive"] = drive;
            if (!device.isEmpty()) r["device"] = device;
            library::Log log;
            f.examined = library::examine(r, task.canceller(), &log);
            f.examined.insert("log", QJsonArray::fromStringList(log.lines));
        };
        for (File& f : files) {
            if (task.cancelled()) return;
            examine(f, {});
        }
        // Where several computers fit, what can be done depends on the one that is taken.
        const selection::Computers c = selection::computers(files, chosen, !drive.isEmpty());
        for (qsizetype i = 0; i < files.size(); ++i) {
            if (task.cancelled()) return;
            if (!c.wanted[i].isEmpty() && files[i].examined["device"].toString() != c.wanted[i]) examine(files[i], c.wanted[i]);
        }
        task.post([this, files, c] {
            files_ = files;
            offers_ = selection::offers(files);
            computers_ = c;
            showConvert();
        });
    });
}

selection::Offer TransferPage::offer() const {
    for (const selection::Offer& o : offers_)
        if (o.conversion == conversion_) return o;
    return offers_.value(0);
}

QString TransferPage::conversion() const { return offer().conversion; }

// The conversions, the pocket computer and the addresses of the files examined.
void TransferPage::showConvert() {
    const selection::Offer used = offer();
    QList<ChannelPanel::Form> cards;
    for (const selection::Offer& o : std::as_const(offers_)) cards.append({o.conversion, o.title, "", o.about, o.conversion == used.conversion, ""});
    QStringList kinds, problems;
    for (const File& f : std::as_const(files_)) {
        if (!kinds.contains(f.kind())) kinds.append(f.kind());
        const QJsonValue why = library::problem(f.examined);
        if (why.isObject()) problems.append(brief(library::sentence(why)) + '.');
    }
    if (problems.size() > 2) problems = problems.mid(0, 2) + QStringList("…");
    channel_->showForms(cards, files_.isEmpty()      ? "Select files on the left."
                               : !problems.isEmpty() ? problems.join(' ')
                               : kinds.size() > 1    ? "Different kinds of file: only what fits all of them is offered."
                                                     : "");
    channel_->showWay(files_.isEmpty() ? "—" : kinds.size() == 1 ? kinds.first() : plural(kinds.size(), "kind", "kinds of file"), offers_.isEmpty() ? "—" : used.what);

    if (!managed_.isEmpty()) {   // the one with the drive
        showConvertAddresses();
        planConvert();
        tabs_.start();
        return;
    }
    // The pocket computer they are converted for.
    QList<std::pair<QString, QString>> entries;
    QStringList names, perFile;
    QString key;
    for (const File& f : std::as_const(files_))
        for (const auto& d : f.devices())
            if (d.key == f.examined["device"].toString()) {
                if (!names.contains(d.name)) names.append(d.name);
                perFile.append(f.shown() + " → " + d.name);
                key = d.key;
            }
    if (computers_.canChoose())
        for (const auto& d : std::as_const(computers_.choice)) entries.append({d.name, d.key});
    else entries.append({names.isEmpty() ? "—" : names.join(", "), key});
    channel_->showSetting("For", entries, key, computers_.canChoose(),
                          computers_.canChoose() ? "The files fit several pocket computers"
                          : files_.isEmpty()     ? "Select files on the left"
                          : names.isEmpty()      ? "No pocket computer was found, and none is needed to copy it"
                                                 : "Fixed by the files: " + perFile.join(", "));
    channel_->showFlow(false, false, false, {});
    showConvertAddresses();
    planConvert();
    tabs_.start();
}

selection::Choice TransferPage::convertChoice() const {
    const selection::Addresses& a = addresses_;
    const Typed t = a.load ? typed_.value(a.path) : Typed();
    return {conversion(), t.load.value_or(a.loadDefault), t.run.value_or(a.runDefault)};
}

QString TransferPage::convertAddressError() const {
    const selection::Addresses& a = addresses_;
    const auto [used, load, run] = convertChoice();
    const QString bad = selection::addressError(a.load ? load : QString(), a.run ? run : QString());
    if (!bad.isEmpty()) return bad;
    if (a.required && load.trimmed().isEmpty()) return a.name + " has no header: give the load address.";
    return {};
}

void TransferPage::showConvertAddresses() {
    using namespace selection;
    const Addresses& a = addresses_ = selection::addresses(files_, conversion());
    const Choice given = convertChoice();
    const QString load = a.load ? given.load : a.ownLoad, run = a.run ? given.run : a.ownRun;
    const bool moved = a.fromSource && isOther(load, a.loadDefault);
    const QString error = convertAddressError();
    const QString why = a.why.isEmpty() ? QString() : a.why + '.';
    const QString note = !error.isEmpty()                              ? error
                       : files_.isEmpty()                              ? QString()
                       : moved                                         ? "Changed: the source says &" + a.loadDefault + ". Only the header changes."
                       : a.fromSource && a.run && isOther(run, a.runDefault)
                           ? "Changed: the source " + (a.runDefault.isEmpty() ? QString("has no run address.") : "says &" + a.runDefault + ".")
                       : a.fromSource                                  ? QString("From the source (.org, .entry). " + why).trimmed()
                       : a.load                                        ? QString("Bytes without a header. " + why).trimmed()
                                                                       : why;
    channel_->showAddresses({load, a.required ? "required, e.g. 40C5" : "", a.load ? "Where the bytes load" : a.why, a.load},
                            {run, a.run ? "optional" : "", a.run ? "Where the program starts" : a.why, a.run}, note, !error.isEmpty() || moved);
    channel_->offerRun(moved && a.run && a.runIsLoad ? runToOffer(load, run, a.runDefault) : QString());
}

void TransferPage::planConvert() {
    if (busy() || way_ != Convert) return;
    ready_ = report_ = false;
    typing_.stop();
    planning_.cancel();
    const selection::Addresses& a = addresses_;
    const QString error = files_.isEmpty() ? QString() : !problem_.isEmpty() ? problem_ : convertAddressError();
    const selection::Choice ch = convertChoice();
    const Place& target = to_->tree()->place();
    if (files_.isEmpty() || ch.conversion.isEmpty() || !error.isEmpty() || target.isNull()) {
        showPreview({});
        goTip_ = files_.isEmpty()        ? "Select files on the left"
               : !problem_.isEmpty()     ? problem_
               : !error.isEmpty()        ? a.required ? QString("Give the load address first") : error
                                         : "Nothing can be done with these files together";
        if (!error.isEmpty()) bottom_->showOutcome(error + (error.endsWith('.') ? "" : "."), true);
        showButtons();
        return;
    }
    QStringList typed;
    for (const File& f : std::as_const(files_)) typed.append(names_.value(nameKey(f.path)));
    const QStringList names = selection::names(files_, ch.conversion, typed, target);
    QList<Preview> asked;
    for (qsizetype i = 0; i < files_.size(); ++i) {
        QJsonObject r = selection::request(files_[i], computers_.wanted[i], ch, a, target, names[i]);
        if (onDrive()) r["listing"] = library::entry(drives_, "drive", drive_);
        asked.append({r, {}, {}, names[i], !typed[i].isEmpty()});
    }
    goTip_ = "Looking at the files…";
    showButtons();
    planning_.start([this, asked](const Jobs::Task& task) {
        QList<Preview> previews;
        for (Preview p : asked) {
            if (task.cancelled()) return;
            library::Log log;
            p.answer = library::plan(p.request, task.canceller(), &log);
            p.log = log.lines;
            previews.append(p);
        }
        task.post([this, previews] { showPreview(previews); });
    });
}

// Why a file can't be written as the others will be; empty if it can.
TransferPage::Conflict TransferPage::conflict(const QJsonArray& writes, const QHash<QString, QString>& claimed, bool full) const {
    for (const QJsonValue& w : writes) {
        const QString name = w["name"].toString();
        // File names differ by more than case, as macOS and Windows want it.
        if (const QString by = claimed.value(name.toCaseFolded()); !by.isEmpty()) return {by + " already makes " + name};
        if (w["replaces"].toBool() && !channel_->replacing()) return {name + " exists", true};
    }
    // Each file alone fits on the side: all of them together may not.
    return {full ? "no space left on the disk" : QString()};
}

void TransferPage::showPreview(const QList<Preview>& previews) {
    previews_ = previews;
    FileTree* target = to_->tree();
    QList<Result> results;
    QStringList lines;
    QJsonArray accepted;
    qint64 free = target->freeBytes();
    QHash<QString, QString> claimed;   // a file to write, and which input makes it
    QString title = offer().title;
    if (!title.isEmpty()) title[0] = title[0].toLower();   // "store as SAVE"
    int refused = 0;
    const bool fetches = onDrive() && deviceSide() == from_;
    for (qsizetype i = 0; i < previews_.size(); ++i) {
        Preview& p = previews_[i];
        const File& f = files_[i];
        const QString start = f.shown() + ": " + f.kind();
        if (!p.answer.value("ok").toBool()) {
            p.refused = true;
            ++refused;
            lines.append(start + " → " + title + ": refused, " + brief(library::text(p.answer.value("error"))));
            for (const QString& l : std::as_const(p.log)) lines.append("    " + brief(l));
            Result r;
            // A file of a subfolder is written without it.
            r.name = p.name.isEmpty() ? f.name.section('/', -1) : p.name;
            r.input = f.path;
            r.holds = f.kind();
            r.holdsCode = f.examined["kind"]["code"].toString();
            r.state = FileRow::Refused;
            r.tip = "Not written: " + brief(library::text(p.answer.value("error"))) + '.';
            // A file there of the same name is not this one.
            if (target->place().drive() || p.typed) results.append(r);
            continue;
        }
        const QJsonArray writes = p.answer.value("writes").toArray();
        const bool replaces = std::any_of(writes.begin(), writes.end(), [](const QJsonValue& w) { return w["replaces"].toBool(); });
        const qint64 takes = qint64(p.answer.value("takes").toDouble());
        const auto [why, exists] = conflict(writes, claimed, free >= 0 && takes > free);
        p.refused = !why.isEmpty();
        refused += p.refused;
        QStringList names;
        for (const QJsonValue& w : writes) {
            Result r = resultOf(w, p.refused ? FileRow::Refused : w["replaces"].toBool() ? FileRow::Replaces : FileRow::New);
            // What is in a file on the PC-1600 is not known yet.
            if (p.request.value("copy").toBool() && !fetches) {
                r.holds = f.kind();
                r.holdsCode = f.examined["kind"]["code"].toString();
            }
            if (p.refused) r.tip = "Not written: " + why + (exists ? ". Turn on “Replace existing files” to replace it, or give another name." : ".");
            if (writes.size() == 1) r.input = f.path;
            names.append(r.name);
            if (!p.refused) claimed.insert(r.name.toCaseFolded(), f.shown());
            results.append(r);
        }
        QString line = start;
        if (p.answer.value("device_why").isObject()) line += " → " + library::text(p.answer.value("device_why"));
        else if (f.examined["device_why"].isObject() && !p.request.value("copy").toBool()) line += " → " + library::text(f.examined["device_why"]);
        line += " → " + title + " → " + names.join(", ");
        if (!p.name.isEmpty() && !p.typed) line += " (proposed; click the pencil to change)";
        if (p.refused) line += ": refused, " + why;
        lines.append(line);
        if (const QJsonObject rename = p.answer.value("rename").toObject(); !rename.isEmpty())
            lines.append("    " + f.shown() + " is renamed to " + QFileInfo(rename["to"].toString()).fileName() + " first");
        if (p.answer.value("incomplete").isObject()) lines.append("    then stops: " + brief(library::text(p.answer.value("incomplete"))));
        for (const QString& l : std::as_const(p.log)) lines.append("    " + brief(l));
        if (p.refused) continue;
        QJsonObject r = p.request;
        if (replaces) r["replaces"] = true;
        accepted.append(r);
        if (free >= 0) free -= takes;
    }
    // Why the conversion one expects is not offered: an assembly source's mistakes.
    for (const File& f : std::as_const(files_)) {
        if (!f.examined["problem"].isObject()) continue;
        const QJsonArray log = f.examined["log"].toArray();
        for (const QJsonValue& l : log) lines.append("    " + brief(l.toString()));
    }
    if (files_.isEmpty()) lines.append("Nothing selected: select files on the left.");
    bottom_->showPaper(false);
    bottom_->setLines(lines);
    QJsonObject same{{"convert", accepted}};
    if (onDrive()) same["pocket"] = reach();
    bottom_->showCommand(accepted.isEmpty() ? QString() : library::command(same),
                         accepted.isEmpty() ? "" : fetches ? "sde has no single command from " + drive_ + " onto another drive."
                                                           : "A plain copy between folders needs no sde.");
    const qsizetype all = previews_.size();
    ready_ = all > refused;
    goTip_ = files_.isEmpty() ? "Select files on the left" : "Every file would be refused";
    bottom_->showProgress(ready_ ? "Ready" : files_.isEmpty() ? "Nothing selected" : "Not ready", {}, 0);
    bottom_->showOutcome(refused ? QString("%1 of %2 would be refused: see the right.").arg(refused).arg(all) : QString(), refused);
    target->setResults(results);
    showConvertCounts();
    showButtons();
    emit status(files_.isEmpty() ? QString("Ready") : QString("%1 selected · %2 → %3").arg(files_.size()).arg(title, target->place().shown()));
}

void TransferPage::showConvertCounts() {
    const FileTree* t = to_->tree();
    int fresh = 0, replaced = 0, refused = 0;
    for (const Preview& p : std::as_const(previews_)) {
        if (p.refused) ++refused;
        else
            for (const QJsonValue& w : p.answer.value("writes").toArray()) ++(w["replaces"].toBool() ? replaced : fresh);
    }
    QStringList parts;
    if (fresh + replaced) parts.append(QString("%1 to write").arg(fresh + replaced));
    if (fresh) parts.append(QString("%1 new").arg(fresh));
    if (replaced) parts.append(QString("%1 replaced").arg(replaced));
    if (refused) parts.append(QString("%1 refused").arg(refused));
    to_->setNote(parts.isEmpty() ? plural(t->fileCount(), "file", "files") : parts.join(" · "));
    if (!t->trouble().isEmpty()) to_->setFoot(t->trouble() + '.', true);
    else if (!t->place().pocket.isEmpty()) to_->setFoot(FileTree::sizeText(t->freeBytes()) + " free on " + t->place().pocket, false);
    else if (t->place().floppy())
        to_->setFoot("Eject the disk in the emulator first. " + (t->freeBytes() >= 0 ? FileTree::sizeText(t->freeBytes()) + " free." : QString()), false);
    else if (const int n = t->unreadable())
        to_->setFoot(plural(n, "file there has a name", "files there have names") + " that is not 8.3: the pocket computer can’t see " + (n == 1 ? "it." : "them."), true);
    else if (t->place().host) to_->setFoot("Stored as the pocket computer saves them, for its host drive.", false);
    else to_->setFoot({}, false);
}

// ── Converting ────────────────────────────────────────────────────────────

void TransferPage::convert() {
    QList<QJsonObject> requests;
    for (const Preview& p : std::as_const(previews_))
        if (!p.refused) requests.append(p.request);
    if (requests.isEmpty()) return;
    state_ = Running;
    ready_ = false;
    const bool replace = channel_->replacing();
    const int refused = int(previews_.size() - requests.size());
    running_.start([this, requests, replace, refused](const Jobs::Task& task) {
        struct Outcome {
            library::Done done;
            QStringList log;
        };
        QList<Outcome> outcomes;
        for (const QJsonObject& r : requests) {
            if (task.cancelled()) return;
            library::Log log;
            const library::Done done = library::convert(r, replace, task.canceller(), &log);
            outcomes.append({done, log.lines});
            const auto n = outcomes.size(), all = requests.size();
            task.post([this, n, all] { bottom_->showProgress("Converting", QString("%1 / %2").arg(n).arg(all), int(1000 * n / all)); });
        }
        task.post([this, outcomes, refused] {
            QStringList lines;
            QList<Result> written;
            QString space;   // each file says how much is left: the last one counts
            int failed = 0;
            for (const Outcome& o : outcomes) {
                const QJsonObject& answer = o.done.answer();
                const bool ok = answer.value("ok").toBool();
                if (ok)
                    for (const QJsonValue& m : answer.value("report").toArray())
                        (m["code"].toString() == "drive.free" ? space : lines.emplace_back()) = brief(library::text(m));
                else {
                    lines.append("Failed: " + brief(library::text(answer.value("error"))));
                    ++failed;
                }
                for (const QString& l : o.log) lines.append("    " + brief(l));
                if (!ok) continue;
                for (const QJsonValue& w : o.done.plan.value("writes").toArray()) written.append(resultOf(w, FileRow::Written));
            }
            if (!space.isEmpty()) lines.append(space);
            // The report stays until something is selected or chosen: no preview over it.
            state_ = failed ? Failed : Done;
            report_ = true;
            previews_.clear();
            goTip_ = "This is done: select or change something";
            bottom_->setLines(lines);
            bottom_->showProgress(failed ? "Failed" : "Done", {}, 1000, failed ? Meter::Bad : Meter::Good);
            QString end = QString("%1 converted").arg(outcomes.size() - failed);
            if (failed) end += QString(", %1 failed").arg(failed);
            if (refused) end += QString(", %1 refused").arg(refused);
            bottom_->showOutcome(end + '.', failed);
            to_->tree()->setResults(written);
            showButtons();
            to_->tree()->reload();
            from_->tree()->reload();
            emit status(failed ? plural(failed, "file", "files") + " failed"
                               : plural(written.size(), "file", "files") + " written to " + to_->tree()->place().shown());
        });
    });
    bottom_->showOutcome({});
    bottom_->showProgress("Converting", {}, 0);
    showButtons();
    emit status("Converting…");
}

// ── Names in the target ───────────────────────────────────────────────────

// A name fits one conversion: a listing's is none for a recording.
QString TransferPage::nameKey(const QString& input) const {
    return input + '\n' + conversion() + (to_->tree()->place().drive() ? "\ndrive" : "");
}

void TransferPage::nameEdited(const FileRow& row, const QString& name) {
    // Empty: the usual or proposed name again.
    const QString key = nameKey(row.input);
    if (name.isEmpty()) names_.remove(key);
    else if (name == row.name) return;
    else if (name.contains('/') || name.contains('\\') || name.contains(':')) {
        QMessageBox::warning(this, "Name", "A file name has no slashes and no colon.");
        return;
    } else names_.insert(key, name);
    planConvert();
}
