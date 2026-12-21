// The Sharp Pocket Interface on a pseudo-terminal, for the tests: it answers what it is asked
// (Specification §6 in Sharp-Data-Exchange-Hardware) and then plays the pocket computer: that prints
// four lines, saves SAVED.BAS and opens D.TXT, which is written only when the disk is taken out.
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

class FakeInterface {
public:
    FakeInterface() {
        far_ = posix_openpt(O_RDWR | O_NOCTTY);
        if (far_ < 0 || grantpt(far_) || unlockpt(far_)) qFatal("no pseudo-terminal");
        port_ = ptsname(far_);
        near_ = ::open(port_.constData(), O_RDWR | O_NOCTTY);   // held, so that it stays open in between
        termios t;
        tcgetattr(near_, &t);
        cfmakeraw(&t);
        tcsetattr(near_, TCSANOW, &t);
        thread_ = std::thread([this] { run(); });
    }
    ~FakeInterface() { unplug(); }
    QString port() const { return QString::fromLatin1(port_); }
    void unplug() {
        if (!thread_.joinable()) return;
        ends_ = true;
        thread_.join();
        ::close(near_);
        ::close(far_);
    }

private:
    void run() {
        QByteArray wire;
        while (!ends_) {
            pollfd p{far_, POLLIN, 0};
            if (poll(&p, 1, 20) <= 0) continue;
            char b[256];
            const auto n = ::read(far_, b, sizeof b);
            for (int i = 0; i < n; ++i)
                if (b[i]) wire.append(b[i]);
                else if (!wire.isEmpty()) take(std::exchange(wire, {}));
        }
    }
    void take(const QByteArray& wire) {
        QByteArray raw;
        for (int at = 0; at < wire.size(); at += quint8(wire[at])) raw += wire.mid(at + 1, quint8(wire[at]) - 1) + '\0';
        const quint8 kind = quint8(raw[0]);
        const QByteArray id = raw.mid(1, 2);
        if (kind == 0x01) return tell(0x81, id, QByteArray("\0\1\0\2\2\1\1\1\2\3\4\5\6\7\x08", 15));
        if (kind == 0x02 && !raw[4]) {
            tell(0x24, QByteArray("\7\0", 2), QByteArray("\5\0\3\0\0\0\x1A", 7));
            tell(0x25, QByteArray("\x08\0", 2), QByteArray("\5\0", 2));
        }
        if (kind == 0x02 || kind == 0x03 || kind == 0x05) tell(kind | 0x80, id, QByteArray(1, '\0'));
        if (kind != 0x03 || std::exchange(played_, true)) return;
        tell(0x40, QByteArray(2, '\0'), QByteArray("\0\0\0\0HI\r\r\xB1\xF1\rEND\r", 15));
        tell(0x23, QByteArray("\1\0", 2), QByteArray("\4\0\0SAVED   BAS\0\0\0\0\0", 19));
        tell(0x24, QByteArray("\2\0", 2), QByteArray("\4\0\0\0\0\00010 CLS\r\n\x1A", 15));
        tell(0x25, QByteArray("\3\0", 2), QByteArray("\4\0", 2));
        tell(0x23, QByteArray("\5\0", 2), QByteArray("\5\0\0D       TXT\1\0\0\0\0", 19));
        tell(0x24, QByteArray("\6\0", 2), QByteArray("\5\0\0\0\0\0001\r\n", 9));
    }
    void tell(int kind, const QByteArray& id, const QByteArray& body) {
        QByteArray raw = QByteArray(1, char(kind)) + id + body;
        quint16 crc = 0xFFFF;
        for (const char c : std::as_const(raw)) {
            crc ^= quint16(quint8(c) << 8);
            for (int i = 0; i < 8; ++i) crc = quint16(crc & 0x8000 ? crc << 1 ^ 0x1021 : crc << 1);
        }
        raw += char(crc & 0xFF);
        raw += char(crc >> 8);
        QByteArray out;
        const QList<QByteArray> blocks = raw.split('\0');   // COBS; all are shorter than 254
        for (const QByteArray& block : blocks) out += char(block.size() + 1) + block;
        out += '\0';
        if (::write(far_, out.constData(), size_t(out.size())) != out.size()) qFatal("the pseudo-terminal is full");
    }

    int far_ = -1, near_ = -1;
    QByteArray port_;
    bool played_ = false;
    std::atomic<bool> ends_{false};
    std::thread thread_;
};
#endif
