// The drives of a PC-1600 through the SDE Manager, end to end: the library talks to one that is played
// on a pseudo-terminal, the serial port of the emulator.
#include "FakeManager.hpp"
#include "Screen.hpp"

class ManagerTest : public Screen {
    Q_OBJECT
#ifdef Q_OS_UNIX
    std::unique_ptr<FakeManager> pc;

    void plug(bool running) {
        QFile::remove(at("calcu1600-rs232c.serial"));
        pc = std::make_unique<FakeManager>(running);
        QFile::link(pc->port(), at("calcu1600-rs232c.serial"));
    }
    void start(bool running) {
        plug(running);
        library::pretendConnected({{"emulator", at("inbox")}, {"ports", QJsonArray{"/dev/cu.usbserial-A"}}});
        open(dir->path(), at("got"));
    }
    void connectTo(PlacePanel::Side side) {
        go(side, "Emulator");
        carry("manager");
        connector()->click();
        settle();
        QVERIFY2(page->connected(), qPrintable(note()));
    }
    QString image() {
        const QString f = at("P.floppy.yaml");
        library::drive({{"create", f}});
        return f;
    }
#endif
    // The part of the manager in the middle.
    QStringList typed() const {
        QStringList s;
        for (auto* l : page->channel()->findChildren<QLabel*>("lcd"))
            if (l->isVisibleTo(page)) s.append(l->text());
        return s;
    }
    QPushButton* drive(PlacePanel::Side side, const QString& name) const { return place(side, name); }
    // The row of drives: * the one chosen, ! off.
    QString drives(PlacePanel::Side side) const {
        QStringList s;
        for (const char* n : {"Memory", "S1:", "S2:", "X:", "Y:"}) {
            const auto* b = drive(side, n);
            s.append(n + QString(b->isChecked() ? "*" : "") + (b->isEnabled() ? "" : "!"));
        }
        return s.join(' ');
    }
    QStringList names(PlacePanel::Side side) const {
        QStringList s;
        for (const FileRow& f : page->panelOf(side)->tree()->files()) s.append(f.name);
        return s;
    }

private slots:
    void initTestCase() {
        theme::apply(*qApp);
        theme::setDark(*qApp, false);
    }
    void init() {
        dir = std::make_unique<QTemporaryDir>();
        QDir(dir->path()).mkdir("got");
        QDir(dir->path()).mkdir("inbox");
        library::useSettings("device = pc1500, pc1600\nemulator.dir = " + dir->path());
        write(at("hello.bas"), "10 PRINT \"HELLO\"\n20 GOTO 10\n");
        write(at("long name.bas"), "10 CLS\n");
        write(at("only1500.asm"), ".cpu lh5801\n.machine pc1500\n.org 0x40C5\nrtn\n");
    }
    void cleanup() {
        window.reset();
        page = nullptr;
#ifdef Q_OS_UNIX
        pc.reset();
#endif
    }

    // Where there are no such drives nothing has changed; where there are, they are off until they can be used.
    void which_computers_have_the_row() {
        library::pretendConnected({{"ports", QJsonArray{"/dev/cu.usbserial-A"}}});
        open(dir->path(), at("got"));
        go(To, "Pocket computer");
        pick(computer(), computer()->findText("PC-1500"));
        for (auto* b : page->to()->findChildren<QPushButton*>()) QVERIFY(b->text() != "S2:" || !b->isVisibleTo(page));
        QVERIFY(!carriers().join(' ').contains("manager"));
        pick(computer(), computer()->findText("PC-1600"));
        QCOMPARE(drives(To), "Memory* S1:! S2:! X:! Y:!");
        QCOMPARE(drive(To, "S2:")->toolTip(), "Choose SDE Manager under Channel");
        QCOMPARE(carriers(), (QStringList{"serial*(d)", "audio", "interface!", "manager"}));
        shot("M-memory");

        // Chosen, but nothing happens before the button.
        carry("manager");
        QCOMPARE(drives(To), "Memory! S1:! S2:! X:! Y:!");
        QCOMPARE(connector()->text(), "Connect to SDE Manager");
        QVERIFY2(connector()->isEnabled(), qPrintable(note()));
        QVERIFY(go()->text() == "Send" && !go()->isEnabled());   // the bottom is for the files
        QVERIFY(Screen::typed().isEmpty());                      // and the side for the drives
        QCOMPARE(typed().last(), "BLOAD \"COM1:\"");
        QVERIFY(typed().first().contains("OUTSTAT"));
        // The PC-1600 must be waiting before the button is pressed: it is below what to do there.
        for (auto* l : page->channel()->findChildren<QLabel*>("lcd"))
            QVERIFY(l->mapTo(page, QPoint(0, l->height())).y() <= connector()->mapTo(page, QPoint()).y());
        shot("M-steps");
        checkBox("RTS/CTS")->click();
        settle();
        QVERIFY(!typed().first().contains("OUTSTAT"));

        // The other computer has other links.
        pick(computer(), computer()->findText("PC-1500"));
        QVERIFY(!carriers().join(' ').contains("manager") && !connector()->isVisibleTo(page));
        pick(computer(), computer()->findText("PC-1600"));
        QCOMPARE(carriers().first(), "serial*(d)");

        connected({});
        carry("manager");
        QVERIFY(!connector()->isEnabled());
        QVERIFY2(note().startsWith("Not connected"), qPrintable(note()));
    }

#ifdef Q_OS_UNIX
    void one_press_starts_it_and_reads_the_drives() {
        start(false);
        pc->put("S2", "OLD.BAS", "10 REM\r\n\x1A");
        connectTo(To);
        QCOMPARE(pc->loaded(), 1);
        QCOMPARE(drives(To), "Memory! S1:! S2:* X:! Y:");
        QVERIFY2(drive(To, "X:")->toolTip().contains("no module or disk"), qPrintable(drive(To, "X:")->toolTip()));
        QCOMPARE(names(To), QStringList{"OLD.BAS"});
        QCOMPARE(go()->text(), "Send");
        QVERIFY(!go()->isEnabled() && connector()->isEnabled());
        QCOMPARE(connector()->text(), "Disconnect");
        QVERIFY2(note().startsWith("Connected") && typed().isEmpty(), qPrintable(note()));
        shot("M-connected");

        // Running already: nothing is sent.
        carry("emulator");
        QVERIFY(!page->connected());
        carry("manager");
        connector()->click();
        settle();
        QVERIFY(page->connected());
        QCOMPARE(pc->loaded(), 1);

        // Another disk.
        pc->insert("X");
        press("Read again")->click();
        settle();
        QVERIFY2(drive(To, "X:")->isEnabled(), qPrintable(drive(To, "X:")->toolTip()));
        drive(To, "X:")->click();
        settle();
        QCOMPARE(names(To), QStringList());
    }

    // Ended here: the program goes on there, and is found again.
    void disconnected_with_the_button() {
        start(true);
        connectTo(To);
        choose({"hello.bas"});
        connector()->click();
        settle();
        QVERIFY(!page->connected() && !go()->isEnabled());
        QVERIFY2(note().startsWith("Disconnected."), qPrintable(note()));
        QVERIFY(!page->channel()->findChild<QLabel*>("connectNote")->property("alarm").toBool());   // nothing went wrong
        QCOMPARE(connector()->text(), "Connect to SDE Manager");
        QCOMPARE(drives(To), "Memory! S1:! S2:! X:! Y:!");
        shot("M-disconnected");
        connector()->click();
        settle();
        QVERIFY(page->connected());
        QCOMPARE(pc->loaded(), 0);
        QCOMPARE(go()->text(), "Send 1 file");   // still selected
    }

    void files_onto_a_drive() {
        start(true);
        pc->put("S2", "HELLO.BAS", "old");
        connectTo(To);
        choose({"hello.bas", "long name.bas"});
        QVERIFY2(states().contains("HELLO.BAS refused"), qPrintable(states().join(", ")));
        QCOMPARE(go()->text(), "Send 1 file");
        checkBox("Replace")->click();
        settle();
        QVERIFY2(states().contains("HELLO.BAS replaces"), qPrintable(states().join(", ")));
        QCOMPARE(go()->text(), "Send 2 files");
        QVERIFY2(command().startsWith("sde put -d pc1600emul ") && command().contains("S2:"), qPrintable(command()));
        QVERIFY2(!said().contains("()"), qPrintable(said()));
        // One orange button: the one that sends.
        QVERIFY(go()->property("look") == "primary" && connector()->property("look") == "plain");
        shot("M-send");
        go()->click();
        settle();
        QVERIFY2(outcome().startsWith("2 files stored on S2:"), qPrintable(outcome()));
        QVERIFY(pc->get("S2", "HELLO.BAS") != "old" && pc->get("S2", "HELLO.BAS") != "(missing)");
        QCOMPARE(names(To).size(), 2);
        QCOMPARE(states().size(), 2);
        shot("M-sent");

        // A source for another computer isn't assembled for this one: only its text can go there.
        choose({"only1500.asm"});
        QVERIFY2(!offered().isEmpty() && offered().filter("ssemble").isEmpty(), qPrintable(offered().join(", ")));
    }

    void files_off_a_drive() {
        start(true);
        pc->put("S2", "A.BAS", "10 PRINT 1\r\n\x1A");
        pc->put("S2", "B.DAT", QByteArray(700, 'x'));
        connectTo(From);
        QCOMPARE(names(From), (QStringList{"A.BAS", "B.DAT"}));
        filter("a.*");   // a drive's files, too
        QCOMPARE(names(From), QStringList{"A.BAS"});
        filter("");
        choose({"A.BAS", "B.DAT"});
        QCOMPARE(offered(), (QStringList{"fetch", "keep-tokenized", "copy"}));
        QCOMPARE(go()->text(), "Fetch 2 files");
        QVERIFY2(command().contains("sde get -d pc1600emul S2:A.BAS ") && command().contains(" && "), qPrintable(command()));
        shot("M-fetch");
        go()->click();
        settle();
        QVERIFY2(outcome().startsWith("2 files fetched from S2:"), qPrintable(outcome() + said()));
        QVERIFY(read(at("got/A.bas")).startsWith("10 PRINT 1") || read(at("got/A.BAS")).startsWith("10 PRINT 1"));
        QCOMPARE(read(at("got/B.DAT")), QByteArray(700, 'x'));

        // As stored; the name that is taken is refused.
        choose({"B.DAT"});
        pick("copy");
        QVERIFY(!go()->isEnabled());
        QVERIFY2(states().contains("B.DAT refused"), qPrintable(states().join(", ")));
    }

    void a_floppy_image_on_the_other_side() {
        start(true);
        pc->put("S2", "A.BAS", "10 PRINT 1\r\n\x1A");
        page->setImage(To, image(), 0);
        settle();
        go(From, "Emulator");   // the manager is the only way
        QCOMPARE(carriers(), (QStringList{"emulator!", "manager*(d)"}));
        connector()->click();
        settle();
        choose({"A.BAS"});
        QCOMPARE(offered(), QStringList{"copy"});
        QVERIFY(command().isEmpty());
        go()->click();
        settle();
        QVERIFY2(outcome().startsWith("1 file fetched"), qPrintable(outcome()));
        QCOMPARE(names(To), QStringList{"A.BAS"});

        // And back: the connection goes along.
        page->swap();
        settle();
        QVERIFY(page->connected());
        QCOMPARE(drives(To), "Memory! S1:! S2:* X:! Y:");
        drive(To, "Y:")->click();
        settle();
        choose({"A.BAS"});
        go()->click();
        settle();
        QCOMPARE(pc->get("Y", "A.BAS"), QByteArray("10 PRINT 1\r\n\x1A"));
    }

    void delete_asks_first() {
        start(true);
        pc->put("S2", "A.BAS", "1");
        pc->put("S2", "B.BAS", "2");
        connectTo(From);
        choose({"A.BAS"});
        answer("Cancel");
        page->remove();
        settle();
        QCOMPARE(names(From).size(), 2);
        answer("Delete");
        page->remove();
        settle();
        QCOMPARE(names(From), QStringList{"B.BAS"});
        QCOMPARE(pc->get("S2", "A.BAS"), "(missing)");
    }

    void cancelled_in_the_middle() {
        write(at("big.bin"), QByteArray(12000, '\x9A'));
        start(true);
        connectTo(To);
        choose({"big.bin"});
        pick("copy");
        pc->slow(40);
        QVERIFY2(go()->isEnabled(), qPrintable(said()));
        go()->click();
        QTest::qWait(300);
        QCOMPARE(go()->text(), "Cancel");
        go()->click();
        QCOMPARE(go()->text(), "Stopping…");
        settle();
        QVERIFY2(outcome().startsWith("Cancelled"), qPrintable(outcome()));
        QVERIFY(page->connected());
        QCOMPARE(names(To), QStringList());   // no half file
    }

    void break_ends_the_connection() {
        write(at("big.bin"), QByteArray(12000, '\x9A'));
        start(true);
        connectTo(To);
        choose({"big.bin"});
        pick("copy");
        pc->breakAfter(5);
        go()->click();
        settle();
        QVERIFY(!page->connected());
        QVERIFY2(outcome().contains("BREAK"), qPrintable(outcome()));
        QVERIFY2(note().contains("BREAK"), qPrintable(note()));
        QCOMPARE(drives(To), "Memory! S1:! S2:! X:! Y:!");
        shot("M-ended");
        QVERIFY(connector()->isEnabled() && !go()->isEnabled());
        connector()->click();
        settle();
        QVERIFY(page->connected());
        QCOMPARE(pc->loaded(), 1);
    }

    // Between the transfers both sides hear from each other.
    void break_is_seen_while_nothing_runs() {
        start(true);
        connectTo(To);
        choose({"hello.bas"});
        const int before = pc->greeted();
        QTRY_VERIFY_WITH_TIMEOUT(pc->greeted() >= before + 2, 5000);
        QVERIFY(page->connected() && !page->busy());
        QCOMPARE(go()->text(), "Send 1 file");   // it disturbs nothing

        for (const bool said : {true, false}) {
            said ? pc->pressBreak() : pc->vanish();
            QTRY_VERIFY_WITH_TIMEOUT(!page->connected(), 5000);
            settle();
            QVERIFY(connector()->isEnabled() && !go()->isEnabled() && !typed().isEmpty());
            QVERIFY2(said ? note().contains("BREAK") : note().contains("any more"), qPrintable(note()));
            QCOMPARE(drives(To), "Memory! S1:! S2:! X:! Y:!");
            // A BLOAD may be waiting there: nothing is sent to it.
            const int strayed = pc->strayed();
            QTest::qWait(1500);
            QCOMPARE(pc->strayed(), strayed);
            pc->resume();
            connector()->click();
            settle();
            QVERIFY2(page->connected(), qPrintable(note()));
        }
        QCOMPARE(pc->loaded(), 0);
    }

    void connecting_is_cancelled_in_the_middle() {
        start(false);
        go(To, "Emulator");
        carry("manager");
        connector()->click();
        QCOMPARE(connector()->text(), "Cancel");
        QVERIFY(connector()->isEnabled() && !go()->isEnabled());
        connector()->click();
        settle();
        QVERIFY(!page->connected());
        QCOMPARE(note(), "Cancelled.");
        QCOMPARE(connector()->text(), "Connect to SDE Manager");
        QCOMPARE(pc->loaded(), 0);
    }

    // The real manager in Calc-U-1600; crates/sde/tests/emulator/test_gui.py runs this one.
    void in_calc_u_1600() {
        const QString socket = qEnvironmentVariable("SDE_GUI_EMULATOR");
        if (socket.isEmpty()) QSKIP("without Calc-U-1600");
        const auto done = [this] { QTRY_VERIFY_WITH_TIMEOUT(page->idle(), 40000); };
        library::useSettings("emulator.dir = " + socket);
        library::pretendConnected({{"emulator", at("inbox")}});
        write(at("data.bin"), QByteArray(5000, '\x9A'));
        open(dir->path(), at("got"));
        go(To, "Emulator");
        carry("manager");
        connector()->click();   // it isn't running: it is sent
        done();
        QVERIFY2(page->connected(), qPrintable(note()));
        QCOMPARE(drives(To), "Memory! S1:! S2:* X:! Y:!");

        choose({"hello.bas", "data.bin"});
        go()->click();
        done();
        QVERIFY2(outcome().startsWith("2 files stored on S2:"), qPrintable(outcome() + said()));
        QCOMPARE(names(To), (QStringList{"DATA.BIN", "HELLO.BAS"}));

        // Back into the folder, and onto a floppy image.
        page->swap();
        done();
        QVERIFY(page->connected());
        page->setFolder(To, at("got"));
        done();
        choose({"HELLO.BAS", "DATA.BIN"});
        go()->click();
        done();
        QVERIFY2(outcome().startsWith("2 files fetched from S2:"), qPrintable(outcome() + said()));
        QCOMPARE(QDir(at("got")).entryList(QDir::Files).size(), 2);
        page->setImage(To, image(), 0);
        done();
        choose({"HELLO.BAS"});
        go()->click();
        done();
        QCOMPARE(names(To), QStringList{"HELLO.BAS"});

        choose({"HELLO.BAS", "DATA.BIN"});
        answer("Delete");
        page->remove();
        done();
        QCOMPARE(names(From), QStringList());

        // From the image; then BREAK is pressed there.
        page->swap();
        done();
        choose({"HELLO.BAS"});
        go()->click();
        done();
        QCOMPARE(names(To), QStringList{"HELLO.BAS"});
        write(socket + "/press-break", "");
        QTRY_VERIFY_WITH_TIMEOUT(!page->connected(), 20000);   // the heartbeat
        done();
        QVERIFY(connector()->isEnabled());
    }

    void in_the_smallest_window() {
        start(true);
        for (const char* n : {"A.BAS", "B.BAS", "C.BAS"}) pc->put("S2", n, "1");
        connectTo(To);
        window->resize(1060, 660);
        choose({"hello.bas"});
        shot("M-small");
        pc->pressBreak();
        QTRY_VERIFY_WITH_TIMEOUT(!page->connected(), 5000);
        settle();
        const QLabel* why = page->channel()->findChild<QLabel*>("connectNote");
        QTRY_VERIFY(why->visibleRegion().boundingRect().height() == why->height());   // scrolled to
        shot("M-small-steps");
        pc->resume();
        connector()->click();
        settle();
        const QWidget* list = page->to()->tree();
        QVERIFY(list->isVisibleTo(page) && list->mapTo(page->to(), QPoint(0, list->height())).y() < page->to()->height() - 30);
    }
#endif
};

QTEST_MAIN(ManagerTest)
#include "manager_test.moc"
