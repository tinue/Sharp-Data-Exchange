#include "Links.hpp"

#include <QGuiApplication>
#include <QJsonArray>

#include "Library.hpp"

Links::Links(QObject* parent) : QObject(parent) {
    timer_.setInterval(2500);
    connect(&timer_, &QTimer::timeout, this, [this] {
        if (QGuiApplication::applicationState() == Qt::ApplicationActive && !asking_.busy()) refresh();
    });
    timer_.start();
    refresh();
}

QString Links::nameOf(const QString& link) {
    return link == "serial" ? "Serial cable" : link == "emulator" ? "Calc-U-1600" : link == "audio" ? "Cassette (audio)"
         : link == "interface" ? "Disk drive X:" : link;
}

void Links::refresh() {
    asking_.start([this](const Jobs::Task& task) {
        const QJsonObject a = library::links();
        task.post([this, a] {
            if (a == now_) return;
            now_ = a;
            emit changed();
        });
    });
}

void Links::pause(bool on) {
    if (on) timer_.stop();
    else timer_.start();
}

QJsonObject Links::computer(const QString& key) const {
    const QJsonArray all = now_["computers"].toArray();
    for (const QJsonValue& c : all)
        if (c["key"] == key) return c.toObject();
    return {};
}
