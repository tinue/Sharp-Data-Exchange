#include "Library.hpp"

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonValue>
#include <sharpdx.h>

namespace library {

namespace {

QString settings;
bool ownSettings = false;
QJsonObject connected;
bool ownConnected = false;

QByteArray json(const QJsonObject& o) { return QJsonDocument(o).toJson(QJsonDocument::Compact); }

QJsonObject settled(QJsonObject r) {
    if (ownSettings) r["settings"] = settings;
    return r;
}

QByteArray request(QJsonObject r) { return json(settled(std::move(r))); }

QByteArray linkRequest(QJsonObject r) {
    if (ownConnected) r["connected"] = connected;
    return request(std::move(r));
}

void forward(void* ctx, const char* event) {
    if (const auto& f = *static_cast<const Events*>(ctx)) f(QJsonDocument::fromJson(event).object());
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
    if (name == "diagnostics" || name == "warning") log->lines += lines(e);
}

sde_io_event_fn handler(Log* log) { return log ? &onEvent : nullptr; }

}  // namespace

void useSettings(const QString& text) {
    settings = text;
    ownSettings = true;
}

void pretendConnected(const QJsonObject& c) {
    connected = c;
    ownConnected = true;
}

QJsonObject links() { return take(sde_io_links(linkRequest({}).constData())); }

QJsonObject links(const QString& text) {
    QJsonObject r{{"settings", text}};
    if (ownConnected) r["connected"] = connected;
    return take(sde_io_links(json(r).constData()));
}

QJsonObject trySettings(const QJsonObject& changes) {
    return take(sde_io_settings(request({{"changes", changes}, {"dry_run", true}}).constData()));
}

QJsonObject storeSettings(const QJsonObject& changes) {
    const QJsonObject a = take(sde_io_settings(request({{"changes", changes}}).constData()));
    if (ownSettings && a["ok"].toBool()) settings = a["text"].toString();
    return a;
}

QJsonObject pairs(const QJsonObject& r) { return take(sde_io_pairs(json(r).constData())); }

QString command(QJsonObject r) {
    if (r.contains("pocket")) r["pocket"] = settled(r["pocket"].toObject());
    return take(sde_io_command(json(r).constData()))["command"].toString();
}

QJsonObject soundCheck(const QJsonObject& device, const sde_io_canceller* cancel, const Events& events) {
    return take(sde_io_sound_check(json(device).constData(), &forward, const_cast<Events*>(&events), cancel));
}

QJsonObject serve(QJsonObject r, const sde_io_canceller* cancel, const Events& events) {
    return take(sde_io_serve(linkRequest(std::move(r)).constData(), &forward, const_cast<Events*>(&events), cancel));
}

QJsonObject pocket(QJsonObject r, const sde_io_canceller* cancel, const Events& events) {
    return take(sde_io_pocket(linkRequest(std::move(r)).constData(), &forward, const_cast<Events*>(&events), cancel));
}

Done transfer(QJsonObject r, bool planOnly, const sde_io_canceller* cancel, const Events& planning, const Events& running) {
    Done t;
    sde_io_transfer* p = nullptr;
    t.plan = take(sde_io_transfer_plan(linkRequest(std::move(r)).constData(), &forward, const_cast<Events*>(&planning), cancel, &p));
    if (p && !planOnly) t.run = take(sde_io_transfer_run(p, &forward, const_cast<Events*>(&running), cancel));
    else sde_io_transfer_free(p);
    return t;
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

Done convert(QJsonObject r, bool replace, const sde_io_canceller* cancel, Log* log) {
    sde_io_conversion* p = nullptr;
    const QJsonObject a = take(sde_io_plan(request(std::move(r)).constData(), handler(log), log, cancel, &p));
    if (!p) return {a, {}};
    return {a, take(sde_io_run(p, replace, handler(log), log, cancel))};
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

QStringList lines(const QJsonObject& e) {
    if (e["event"] == "diagnostics") return e["text"].toString().trimmed().split('\n');
    return e.contains("message") ? QStringList(sentence(e["message"])) : QStringList();
}

QStringList strings(const QJsonValue& list) { return list.toVariant().toStringList(); }

QJsonValue entry(const QJsonValue& list, const char* key, const QString& value) {
    for (const QJsonValue& v : list.toArray())
        if (v[QLatin1String(key)] == value) return v;
    return {};
}

QJsonValue problem(const QJsonObject& examined) { return examined[QLatin1String(examined["ok"].toBool() ? "problem" : "error")]; }

}  // namespace library
