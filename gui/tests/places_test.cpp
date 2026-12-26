// From where to where: the pairs, what happens to the channel when the target changes (D36), the
// offer to move the run address (D37), the keyboard order (D34), and that nothing moves or overlaps.
// Its pictures are the design's screens A to I.
#include <QtGlobal>
#ifdef Q_OS_UNIX
#include <fcntl.h>
#include <stdlib.h>
#include <termios.h>
#include <unistd.h>
#endif
#include <QScrollArea>
#include <QScrollBar>

#include "Screen.hpp"

class PlacesTest : public Screen {
    Q_OBJECT
    int far_ = -1;

    QJsonObject all() const {
        return {{"ports", QJsonArray{"/dev/cu.usbserial-FTD4RJIR"}}, {"outputs", QJsonArray{"CalDigit Thunderbolt 3 Audio"}},
                {"inputs", QJsonArray{"CalDigit Thunderbolt 3 Audio"}}, {"interfaces", QJsonArray{"/dev/cu.usbserial-1420"}}};
    }
    // Calc-U-1600 runs, as a PC-1600 whose serial port is open.
    void emulator() {
#ifdef Q_OS_UNIX
        far_ = posix_openpt(O_RDWR | O_NOCTTY);
        if (far_ < 0 || grantpt(far_) || unlockpt(far_)) qFatal("no pseudo-terminal");
        QFile::link(ptsname(far_), at("sockets/calcu1600-rs232c.serial"));
#endif
        QJsonObject c = all();
        c["emulator"] = at("inbox");
        connected(c);
    }
    QStringList off(PlacePanel::Side side) const {
        QStringList s;
        for (const char* n : {"Folder", "Floppy image", "Pocket computer", "Emulator"})
            if (!place(side, n)->isEnabled()) s.append(n);
        return s;
    }
    QStringList selected() const {
        QStringList s;
        for (const FileRow& r : page->from()->tree()->chosen()) s.append(r.name);
        return s;
    }
    void image() {
        QVERIFY(library::drive({{"create", at("Progs.floppy.yaml")}})["ok"].toBool());
        page->to()->setImage(at("Progs.floppy.yaml"), 0);
        page->from()->setImage(at("Progs.floppy.yaml"), 0);
    }

private slots:
    void initTestCase() {
        theme::apply(*qApp);
        theme::setDark(*qApp, false);
    }
    void init() {
        dir = std::make_unique<QTemporaryDir>();
        for (const char* d : {"progs", "out", "sockets", "inbox"}) QDir(dir->path()).mkdir(d);
        qputenv("HOME", dir->path().toUtf8());   // paths are shown from it: "~/progs"
        library::useSettings("device = pc1600, pc1500, pc1403\npc1600.port = FTD4RJIR\nemulator.dir = " + at("sockets"));
        library::pretendConnected(all());
        write(at("progs/clock.bas"), "10 CLS\n20 PRINT TIME$\n30 LLINE (0,0)-(9,9)\n40 GOTO 20\n");
        write(at("progs/globe.bas"), "10 CLS\n20 LLINE (0,1)-(20,1)\n30 PSET(1,2)\n40 GOTO 40\n");
        write(at("progs/maze.bas"), "10 CLS\n20 LLINE (3,3)-(8,8)\n30 GOTO 20\n");
        write(at("progs/hello.bas"), "10 PRINT \"HELLO\"\n20 GOTO 10\n");
        write(at("progs/lander.bas"), "10 PRINT \"LANDER\"\n");
        write(at("progs/mon.asm"), ".cpu z80\n.machine pc1600\n.org 0xC100\n.entry go\ngo: ld a,1\nret\n");
        write(at("progs/passes.asm"), ".cpu lh5801\n.machine pc1500\n.org 0x40C5\nrtn\n");
        write(at("progs/low.asm"), ".cpu sc61860\n.machine pc1403\n.org 0xE030\n.entry go\ngo: lia 1\nrtn\n");
        write(at("progs/prog.bin"), QByteArray::fromHex("3e01c900ff8007"));
        write(at("progs/moon-landing.txt"), "Not an 8.3 name.\n");
        open(at("progs"), at("out"));
        QTRY_VERIFY(!page->from()->tree()->model()->index(9, FileModel::Holds).data().toString().isEmpty());
        settle();
    }
    void cleanup() {
        window.reset();
        page = nullptr;
#ifdef Q_OS_UNIX
        if (far_ >= 0) ::close(far_);
#endif
        far_ = -1;
    }

    // ── The pairs ─────────────────────────────────────────────────────────

    void what_the_pairs_do() {
        QCOMPARE(page->way(), TransferPage::Convert);
        QCOMPARE(off(From), QStringList{"Emulator"});   // it isn't running
        QCOMPARE(off(To), QStringList{"Emulator"});
        QCOMPARE(place(To, "Emulator")->toolTip(), "Calc-U-1600 is not running");
        go(To, "Pocket computer");
        QCOMPARE(page->way(), TransferPage::Send);
        QVERIFY(off(From).contains("Pocket computer"));
        QCOMPARE(place(From, "Pocket computer")->toolTip(), "There is a device on the other side already");
        press("⇄")->click();
        settle();
        QCOMPARE(page->way(), TransferPage::Receive);
        QVERIFY(place(From, "Pocket computer")->isChecked() && place(To, "Folder")->isChecked());
        QVERIFY(place(To, "Floppy image")->isEnabled());   // from the drives of a PC-1600
        emulator();
        go(To, "Folder");
        go(From, "Folder");
        choose({"globe.bas"});
        QVERIFY(off(To).isEmpty());
        go(To, "Emulator");
        QCOMPARE(page->way(), TransferPage::Load);
#ifdef Q_OS_UNIX
        QVERIFY(place(From, "Floppy image")->isEnabled());   // it runs a PC-1600
#else
        QVERIFY(!place(From, "Floppy image")->isEnabled());   // the model is known by its serial port, a pseudo-terminal
#endif
        QCOMPARE(page->to()->findChildren<QLabel*>().isEmpty(), false);
    }

    // The emulator runs another model than the file needs; a file click doesn't change a side.
    void a_file_the_emulator_cannot_take() {
#ifndef Q_OS_UNIX
        QSKIP("the model is known by its serial port, a pseudo-terminal");
#endif
        emulator();
        choose({"low.asm"});
        QVERIFY(!place(To, "Emulator")->isEnabled());
        QCOMPARE(place(To, "Emulator")->toolTip(), "Calc-U-1600 runs a PC-1600: switch it to the PC-1403 first");
        choose({"globe.bas"});
        go(To, "Emulator");
        click("low.asm");
        QVERIFY(place(To, "Emulator")->isChecked());
        QCOMPARE(outcome(), "Calc-U-1600 runs a PC-1600: switch it to the PC-1403 first.");
        QVERIFY(!go()->isEnabled());
        click("mon.asm");
        QVERIFY2(go()->isEnabled(), qPrintable(outcome()));
    }

    // Files for a computer without a disk drive.
    void no_drive() {
        image();
        choose({"passes.asm"});
        QVERIFY(!place(To, "Floppy image")->isEnabled());
        QCOMPARE(place(To, "Floppy image")->toolTip(), "The PC-1500 has no disk drive");
        QVERIFY(!checkBox("Host drive rules")->isEnabled());
        choose({"mon.asm"});
        QVERIFY(place(To, "Floppy image")->isEnabled() && checkBox("Host drive rules")->isEnabled());
        go(To, "Floppy image");
        QVERIFY(go()->isEnabled());
        choose({"mon.asm", "passes.asm"});
        QVERIFY(!go()->isEnabled());
        QCOMPARE(outcome(), "The PC-1500 has no disk drive.");
    }

    // The last side that was picked wins; the other one comes back.
    void the_other_side_falls_back() {
        go(To, "Pocket computer");
        page->pick(From, Where::Pocket);
        settle();
        QVERIFY(place(To, "Folder")->isChecked());
        go(From, "Folder");
        QVERIFY(place(To, "Pocket computer")->isChecked());
    }

    // ── The channel ───────────────────────────────────────────────────────

    // D36: it never changes a side, and goes back to the target's default when that changes.
    void the_channel_is_reset_with_the_target() {
        click("hello.bas");
        go(To, "Pocket computer");
        QCOMPARE(carriers(), (QStringList{"serial*(d)", "audio", "interface!", "manager"}));
        QCOMPARE(computer()->currentText(), "PC-1600");
        carry("audio");
        QCOMPARE(carriers(), (QStringList{"serial(d)", "audio*", "interface!", "manager"}));
        QCOMPARE(computer()->currentText(), "PC-1600");
        QVERIFY(page->channel()->made().isEmpty());
        // Another file for the same computer keeps it, another computer doesn't.
        click("globe.bas");
        QCOMPARE(carriers()[1], "audio*");
        click("low.asm");
        QCOMPARE(computer()->currentText(), "PC-1403");
        QCOMPARE(carriers(), (QStringList{"serial!", "audio", "interface*(d)"}));
        QCOMPARE(page->channel()->made(), "Carried by: Disk drive X:, the default for the PC-1403");
        carry("audio");
        QVERIFY(page->channel()->made().isEmpty());
        click("hello.bas");
        QCOMPARE(carriers(), (QStringList{"serial*(d)", "audio", "interface!", "manager"}));
        // By the list of the computers, and by the place.
        carry("audio");
        pick(computer(), computer()->findText("PC-1500"));
        QCOMPARE(carriers()[0], "serial*(d)");
        carry("audio");
        go(To, "Folder");
        go(To, "Pocket computer");
        QCOMPARE(carriers()[0], "serial*(d)");
    }

    void the_default_is_that_of_the_settings() {
        library::useSettings("device = pc1600\npc1600.link = audio, serial\n");
        click("hello.bas");
        go(To, "Pocket computer");
        QCOMPARE(carriers(), (QStringList{"serial", "audio*(d)", "interface!", "manager"}));
    }

    // D37
    void the_run_address_can_follow() {
        for (const bool device : {false, true}) {
            QPushButton* move = page->findChild<QPushButton*>("moveRun");
            choose({"mon.asm"});
            if (device) go(To, "Pocket computer");
            QCOMPARE(load()->text() + ' ' + run()->text(), "C100 C100");
            QVERIFY(!move->isVisible());
            type("Load address", "D000");
            QVERIFY(move->isVisible());
            QCOMPARE(run()->text(), "C100");   // only by the button
            QVERIFY2(command().contains("--start-address D000") && !command().contains("--run-address D000"), qPrintable(command()));
            move->click();
            settle();
            QVERIFY(!move->isVisible());
            QCOMPARE(run()->text(), "D000");
            QVERIFY2(command().contains("--start-address D000 --run-address D000"), qPrintable(command()));
            // Not when the run address was changed by hand.
            type("Run address", "D004");
            QVERIFY(!move->isVisible());
            type("Load address", "C100");
            type("Run address", "C100");
            QVERIFY(!move->isVisible() && !command().contains("address"));
        }
        // Nor when they weren't the same.
        write(at("progs/two.asm"), ".cpu z80\n.machine pc1600\n.org 0xC100\n.entry go\nnop\ngo: ret\n");
        page->from()->tree()->reload();
        choose({"two.asm"});
        type("Load address", "D000");
        QVERIFY(!page->findChild<QPushButton*>("moveRun")->isVisible());
    }

    // ── Selecting ─────────────────────────────────────────────────────────

    void one_file_for_a_device() {
        click("clock.bas");
        click("maze.bas");
        click("globe.bas");
        QCOMPARE(selected(), (QStringList{"clock.bas", "globe.bas", "maze.bas"}));
        const int column = page->from()->tree()->columnViewportPosition(FileModel::Name);
        go(To, "Pocket computer");
        QCOMPARE(selected(), QStringList{"globe.bas"});   // the one clicked last
        QCOMPARE(page->from()->tree()->columnViewportPosition(FileModel::Name), column);
        click("hello.bas");
        QCOMPARE(selected(), QStringList{"hello.bas"});
        go(To, "Folder");
        QCOMPARE(selected(), (QStringList{"clock.bas", "globe.bas", "maze.bas"}));
    }

    // ── Keyboard, and what stays in place ─────────────────────────────────

    // D34: From, To, Channel, main button.
    void tab_order() {
        for (const char* to : {"Folder", "Pocket computer"}) {
            choose({"hello.bas"});
            go(To, to);
            QTest::qWait(20);
            const QWidget* parts[] = {page->from(), page->to(), page->channel(), page->bottom()};
            QList<int> seen;
            QWidget* first = place(From, "Folder");
            QWidget* w = first;
            QWidget* inBottom = nullptr;
            do {
                if (w->isVisible() && w->isEnabled() && (w->focusPolicy() & Qt::TabFocus))
                    for (int i = 0; i < 4; ++i)
                        if (parts[i]->isAncestorOf(w)) {
                            if (seen.isEmpty() || seen.last() != i) seen.append(i);
                            if (i == 3 && !inBottom) inBottom = w;
                        }
                w = w->nextInFocusChain();
            } while (w != first);
            QCOMPARE(seen, (QList<int>{0, 1, 2, 3}));
            QCOMPARE(inBottom, go());
        }
    }

    // Within a pair no control moves, whatever is selected, chosen or running.
    void nothing_moves() {
        const auto where = [&] {
            QTest::qWait(20);
            QStringList s;
            for (QWidget* w : std::initializer_list<QWidget*>{go(), press("Dry run"), load(), run(), page->from()->tree(), checkBox("Host"),
                                                              press("⇄"), named<QLineEdit>("The same as a command of sde")}) {
                const QPoint p = w->mapTo(page, QPoint());
                s.append(QString("%1 %2 %3 %4").arg(p.x()).arg(p.y()).arg(w->width()).arg(w->isVisible()));
            }
            return s;
        };
        const QStringList files{"hello.bas", "mon.asm", "prog.bin", "low.asm", "moon-landing.txt", "passes.asm"};
        for (const char* to : {"Folder", "Pocket computer"}) {
            choose({});
            go(To, to);
            // Another computer can have another number of channels, and drive X: a switch.
            QHash<QString, QStringList> first;
            const auto kind = [&] { return QString("%1 %2").arg(carriers().size()).arg(press("Serve the whole")->isVisibleTo(page)); };
            for (const QString& f : files) {
                choose({f});
                const QStringList before = first.value(kind(), where());
                first.insert(kind(), before);
                QVERIFY2(where() == before, qPrintable(f + " to " + to + ": " + where().join(", ") + " was " + before.join(", ")));
                if (!strcmp(to, "Folder")) continue;
                for (const char* link : {"serial", "audio"}) {
                    if (!carrier(link)->isEnabled()) continue;
                    carry(link);
                    if (!first.contains(kind())) first.insert(kind(), where());
                    QVERIFY2(where() == first[kind()], qPrintable(f + " by " + link));
                }
            }
        }
    }

    // The smallest window: nothing overlaps or is cut off, in no pair and in both appearances.
    void small_and_dark() {
        emulator();
        image();
        window->resize(window->minimumSize());
        const auto check = [&](const char* what) {
            // The names of the files can be read.
            const FileTree* t = page->from()->tree();
            if (t->isVisible()) QVERIFY(t->columnWidth(FileModel::Name) >= 80);   // "globe.bas"
            QTest::qWait(20);
            QCOMPARE(window->size(), window->minimumSize());
            QVERIFY2(page->minimumSizeHint().height() <= page->height() && page->minimumSizeHint().width() <= page->width(),
                     qPrintable(QString("%1: %2x%3 in %4x%5").arg(what).arg(page->minimumSizeHint().width()).arg(page->minimumSizeHint().height())
                                    .arg(page->width()).arg(page->height())));
            const QList<QWidget*> parts{page->from(), page->channel(), page->to(), page->bottom()};
            for (QWidget* p : parts) {
                QList<QWidget*> in;
                for (QWidget* w : p->findChildren<QWidget*>())
                    if (w->isVisible() && (qobject_cast<QAbstractButton*>(w) || qobject_cast<QLabel*>(w) || qobject_cast<QComboBox*>(w)
                                           || (qobject_cast<QLineEdit*>(w) && !qobject_cast<QComboBox*>(w->parentWidget()))))
                        in.append(w);
                for (QWidget* a : in)
                    for (QWidget* b : in)
                        if (a < b && a->parentWidget() == b->parentWidget() && a->geometry().intersects(b->geometry()))
                            QFAIL(qPrintable(QString("%1: %2 and %3 overlap").arg(what, a->accessibleName() + a->objectName(), b->accessibleName() + b->objectName())));
            }
            for (auto* area : page->findChildren<QScrollArea*>())
                if (area->isVisible()) QVERIFY2(area->widget()->minimumSizeHint().width() <= area->viewport()->width(),
                                                 qPrintable(QString("%1: %2 in %3, %4").arg(what).arg(area->widget()->minimumSizeHint().width()).arg(area->viewport()->width()).arg(area->objectName())));
        };
        for (const bool dark : {false, true}) {
            theme::setDark(*qApp, dark);
            choose({"globe.bas"});
            check("convert");
            go(To, "Floppy image");
            check("floppy");
            go(To, "Pocket computer");
            check("send");
            shot(dark ? "B-small-dark" : "B-small");
            go(To, "Emulator");
            check("load");
            go(To, "Folder");
            go(From, "Pocket computer");
            check("receive");
            go(From, "Folder");
        }
        theme::setDark(*qApp, false);
    }

    // ── The design's screens ──────────────────────────────────────────────

    void screens_convert() {
        write(at("out/maze.bbas"), "mine");
        write(at("out/notes.txt"), "Notes.\n");
        page->to()->tree()->reload();
        click("clock.bas");
        click("globe.bas");
        click("maze.bas");
        QCOMPARE(go()->text(), "Convert 2 files");
        QCOMPARE(outcome(), "1 of 3 would be refused: see the right.");
        shot("A");
        image();
        choose({"mon.asm"});
        go(To, "Floppy image");
        shot("G");
        go()->click();
        settle();
        QVERIFY2(outcome().startsWith("1 converted"), qPrintable(outcome()));
        choose({"hello.bas"});
        go()->click();
        settle();
        go(To, "Folder");
        go(From, "Floppy image");
        QTRY_VERIFY(!page->from()->tree()->model()->index(1, FileModel::Holds).data().toString().isEmpty());
        click("HELLO.BAS");
        click("MON.BIN");
        QCOMPARE(go()->text(), "Convert 2 files");
        shot("I");
    }

    void screens_devices() {
        write(at("out/globe.bas"), "10 CLS\n");
        page->to()->tree()->reload();
        click("globe.bas");
        go(To, "Pocket computer");
        QVERIFY(go()->isEnabled());
        shot("B");
        theme::setDark(*qApp, true);
        shot("B-dark");
        theme::setDark(*qApp, false);
        go(To, "Folder");
        go(From, "Pocket computer");
        pick(computer(From), computer(From)->findText("PC-1500"));
        carry("audio");
        shot("C");
        go(From, "Folder");
        click("low.asm");
        go(To, "Pocket computer");
        page->setWhole(true);
        settle();
        QVERIFY(go()->isEnabled());
        shot("F");
    }

    void screens_emulator() {
        emulator();
        click("mon.asm");
        go(To, "Emulator");
        type("Load address", "D000");
        shot("D");
        theme::setDark(*qApp, true);
        shot("D-dark");
        theme::setDark(*qApp, false);
        click("prog.bin");
        QVERIFY(!go()->isEnabled());
        QCOMPARE(go()->toolTip(), "Give the load address first");
        shot("E");
        click("globe.bas");
        go()->click();
        settle();
        shot("H-loaded");
    }
};

QTEST_MAIN(PlacesTest)
#include "places_test.moc"
