// To and from a pocket computer and the emulator, end to end: the library's links with pretended
// ports and devices, and a pseudo-terminal as the emulator's serial port.
#include <QtGlobal>
#ifdef Q_OS_UNIX
#include <fcntl.h>
#include <stdlib.h>
#include <termios.h>
#include <unistd.h>
#endif

#include "Screen.hpp"

class TransferTest : public Screen {
    Q_OBJECT
    int far = -1, near_ = -1;   // the emulator's end of the pseudo-terminal, and ours

    static QJsonObject plugged(const QStringList& ports, const QStringList& interfaces = {}) {
        return {{"ports", QJsonArray::fromStringList(ports)},
                {"outputs", QJsonArray{"Speakers", "CalDigit Thunderbolt 3 Audio"}},
                {"inputs", QJsonArray{"Microphone"}},
                {"interfaces", QJsonArray::fromStringList(interfaces)}};
    }
    const QStringList cable{"/dev/cu.usbserial-FTD4RJIR"};
    void start(const QJsonObject& what) {
        library::pretendConnected(what);
        open(dir->path(), at("got"));
    }
    // From the folder to the pocket computer, or to the emulator.
    void put(const QString& file, const QString& to = "Pocket computer") {
        if (!place(To, to)->isChecked()) {
            choose({file});
            QTRY_VERIFY2(place(To, to)->isEnabled(), qPrintable(place(To, to)->toolTip()));
            go(To, to);
        }
        choose({file});
    }
    LinkCard* card(const QString& key) const { return qobject_cast<LinkCard*>(carrier(key)); }
#ifdef Q_OS_UNIX
    void socket() {
        far = posix_openpt(O_RDWR | O_NOCTTY);
        if (far < 0 || grantpt(far) || unlockpt(far)) qFatal("no pseudo-terminal");
        const QByteArray name = ptsname(far);
        near_ = ::open(name.constData(), O_RDWR | O_NOCTTY);   // held, so that it stays open in between
        termios t;
        tcgetattr(near_, &t);
        cfmakeraw(&t);
        tcsetattr(near_, TCSANOW, &t);
        fcntl(far, F_SETFL, O_NONBLOCK);
        QFile::link(name, at("calcu1600-rs232c.serial"));
    }
    QByteArray arrived() {
        QByteArray all(4096, 0);
        const auto n = ::read(far, all.data(), size_t(all.size()));
        all.resize(qMax<qsizetype>(0, n));
        return all;
    }
#endif


private slots:
    void initTestCase() {
        theme::apply(*qApp);
        theme::setDark(*qApp, false);
    }
    void init() {
        dir = std::make_unique<QTemporaryDir>();
        QDir(dir->path()).mkdir("got");
        library::useSettings("device = pc1403, pc1600, pc1500\npc1600.port = FTD4RJIR\nemulator.dir = " + dir->path());
        write(at("hello.bas"), "10 PRINT \"HELLO\"\n20 GOTO 10\n");
        write(at("globe.bas"), "10 CLS\n20 LLINE 0,1\n30 PSET(1,2)\n");
        write(at("mon.asm"), ".cpu sc61860\n.machine pc1403\n.org 0xE030\n.entry go\ngo: lia 1\nrtn\n");
        write(at("notes.txt"), "");
    }
    void cleanup() {
        window.reset();
        page = nullptr;
#ifdef Q_OS_UNIX
        if (far >= 0) ::close(far);
        if (near_ >= 0) ::close(near_);
#endif
        far = near_ = -1;
    }

    void before_a_file_is_chosen() {
        start(plugged(cable));
        go(To, "Pocket computer");
        QVERIFY(!go()->isEnabled());
        QCOMPARE(go()->toolTip(), "Select files on the left");
        QCOMPARE(carriers().size(), 3);
        QCOMPARE(card("audio")->state(), "Available");
        QVERIFY(typed().isEmpty() && offered().isEmpty() && command().isEmpty());
        QVERIFY(said().startsWith("Nothing selected"));
    }

    // The file decides the computer, the computer the channel.
    void the_file_decides() {
        start(plugged(cable));
        put("globe.bas");
        QCOMPARE(computer()->currentText(), "PC-1600");
        QCOMPARE(computer()->count(), 2);   // and the PC-1360
        QCOMPARE(named<QLabel>("What goes")->text(), "BASIC listing");
        QCOMPARE(named<QLabel>("Where it goes")->text(), "PC-1600");
        QCOMPARE(carriers(), (QStringList{"serial*(d)", "audio", "interface!", "manager"}));
        QCOMPARE(card("serial")->state(), "Plugged in");
        QCOMPARE(typed().size(), 2);
        QVERIFY(typed()[0].contains("OUTSTAT"));
        QCOMPARE(typed()[1], "LOAD \"COM1:\"");
        QVERIFY(go()->isEnabled());
        QVERIFY2(go()->text().startsWith("Send ") && go()->text().endsWith(" bytes"), qPrintable(go()->text()));
        QVERIFY2(said().contains("PC-1600") && said().contains("→ tokenized → serial"), qPrintable(said()));
        QCOMPARE(named<QComboBox>("Port")->currentText(), "cu.usbserial-FTD4RJIR (auto)");
        QVERIFY2(command().startsWith("sde put ") && command().endsWith("globe.bas"), qPrintable(command()));
        page->copyCommand();
        QCOMPARE(QGuiApplication::clipboard()->text(), command());

        // Without RTS/CTS there is no OUTSTAT to type.
        checkBox("RTS/CTS")->click();
        settle();
        QVERIFY(!typed()[0].contains("OUTSTAT"));
        QVERIFY(command().contains("--no-flowcontrol"));

        // That choice ends with the PC-1600.
        put("mon.asm");
        QCOMPARE(computer()->currentText(), "PC-1403");
        QVERIFY(!computer()->isEnabled());
        QCOMPARE(carriers(), (QStringList{"serial!", "audio*(d)", "interface"}));
        QCOMPARE(typed(), QStringList{"CLOAD M"});
        QVERIFY2(go()->isEnabled(), qPrintable(outcome()));
        QCOMPARE(go()->text(), "Play tape");
        QCOMPARE(run()->isEnabled(), false);   // no place for it on that tape
        QVERIFY(!run()->toolTip().isEmpty());
    }

    void ports_and_devices() {
        start(plugged(cable + QStringList{"/dev/cu.usbserial-X"}));
        put("hello.bas");
        pick(computer(), computer()->findText("PC-1600"));
        pick(named<QComboBox>("Port"), 2);
        QVERIFY2(command().startsWith("sde put -d pc1600 -p ") && command().contains("usbserial-X "), qPrintable(command()));
        carry("audio");
        QCOMPARE(computer()->currentText(), "PC-1600");
        pick(named<QComboBox>("Output"), 2);
        QVERIFY2(command().contains("CalDigit Thunderbolt 3 Audio"), qPrintable(command()));
        // The port that was chosen is gone: the usual one again.
        carry("serial");
        pick(named<QComboBox>("Port"), 2);
        connected(plugged(cable));
        QCOMPARE(named<QComboBox>("Port")->currentIndex(), 0);
        QVERIFY(!command().contains("usbserial-X"));
    }

    // One file on the disk drive X: of the Sharp Pocket Interface.
    void one_file_on_drive_x() {
        start(plugged(cable));
        put("hello.bas");
        QCOMPARE(computer()->currentText(), "PC-1403");
        QCOMPARE(carriers(), (QStringList{"serial!", "audio*(d)", "interface"}));
        QCOMPARE(card("interface")->state(), "Not plugged in");
        connected(plugged(cable, {"/dev/cu.usbmodem1"}));
        QCOMPARE(carriers(), (QStringList{"serial!", "audio", "interface*(d)"}));
        QCOMPARE(typed(), QStringList{"LOAD \"X:HELLO\""});
        QCOMPARE(offered(), (QStringList{"tokenized", "text"}));
        QVERIFY(go()->text().startsWith("Send "));
        QVERIFY2(command().startsWith("sde put ") && command().endsWith("hello.bas"), qPrintable(command()));
        QVERIFY(press("Transfer one file")->isChecked());
    }

    // One file or the whole folder: only drive X: has that choice.
    void the_switch_of_drive_x() {
        write(at("low.asm"), ".cpu sc61860\n.machine pc1403\n.org 0x8030\nrtn\n");
        start(plugged({}));
        put("low.asm");
        const auto* whole = press("Serve the whole folder");
        carry("audio");
        QVERIFY(!whole->isVisibleTo(page));
        carry("interface");
        QVERIFY(whole->isVisibleTo(page) && press("Transfer one file")->isChecked());
        QVERIFY(go()->isVisibleTo(page) && !connector()->isVisibleTo(page));   // a file is sent as any other
        shot("interface-no-port");
    }

    // A listing goes tokenized unless text is picked; a tape has no text.
    void send_as() {
        start(plugged(cable));
        put("globe.bas");
        QCOMPARE(offered(), (QStringList{"tokenized", "text"}));
        QCOMPARE(form(), "tokenized");
        pick("text");
        QCOMPARE(form(), "text");
        QCOMPARE(go()->text(), "Send 3 lines");
        QVERIFY2(command().startsWith("sde put -f ascii "), qPrintable(command()));
        carry("audio");
        QCOMPARE(offered(), (QStringList{"tokenized", "text!"}));
        // Another file has its own choice, and this one keeps it.
        put("hello.bas");
        QCOMPARE(form(), "tokenized");
        put("globe.bas");
        carry("serial");
        QCOMPARE(form(), "text");
        pick("tokenized");
        QVERIFY(!command().contains(" -f "));
    }

    void addresses() {
        write(at("raw.bin"), QByteArray::fromHex("3e01c900ff8007"));
        write(at("run.asm"), ".cpu z80\n.machine pc1600\n.org 0xC100\n.entry go\ngo: ret\n");
        start(plugged(cable));
        put("raw.bin");
        pick(computer(), computer()->findText("PC-1600"));
        QCOMPARE(form(), "add-header");
        QVERIFY(!go()->isEnabled());
        QCOMPARE(go()->toolTip(), "Give the load address first");
        QCOMPARE(outcome(), "raw.bin has no header: give the load address.");
        type("Load address", "C100");
        QVERIFY2(go()->isEnabled(), qPrintable(outcome()));
        QVERIFY(command().contains("--start-address C100 "));
        QCOMPARE(typed().last(), "BLOAD \"COM1:\"");
        type("Load address", "xyz");
        QVERIFY(!go()->isEnabled() && command().isEmpty());
        pick("raw");
        QCOMPARE(go()->text(), "Send 7 bytes");
        QVERIFY(command().contains(" --raw ") && !load()->isEnabled());
        carry("audio");   // which can't have them
        QCOMPARE(offered(), (QStringList{"add-header", "raw!"}));

        // Those of a source can be replaced; those of a listing there are none.
        put("run.asm");
        QCOMPARE(load()->text() + ' ' + run()->text(), "C100 C100");
        QVERIFY(!command().contains("address"));
        type("Load address", "C200");
        QVERIFY2(command().contains("--start-address C200 --run-address C100 "), qPrintable(command()));
        put("globe.bas");
        QVERIFY(load()->isVisible() && !load()->isEnabled() && load()->text().isEmpty() && !load()->toolTip().isEmpty());
        // And what was typed comes back with its file.
        put("run.asm");
        QCOMPARE(load()->text(), "C200");
    }

    void what_cannot_be_sent() {
        start(plugged({}));
        put("globe.bas");
        pick(computer(), computer()->findText("PC-1600"));
        carry("serial");
        QVERIFY2(outcome().startsWith("Not connected"), qPrintable(outcome()));
        QVERIFY(!go()->isEnabled());
        QCOMPARE(typed().size(), 2);   // still says what to do
        QVERIFY(command().startsWith("sde put "));
        // The cable is plugged in.
        connected(plugged(cable));
        QTRY_VERIFY(go()->isEnabled());
        put("notes.txt");
        QVERIFY(!go()->isEnabled() && !outcome().isEmpty());
    }

    void dry_run() {
        start(plugged(cable));
        QVERIFY(!press("Dry run")->isEnabled());
        QCOMPARE(press("Dry run")->toolTip(), "Dry run is for sending");
        put("globe.bas");
        press("Dry run")->click();
        settle();
        QVERIFY2(said().contains("nothing transmitted"), qPrintable(said()));
        QVERIFY(go()->isEnabled());
    }

    // Handed over as if dropped on its window: here into a folder.
    void into_the_emulator_directly() {
        QDir(dir->path()).mkdir("inbox");
        QJsonObject running = plugged(cable);
        running["emulator"] = at("inbox");
        start(running);
        put("hello.bas", "Emulator");
        QCOMPARE(carriers(), (QStringList{"direct*(d)", "emulator!"}));
        QCOMPARE(go()->text(), "Load into Calc-U-1600");
        QCOMPARE(typed(), QStringList{"NEW"});   // on the PC-1403, the first of the settings
        QVERIFY(command().isEmpty());
        QCOMPARE(named<QLineEdit>("The same as a command of sde")->placeholderText(), "Loading directly has no command line.");
        press("Dry run")->click();
        settle();
        QVERIFY(QDir(at("inbox")).isEmpty());
        go()->click();
        settle();
        QCOMPARE(QDir(at("inbox")).entryList(QDir::Files).size(), 1);
        QVERIFY2(outcome().startsWith("Handed ") && outcome().contains("RUN"), qPrintable(outcome()));
    }

#ifdef Q_OS_UNIX
    void sent_through_the_emulator_and_back() {
        socket();
        QDir(dir->path()).mkdir("inbox");
        QJsonObject running = plugged({});
        running["emulator"] = at("inbox");
        start(running);
        put("globe.bas", "Emulator");
        QCOMPARE(page->from()->tree()->fileCount(), 4);   // without the port, which is in the same folder
        carry("emulator");
        QVERIFY2(command().startsWith("sde put ") && command().contains("pc1600emul"), qPrintable(command()));
        go()->click();
        QVERIFY(page->busy());
        QByteArray sent;
        QTRY_VERIFY_WITH_TIMEOUT((sent += arrived(), page->idle()), 10000);
        sent += arrived();
        QCOMPARE(outcome(), "Sent to the PC-1600. Type RUN to start it.");
        shot("H-finished");
        QVERIFY(sent.startsWith('\xff'));   // tokenized, behind its header
        QVERIFY2(said().contains(QString("Sent %1 bytes").arg(sent.size())), qPrintable(said()));

        // And back, under the name in its header, or the one for a file without.
        page->setFolder(To, at("got"));   // the folder is the left one's now
        go(From, "Emulator");
        QCOMPARE(computer(From)->currentText(), "PC-1600");
        QVERIFY(!computer(From)->isEnabled());
        QCOMPARE(carriers(), (QStringList{"emulator*(d)", "manager"}));
        QVERIFY2(command().startsWith("sde get -d pc1600emul "), qPrintable(command()));
        const auto receive = [&] {
            QCOMPARE(go()->text(), "Receive");
            go()->click();
            QCOMPARE(go()->text(), "Cancel");
            QTest::qWait(300);
            QCOMPARE(::write(far, sent.constData(), size_t(sent.size())), sent.size());
            settle();
        };
        QCOMPARE(states(), QStringList{"(from header) arrives here"});
        receive();
        QStringList got = QDir(at("got")).entryList(QDir::Files);
        QCOMPARE(got.size(), 1);
        QVERIFY2(read(at("got/" + got[0])).contains("LLINE"), qPrintable(got[0]));
        QCOMPARE(outcome(), "Saved " + got[0] + '.');
        QCOMPARE(states(), QStringList{got[0] + " written"});

        // The name is taken now.
        answer("Keep Both");
        receive();
        QCOMPARE(QDir(at("got")).entryList(QDir::Files).size(), 2);
        write(at("got/" + got[0]), "old");
        answer("Replace");
        receive();
        QCOMPARE(QDir(at("got")).entryList(QDir::Files).size(), 2);
        QVERIFY(read(at("got/" + got[0])).contains("LLINE"));
        // Or it may be replaced: nothing is asked.
        write(at("got/" + got[0]), "old");
        checkBox("Replace")->click();
        receive();
        QVERIFY(read(at("got/" + got[0])).contains("LLINE"));

        // Under the name given.
        type("File name", "mine.bas");
        QCOMPARE(states(), QStringList{"mine.bas arrives here"});
        QVERIFY(command().endsWith("mine.bas"));
        receive();
        QCOMPARE(outcome(), "Saved mine.bas.");
        QVERIFY(read(at("got/mine.bas")).contains("LLINE"));
    }

    // Machine code says how it is started; a link that fails says why, and can be tried again.
    void machine_code_and_a_failure() {
        socket();
        write(at("run.asm"), ".cpu z80\n.machine pc1600\n.org 0xC100\n.usage \"CALL &C100\"\nret\n");
        QJsonObject running = plugged({});
        running["emulator"] = dir->path();
        start(running);
        put("run.asm", "Emulator");
        carry("emulator");
        QVERIFY2(go()->isEnabled(), qPrintable(outcome()));
        go()->click();
        QTRY_VERIFY_WITH_TIMEOUT((arrived(), page->idle()), 10000);
        QCOMPARE(outcome(), "Sent to the PC-1600. To start it, type: CALL &C100");
        QFile::remove(at("calcu1600-rs232c.serial"));
        write(at("calcu1600-rs232c.serial"), "no terminal");
        go()->click();
        settle();
        QVERIFY2(outcome().startsWith("It was not sent: "), qPrintable(outcome()));
        shot("H-failed");
        QVERIFY(go()->isEnabled());
    }

    void cancelled() {
        socket();
        QJsonObject running = plugged(cable);
        running["emulator"] = dir->path();
        start(running);
        go(From, "Emulator");
        go()->click();
        QVERIFY(page->busy());
        // Nothing else can be chosen, and closing asks.
        QVERIFY(!place(From, "Folder")->isEnabled() && !carrier("emulator")->isEnabled() && !press("⇄")->isEnabled());
        answer("Continue");
        QVERIFY(!window->close());
        QVERIFY(page->busy());
        go()->click();
        QVERIFY(!page->busy());
        QCOMPARE(outcome(), "Nothing was saved.");
        QVERIFY(place(From, "Folder")->isEnabled());
        QVERIFY(QDir(at("got")).isEmpty());

        // Sending, in the middle: the pocket computer is told about.
        QByteArray big;
        for (int i = 1; i < 900; ++i) big += QByteArray::number(i) + " CLS:LLINE 0,1:REM ABCDEFGHIJKLMNOPQRSTUVWXYZ\n";
        write(at("big.bas"), big);
        go(From, "Folder");
        page->from()->tree()->reload();
        put("big.bas", "Emulator");
        carry("emulator");
        go()->click();
        QTRY_VERIFY_WITH_TIMEOUT(named<Meter>("Progress")->value() > 0 && arrived().size() >= 0, 10000);
        shot("H-cancel-running");
        go()->click();
        QVERIFY2(outcome().startsWith("It got only a part") && outcome().contains("BREAK"), qPrintable(outcome()));
        shot("H-cancelled");
    }
#endif

    void get_over_audio() {
        start(plugged(cable));
        go(From, "Pocket computer");
        QCOMPARE(computer(From)->currentText(), "PC-1403");   // the first of the settings
        pick(computer(From), computer(From)->findText("PC-1600"));
        QVERIFY(typed()[0].contains("SNDSTAT"));
        pick(computer(From), computer(From)->findText("PC-1403"));
        QCOMPARE(carriers(), (QStringList{"serial!", "audio*(d)", "interface!"}));
        QCOMPARE(typed(), QStringList{"CSAVE"});
        QVERIFY2(command().startsWith("sde get -d pc1403 "), qPrintable(command()));
        pick(computer(From), computer(From)->findText("PC-1500"));
        carry("audio");
        QVERIFY2(command().startsWith("sde get -d pc1500 --set pc1500.link=audio "), qPrintable(command()));
        // As the library reports a tape.
        page->progress({{"event", "tape"}, {"found", true}, {"name", "ORBIT"}, {"done", 640}, {"level", -14.2}, {"seconds", 3.0},
                        {"kind", QJsonObject{{"code", "tape-kind.basic"}}}});
        QCOMPARE(named<QLabel>("Lead-in")->text(), "✓ Lead-in");
        QCOMPARE(named<QLabel>("Header")->text(), "✓ Header: BASIC program “ORBIT”");
        QCOMPARE(named<QLabel>("Data")->text(), "Data: 640 bytes");
        QCOMPARE(named<Meter>("Input level")->value(), -14);
        QCOMPARE(states(), QStringList{"ORBIT arrives here"});
        shot("H-tape");
        pick("wav");
        QVERIFY(command().contains("-f wav"));
    }
};

QTEST_MAIN(TransferTest)
#include "transfer_test.moc"
