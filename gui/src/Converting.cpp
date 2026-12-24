// The Transfer screen, files to files: from the selection to the preview, and converting.
#include <QDir>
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

QString plural(qsizetype n, const char* one, const char* many) { return QString("%1 %2").arg(n).arg(QLatin1String(n == 1 ? one : many)); }

}  // namespace

void TransferPage::lookConvert() {
    previews_.clear();
    QList<File> files;
    for (const FileRow& r : from_->tree()->chosen()) files.append({shownPath(r.name), r.path, {}});
    channel_->showCarriers({{"here", "This computer", "", "", "Converts the files.", true, true, true, ""}}, true);
    if (files.isEmpty()) {
        files_.clear();
        computers_ = {};
        showConvert();
        return;
    }
    goTip_ = "Looking at the files…";
    showButtons();
    emit status(QString("Looking at %1…").arg(plural(files.size(), "file", "files")));
    const QString drive = problem_.isEmpty() ? to_->tree()->place().address() : QString();
    looking_.start([this, files, chosen = machine_, drive](const Jobs::Task& task) mutable {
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
            computers_ = c;
            showConvert();
        });
    });
}

QString TransferPage::conversion() const {
    const QList<selection::Offer> offers = selection::offers(files_);
    for (const selection::Offer& o : offers)
        if (o.conversion == conversion_) return conversion_;
    return offers.isEmpty() ? QString() : offers.first().conversion;
}

// The conversions, the pocket computer and the addresses of the files examined.
void TransferPage::showConvert() {
    const QString used = conversion();
    QList<ChannelPanel::Form> cards;
    QString what = "—";
    for (const selection::Offer& o : selection::offers(files_)) {
        cards.append({o.conversion, o.title, "", o.about, o.conversion == used, ""});
        if (o.conversion == used) what = o.what;
    }
    QStringList kinds, problems;
    for (const File& f : std::as_const(files_)) {
        if (!kinds.contains(f.kind())) kinds.append(f.kind());
        const QJsonValue why = f.examined["ok"].toBool() ? f.examined["problem"] : f.examined["error"];
        if (why.isObject()) problems.append(brief(library::sentence(why)) + '.');
    }
    if (problems.size() > 2) problems = problems.mid(0, 2) + QStringList("…");
    channel_->showForms(cards, files_.isEmpty()      ? "Select files on the left."
                               : !problems.isEmpty() ? problems.join(' ')
                               : kinds.size() > 1    ? "Different kinds of file: only what fits all of them is offered."
                                                     : "");
    channel_->showWay(files_.isEmpty() ? "—" : kinds.size() == 1 ? kinds.first() : plural(kinds.size(), "kind", "kinds of file"), what);

    // The pocket computer they are converted for.
    QList<std::pair<QString, QString>> entries;
    QStringList names, perFile;
    QString key;
    for (const File& f : std::as_const(files_))
        for (const auto& d : f.devices())
            if (d.key == f.examined["device"].toString()) {
                if (!names.contains(d.name)) names.append(d.name);
                perFile.append(f.name + " → " + d.name);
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

QString TransferPage::convertAddressError() const {
    const selection::Addresses& a = addresses_;
    const Typed t = typed_.value(a.load ? [&] {
        for (const File& f : files_)
            if (f.name == a.name) return f.path;
        return QString();
    }() : QString());
    const QString load = t.load.value_or(a.loadDefault), run = t.run.value_or(a.runDefault);
    const QString bad = selection::addressError(a.load ? load : QString(), a.run ? run : QString());
    if (!bad.isEmpty()) return bad;
    if (a.required && load.trimmed().isEmpty()) return a.name + " has no header: give the load address.";
    return {};
}

void TransferPage::showConvertAddresses() {
    using namespace selection;
    const Addresses& a = addresses_ = selection::addresses(files_, conversion());
    const File* code = nullptr;
    for (const File& f : std::as_const(files_))
        if (f.name == a.name) code = &f;
    const Typed t = code && a.load ? typed_.value(code->path) : Typed();
    const QString load = a.load ? t.load.value_or(a.loadDefault) : a.ownLoad, run = a.run ? t.run.value_or(a.runDefault) : a.ownRun;
    const auto other = [](const QString& now, const QString& own) { return !now.trimmed().isEmpty() && parseAddress(now) != parseAddress(own); };
    const bool moved = a.fromSource && other(load, a.loadDefault);
    const QString error = convertAddressError();
    const QString why = a.why.isEmpty() ? QString() : a.why + '.';
    const QString note = !error.isEmpty()                              ? error
                       : files_.isEmpty()                              ? QString()
                       : moved                                         ? "Changed: the source says &" + a.loadDefault + ". Only the header changes."
                       : a.fromSource && a.run && other(run, a.runDefault)
                           ? "Changed: the source " + (a.runDefault.isEmpty() ? QString("has no run address.") : "says &" + a.runDefault + ".")
                       : a.fromSource                                  ? QString("From the source (.org, .entry). " + why).trimmed()
                       : a.load                                        ? QString("Bytes without a header. " + why).trimmed()
                                                                       : why;
    channel_->showAddresses({load, a.required ? "required, e.g. 40C5" : "", a.load ? "Where the bytes load" : a.why, a.load},
                            {run, a.run ? "optional" : "", a.run ? "Where the program starts" : a.why, a.run}, note, !error.isEmpty() || moved);
    const bool equal = code && code->examined["run_is_load"].toBool();
    channel_->offerRun(moved && a.run && equal && parseAddress(load) && parseAddress(run) == parseAddress(a.runDefault)
                           ? formatAddress(*parseAddress(load)) : QString());
}

void TransferPage::planConvert() {
    if (busy() || way_ != Convert) return;
    ready_ = report_ = false;
    typing_.stop();
    planning_.cancel();
    const selection::Addresses& a = addresses_;
    const QString error = files_.isEmpty() ? QString() : !problem_.isEmpty() ? problem_ : convertAddressError();
    const selection::Choice ch = [&] {
        Typed t;
        for (const File& f : std::as_const(files_))
            if (a.load && f.name == a.name) t = typed_.value(f.path);
        return selection::Choice{conversion(), t.load.value_or(a.loadDefault), t.run.value_or(a.runDefault)};
    }();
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
    for (qsizetype i = 0; i < files_.size(); ++i)
        asked.append({selection::request(files_[i], computers_.wanted[i], ch, a, target, names[i]), {}, {}, names[i], !typed[i].isEmpty()});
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
    const QString used = conversion();
    QString title;
    for (const selection::Offer& o : selection::offers(files_))
        if (o.conversion == used) title = o.title;
    if (!title.isEmpty()) title[0] = title[0].toLower();   // "store as SAVE"
    int refused = 0;
    for (qsizetype i = 0; i < previews_.size(); ++i) {
        Preview& p = previews_[i];
        const File& f = files_[i];
        const QString start = f.name + ": " + f.kind();
        if (!p.answer.value("ok").toBool()) {
            p.refused = true;
            ++refused;
            lines.append(start + " → " + title + ": refused, " + brief(library::text(p.answer.value("error"))));
            for (const QString& l : std::as_const(p.log)) lines.append("    " + brief(l));
            Result r;
            // A file of a subfolder is written without it.
            r.name = p.name.isEmpty() ? QDir::fromNativeSeparators(f.name).section('/', -1) : p.name;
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
            if (p.request.value("copy").toBool()) {
                r.holds = f.kind();
                r.holdsCode = f.examined["kind"]["code"].toString();
            }
            if (p.refused) r.tip = "Not written: " + why + (exists ? ". Turn on “Replace existing files” to replace it, or give another name." : ".");
            if (writes.size() == 1) r.input = f.path;
            names.append(r.name);
            if (!p.refused) claimed.insert(r.name.toCaseFolded(), f.name);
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
            lines.append("    " + f.name + " is renamed to " + QFileInfo(rename["to"].toString()).fileName() + " first");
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
    bottom_->showCommand(accepted.isEmpty() ? QString() : library::command({{"convert", accepted}}),
                         accepted.isEmpty() ? "" : "A plain copy between folders needs no sde.");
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
