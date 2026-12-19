#include "Library.hpp"

#include <QJsonDocument>
#include <QJsonValue>
#include <sharpdx.h>

namespace library {

namespace {

QString settings;
bool ownSettings = false;

QByteArray json(const QJsonObject& o) { return QJsonDocument(o).toJson(QJsonDocument::Compact); }

QByteArray request(QJsonObject r) {
    if (ownSettings) r["settings"] = settings;
    return json(r);
}

QJsonObject take(char* answer) {
    const QJsonObject o = QJsonDocument::fromJson(answer).object();
    sde_io_free(answer);
    return o;
}

void onEvent(void* ctx, const char* event) {
    auto* log = static_cast<Log*>(ctx);
    const QJsonObject e = QJsonDocument::fromJson(event).object();
    const QString name = e["event"].toString();
    if (name == "diagnostics") {
        log->lines += e["text"].toString().trimmed().split('\n');
    } else if (name == "warning") {
        log->lines += sentence(e["message"]);
    }
}

sde_io_event_fn handler(Log* log) { return log ? &onEvent : nullptr; }

}  // namespace

void useSettings(const QString& text) {
    settings = text;
    ownSettings = true;
}

QJsonObject examine(QJsonObject r, const sde_io_canceller* cancel, Log* log) {
    return take(sde_io_examine(request(std::move(r)).constData(), handler(log), log, cancel));
}

QJsonObject plan(QJsonObject r, const sde_io_canceller* cancel, Log* log) {
    sde_io_conversion* p = nullptr;
    const QJsonObject a = take(sde_io_plan(request(std::move(r)).constData(), handler(log), log, cancel, &p));
    sde_io_plan_free(p);
    return a;
}

QJsonObject convert(QJsonObject r, bool replace, const sde_io_canceller* cancel, Log* log) {
    sde_io_conversion* p = nullptr;
    const QJsonObject a = take(sde_io_plan(request(std::move(r)).constData(), handler(log), log, cancel, &p));
    if (!p) return a;
    return take(sde_io_run(p, replace, handler(log), log, cancel));
}

QJsonObject drive(QJsonObject r) { return take(sde_io_drive(request(std::move(r)).constData())); }

QString text(const QJsonValue& message) {
    if (!message.isObject()) return {};
    char* t = sde_message_text(json(message.toObject()).constData());
    const QString s = QString::fromUtf8(t);
    sde_io_free(t);
    return s;
}

QString sentence(const QJsonValue& message) {
    QString s = text(message);
    if (!s.isEmpty()) s[0] = s[0].toUpper();
    return s;
}

}  // namespace library
