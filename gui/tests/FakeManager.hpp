// A PC-1600 with the SDE Manager, for the tests (docs/formats.md, §8). Until the manager runs it is a
// PC-1600 at BLOAD "COM1:": what arrives starts it. It has S2: and Y:, and no disk in X:.
#pragma once

#include "FakeDevice.hpp"
#ifdef Q_OS_UNIX
#include <QElapsedTimer>
#include <QMap>
#include <QThread>
#include <mutex>

class FakeManager : public FakeDevice {
public:
    using Files = QMap<QByteArray, QByteArray>;   // "A       BAS" and what is in it
    explicit FakeManager(bool running) : runs_(running) {
        disks_ = {{"S2", {}}, {"Y", {}}};
        quiet_.start();
        plug();
    }
    ~FakeManager() override { unplug(); }

    static QByteArray plain(const QByteArray& name) {
        const auto dot = name.indexOf('.');
        return name.left(dot).leftJustified(8) + name.mid(dot + 1).leftJustified(3);
    }
    void put(const QByteArray& drive, const QByteArray& name, const QByteArray& data) {
        const std::lock_guard l(lock_);
        disks_[drive][plain(name)] = data;
    }
    QByteArray get(const QByteArray& drive, const QByteArray& name) {
        const std::lock_guard l(lock_);
        return disks_[drive].value(plain(name), "(missing)");
    }
    void insert(const QByteArray& drive) { const std::lock_guard l(lock_); disks_[drive]; }
    bool running() const { return runs_; }
    int loaded() const { return loaded_; }
    void pressBreak() { break_ = true; }         // it says so
    void vanish() { runs_ = false; }              // it doesn't, or nobody listened
    int strayed() const { return strayed_; }      // bytes that came while it wasn't running
    void resume() { runs_ = true; }
    int greeted() const { return greeted_; }
    void slow(int ms) { slow_ = ms; }            // per block
    void breakAfter(int blocks) { ends_ = blocks; }

private:
    bool frames() const override { return runs_; }
    void raw(const QByteArray& b) override {
        strayed_ += int(b.size());
        program_ += b;
        if (program_.size() < 16 || program_.size() < 16 + (quint8(program_[5]) | quint8(program_[6]) << 8)) return;
        loaded_ += 1;
        program_.clear();
        runs_ = true;
        ready();
    }
    void idle() override {
        if (break_.exchange(false)) {
            runs_ = false;
            tell(0x61, QByteArray(2, '\0'), {});
        }
        if (runs_ && quiet_.elapsed() > 300) ready();
    }
    void ready() {
        quiet_.restart();
        tell(0x60, QByteArray(2, '\0'), QByteArray("\1\1", 2));
    }
    void took(quint8 kind, const QByteArray& id, const QByteArray& body) override {
        quiet_.restart();
        const std::lock_guard l(lock_);
        if (id != last_) reply_ = answer(kind, body);   // else it is asked again
        last_ = id;
        if (runs_) tell(kind | 0x80, id, reply_);
        else tell(0x61, QByteArray(2, '\0'), {});
    }
    QByteArray answer(quint8 kind, const QByteArray& body) {
        const QByteArray done(2, '\0'), missing("\1\x98", 2);
        const auto number = [&](int at) { return quint8(body[at]) | quint8(body[at + 1]) << 8; };
        const bool named = (kind >= 0x11 && kind <= 0x12) || kind == 0x14 || kind == 0x18 || kind == 0x1A || kind == 0x1B;
        const QByteArray name = body.mid(4, 11);
        if (named) {
            drive_ = QByteArray(body.constData());
            if (drive_ == "S1") return QByteArray("\x20\x9B", 2);
            if (!disks_.contains(drive_)) return QByteArray("\x20\xA0", 2);
        }
        Files& files = disks_[drive_];
        switch (kind) {
            case 0x10: greeted_ += 1; return done + QByteArray("\1\1", 2);
            case 0x11: {
                qsizetype used = 0;
                for (const QByteArray& f : std::as_const(files)) used += (f.size() + 511) / 512;
                const int free = int(60 - used);
                return done + QByteArray("\0\2\1", 3) + char(free & 255) + char(free >> 8);
            }
            case 0x12: pattern_ = name; next_ = 0; return find(files);
            case 0x13: return find(files);
            case 0x14: open_ = name; files[name].clear(); return done;
            case 0x15:
                if (slow_) QThread::msleep(ulong(slow_));
                if (ends_ > 0 && --ends_ == 0) runs_ = false;
                files[open_] += body.mid(2);
                return done;
            case 0x16: return done;
            case 0x17: files.remove(open_); return done;
            case 0x18: open_ = name; return files.contains(name) ? done : missing;
            case 0x19:
                if (slow_) QThread::msleep(ulong(slow_));
                return done + files[open_].mid(number(0) * 256, 256).leftJustified(256, '\0');
            case 0x1A: return files.remove(name) ? done : missing;
            case 0x1B: return done;
            case 0x1F: runs_ = false; return done;
            default: return QByteArray("\xE1\0", 2);
        }
    }
    QByteArray find(const Files& files) {
        const QList<QByteArray> names = files.keys();
        for (; next_ < names.size(); ++next_) {
            bool fits = true;
            for (int i = 0; i < 11; ++i) fits = fits && (pattern_[i] == '?' || pattern_[i] == names[next_][i]);
            if (!fits) continue;
            QByteArray e(34, '\0');
            e.replace(2, 11, names[next_]);
            e[13] = 0x20;
            const qsizetype size = files[names[next_++]].size();
            for (int i = 0; i < 4; ++i) e[30 + i] = char(size >> 8 * i);
            return e;
        }
        return QByteArray("\1\x98", 2);
    }

    std::mutex lock_;
    QMap<QByteArray, Files> disks_;
    std::atomic<bool> runs_, break_{false};
    std::atomic<int> loaded_{0}, greeted_{0}, strayed_{0}, slow_{0}, ends_{0};
    QByteArray program_, last_, reply_, drive_, pattern_, open_;
    qsizetype next_ = 0;
    QElapsedTimer quiet_;
};
#endif
