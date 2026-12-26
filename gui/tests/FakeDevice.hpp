// A device on a pseudo-terminal, for the tests: frames as the Sharp Pocket Interface and the SDE Manager
// send them (crates/sharpdx-io/src/frame.rs), on a thread of its own.
#pragma once

#include <QtGlobal>
#ifdef Q_OS_UNIX
#include <QByteArray>
#include <QString>
#include <atomic>
#include <fcntl.h>
#include <poll.h>
#include <stdlib.h>
#include <termios.h>
#include <thread>
#include <unistd.h>

class FakeDevice {
public:
    FakeDevice() {
        far_ = posix_openpt(O_RDWR | O_NOCTTY);
        if (far_ < 0 || grantpt(far_) || unlockpt(far_)) qFatal("no pseudo-terminal");
        port_ = ptsname(far_);
        near_ = ::open(port_.constData(), O_RDWR | O_NOCTTY);   // held, so that it stays open in between
        termios t;
        tcgetattr(near_, &t);
        cfmakeraw(&t);
        tcsetattr(near_, TCSANOW, &t);
    }
    virtual ~FakeDevice() = default;   // each calls unplug() before its own members go
    QString port() const { return QString::fromLatin1(port_); }
    void unplug() {
        if (!thread_.joinable()) return;
        ends_ = true;
        thread_.join();
        ::close(near_);
        ::close(far_);
    }

protected:
    void plug() { thread_ = std::thread([this] { run(); }); }
    virtual void took(quint8 kind, const QByteArray& id, const QByteArray& body) = 0;
    virtual void raw(const QByteArray&) {}   // bytes while frames() is off
    virtual bool frames() const { return true; }
    virtual void idle() {}                   // about every 20 ms without a byte

    void tell(int kind, const QByteArray& id, const QByteArray& body) {
        QByteArray raw = QByteArray(1, char(kind)) + id + body;
        const quint16 c = crc(raw);
        raw += char(c & 0xFF);
        raw += char(c >> 8);
        QByteArray out(1, '\0');   // COBS
        qsizetype code = 0;        // where the length of the block goes
        for (qsizetype i = 0; i < raw.size(); ++i) {
            if (raw[i]) out += raw[i];
            if (!raw[i] || (out.size() - code == 255 && i + 1 < raw.size())) {
                out[code] = char(out.size() - code);
                code = out.size();
                out += '\0';
            }
        }
        out[code] = char(out.size() - code);
        out += '\0';
        if (::write(far_, out.constData(), size_t(out.size())) != out.size()) qFatal("the pseudo-terminal is full");
    }

private:
    static quint16 crc(const QByteArray& raw) {
        quint16 crc = 0xFFFF;
        for (const char c : raw) {
            crc ^= quint16(quint8(c) << 8);
            for (int i = 0; i < 8; ++i) crc = quint16(crc & 0x8000 ? crc << 1 ^ 0x1021 : crc << 1);
        }
        return crc;
    }
    void run() {
        QByteArray wire;
        while (!ends_) {
            pollfd p{far_, POLLIN, 0};
            if (poll(&p, 1, 20) <= 0) {
                idle();
                continue;
            }
            char b[256];
            const auto n = ::read(far_, b, sizeof b);
            if (n > 0 && !frames()) {
                raw(QByteArray(b, n));
                continue;
            }
            for (int i = 0; i < n; ++i)
                if (b[i]) wire.append(b[i]);
                else if (!wire.isEmpty()) take(std::exchange(wire, {}));
        }
    }
    void take(const QByteArray& wire) {
        QByteArray raw;
        for (qsizetype at = 0; at < wire.size(); at += quint8(wire[at])) {
            raw += wire.mid(at + 1, quint8(wire[at]) - 1);
            if (quint8(wire[at]) != 255 && at + quint8(wire[at]) < wire.size()) raw += '\0';
        }
        // What is left of an interrupted frame is none.
        if (raw.size() < 5 || crc(raw.chopped(2)) != quint16(quint8(raw[raw.size() - 2]) | quint8(raw.back()) << 8)) return;
        took(quint8(raw[0]), raw.mid(1, 2), raw.sliced(3).chopped(2));
    }

    int far_ = -1, near_ = -1;
    QByteArray port_;
    std::atomic<bool> ends_{false};
    std::thread thread_;
};
#endif
