// libsharpdx's feature `io` in Qt's types. The requests and answers are those of library.md,
// "Converting files"; the calls block, so they belong on a Jobs thread.
#pragma once

#include <QJsonObject>
#include <QString>
#include <QStringList>

struct sde_io_canceller;

namespace library {

// The settings as text, in place of ~/.sderc: for the tests. Set before any other call.
void useSettings(const QString& text);

// What a call reported on the way: warnings and the assembler's own text.
struct Log {
    QStringList lines;
};

// `sde_io_examine`: what a file is and what can be done with it.
QJsonObject examine(QJsonObject request, const sde_io_canceller* cancel = nullptr, Log* log = nullptr);
// `sde_io_plan`: what a conversion would write.
QJsonObject plan(QJsonObject request, const sde_io_canceller* cancel = nullptr, Log* log = nullptr);
// `sde_io_plan` and `sde_io_run`: from the file as it is now. The answer of the one that
// failed, or of the run.
QJsonObject convert(QJsonObject request, bool replace, const sde_io_canceller* cancel = nullptr, Log* log = nullptr);

// `sde_io_drive`: the files on a drive, and deleting, renaming and creating. Quick: it reads no
// more than one image.
QJsonObject drive(QJsonObject request);

// The text of a message, and the same with a capital first letter.
QString text(const QJsonValue& message);
QString sentence(const QJsonValue& message);

}  // namespace library
