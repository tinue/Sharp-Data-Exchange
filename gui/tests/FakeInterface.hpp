// The Sharp Pocket Interface, for the tests: it answers what it is asked (Specification §6 in
// Sharp-Data-Exchange-Hardware) and then plays the pocket computer: that prints four lines, saves
// SAVED.BAS and opens D.TXT, which is written only when the disk is taken out.
#pragma once

#include "FakeDevice.hpp"
#ifdef Q_OS_UNIX

class FakeInterface : public FakeDevice {
public:
    FakeInterface() { plug(); }
    ~FakeInterface() override { unplug(); }

private:
    void took(quint8 kind, const QByteArray& id, const QByteArray& body) override {
        if (kind == 0x01) return tell(0x81, id, QByteArray("\0\1\0\2\2\1\1\1\2\3\4\5\6\7\x08", 15));
        if (kind == 0x02 && !body[1]) {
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
    bool played_ = false;
};
#endif
