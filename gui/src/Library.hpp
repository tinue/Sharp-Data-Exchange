// libsharpdx's feature `io` in Qt's types. The requests and answers are those of library.md,
// "Converting files" and "Put and Get"; the calls block, so they belong on a Jobs thread.
#pragma once

#include <QElapsedTimer>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <functional>

struct sde_io_canceller;

namespace library {

// Progress as often as the eye can follow, and the end of it always.
class Pace {
public:
    bool due(const QJsonObject& event) {
        if (last_.isValid() && last_.elapsed() < 50 && event["done"] != event["total"]) return false;
        last_.start();
        return true;
    }

private:
    QElapsedTimer last_;
};

// The settings as text, in place of ~/.sderc: for the tests. Set before any other call.
void useSettings(const QString& text);
// The ports and audio devices as given, in place of those plugged in: for the tests.
void pretendConnected(const QJsonObject& connected);

// What a call reported on the way: warnings and the assembler's own text.
struct Log {
    QStringList lines;
};

// `sde_io_examine`: what a file is and what can be done with it.
QJsonObject examine(QJsonObject request, const sde_io_canceller* cancel = nullptr, Log* log = nullptr);
// `sde_io_plan`: what a conversion would write.
QJsonObject plan(QJsonObject request, const sde_io_canceller* cancel = nullptr, Log* log = nullptr);
struct Done {
    QJsonObject plan, run;   // `run` is empty if the plan failed, or wasn't run
    const QJsonObject& answer() const { return run.isEmpty() ? plan : run; }   // of the last step
};
// `sde_io_plan` and `sde_io_run`: from the file as it is now.
Done convert(QJsonObject request, bool replace, const sde_io_canceller* cancel = nullptr, Log* log = nullptr);

// `sde_io_drive`: the files on a drive, and deleting, renaming and creating. Quick: it reads no
// more than one image.
QJsonObject drive(QJsonObject request);

// `sde_io_links`: the ports, emulator sockets and audio devices that are there; with the text of
// settings that are not stored yet.
QJsonObject links();
QJsonObject links(const QString& settings);

// `sde_io_settings`: the settings as they would be with `changes` (a key and its value, or null to
// remove it), and storing them.
QJsonObject trySettings(const QJsonObject& changes);
QJsonObject storeSettings(const QJsonObject& changes);

// `sde_io_pairs`: from where to where files can go, and why not. `sde_io_command`: the command of
// `sde` that does the same. Both only calculate.
QJsonObject pairs(const QJsonObject& request);
QString command(QJsonObject request);

// Gets each event of a transfer, on the thread of the call.
using Events = std::function<void(const QJsonObject& event)>;
// `sde_io_transfer_plan`, and unless `planOnly` `sde_io_transfer_run`: one Put or Get. The
// events of planning go to `planning`, those of the transfer to `running`.
Done transfer(QJsonObject request, bool planOnly, const sde_io_canceller* cancel, const Events& planning,
                  const Events& running = {});

// `sde_io_serve`: gives the pocket computer the drive X: until cancelled; then it still writes the
// open files, and answers.
QJsonObject serve(QJsonObject request, const sde_io_canceller* cancel, const Events& events);

// `sde_io_pocket`: files on the drives of a PC-1600, through the manager running there. After a cancel it
// still finishes the file, and answers.
QJsonObject pocket(QJsonObject request, const sde_io_canceller* cancel, const Events& events);

// `sde_io_sound_check`: a tone on {"output": name}, the level of {"input": name} until cancelled.
QJsonObject soundCheck(const QJsonObject& device, const sde_io_canceller* cancel, const Events& events);

// The text of a message, and the same with a capital first letter.
QString text(const QJsonValue& message);
QString sentence(const QJsonValue& message);
// What an event says: the assembler's own lines, or its message.
QStringList lines(const QJsonObject& event);
QStringList strings(const QJsonValue& list);
// The one of `list` with this value.
QJsonValue entry(const QJsonValue& list, const char* key, const QString& value);
// Why an examined file can't be used, or only in part; null if there is nothing to say.
QJsonValue problem(const QJsonObject& examined);

}  // namespace library
