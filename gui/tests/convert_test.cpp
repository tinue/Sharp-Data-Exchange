// Files to files, and a folder as the disk drive X:, end to end.
#include <QAbstractTextDocumentLayout>
#include <QFileDialog>
#include <QInputDialog>
#include <QMenu>
#include <QTextBlock>

#include "FakeInterface.hpp"
#include "Screen.hpp"

class ConvertTest : public Screen {
    Q_OBJECT
    QString in(const QString& n) const { return dir->filePath("in/" + n); }
    QString out(const QString& n) const { return dir->filePath("out/" + n); }
    // The folder at the left as the whole drive X:.
    void drive() {
        go(To, "Pocket computer");
        pick(computer(), computer()->findText("PC-1403"));
        press("Serve the whole folder")->click();
        settle();
        QVERIFY(page->whole());
    }
    void plugged(const QStringList& interfaces) { connected({{"interfaces", QJsonArray::fromStringList(interfaces)}}); }
    QString driveCommand(const Place& p) const { return library::command({{"drive", QJsonObject{{"x", p.address()}}}}); }
    // The folder at the right as the last word of a command, as this system's shell takes it.
    QString intoOut() const {
        const QString start = "sde convert a ";
        const QString c = library::command({{"convert", QJsonArray{QJsonObject{{"input", "a"}, {"dir", at("out")}}}}});
        if (!c.startsWith(start)) qFatal("not a conversion: %s", qPrintable(c));
        return c.mid(start.size() - 1);
    }
    void editName(const QString& from, const QString& to) {
        auto* m = page->to()->tree()->model();
        for (int i = 0; i < m->rowCount(); ++i) {
            const QModelIndex n = m->index(i, FileModel::Name);
            if (n.data().toString() != from) continue;
            if (!(n.flags() & Qt::ItemIsEditable)) qFatal("%s can't be edited", qPrintable(from));
            m->setData(n, to, Qt::EditRole);
            QCoreApplication::processEvents();   // it is delivered later
            settle();
            return;
        }
        qFatal("no row %s", qPrintable(from));
    }

private slots:
    void initTestCase() {
        library::useSettings("");
        library::pretendConnected({});
        theme::apply(*qApp);
        theme::setDark(*qApp, false);
    }

    void init() {
        dir = std::make_unique<QTemporaryDir>();
        QDir(dir->path()).mkdir("in");
        QDir(dir->path()).mkdir("out");
        write(in("hello.bas"), "10 PRINT \"HELLO\"\n20 GOTO 10\n");
        write(in("mon.asm"), ".cpu sc61860\n.machine pc1403\n.org 0xE030\n.entry go\ngo: lia 1\nrtn\n");
        write(in("bad.asm"), ".cpu sc61860\n.machine pc1403\n.org 0xE030\nlia Y\n");
        write(in("prog.bin"), QByteArray("\x02\x01\x03\x00\x37\x02\x05", 7));
        write(in("notes.txt"), "Some notes.\n");
        open(at("in"), at("out"));
    }
    void cleanup() {
        window.reset();
        library::pretendConnected({});
    }

    // ── The list with the subfolders ──────────────────────────────────────

    QStringList listed() const {
        QStringList s;
        const auto* m = page->from()->tree()->model();
        for (int i = 0; i < m->rowCount(); ++i) s.append(m->index(i, FileModel::Name).data().toString());
        return s;
    }
    static QStringList shown(QStringList names) {   // with the separators of this system
        for (QString& n : names) n = shownPath(n);
        return names;
    }
    void folders() {
        for (const char* d : {"tree/a/deep", "tree/b/deep", "tree/1/2/3/4/5/6"}) QDir(dir->path()).mkpath(d);
        write(at("tree/z.bas"), "10 CLS\n");
        write(at("tree/readme.md"), "Not for a pocket computer.\n");
        write(at("tree/a/one.BBAS"), "10 CLS\n");
        write(at("tree/b/one.asm"), "rtn\n");
        write(at("tree/a/deep/x.bas"), "10 CLS\n");
        write(at("tree/b/deep/y.bas"), "10 CLS\n");
        write(at("tree/1/2/3/4/5/five.bas"), "10 CLS\n");
        write(at("tree/1/2/3/4/5/6/six.bas"), "10 CLS\n");
        page->setFolder(From, at("tree"));
        settle();
    }

private slots:
    void subfolders_level_by_level() {
        folders();
        const QStringList all = shown({"z.bas", "a/one.BBAS", "b/one.asm", "a/deep/x.bas", "b/deep/y.bas", "1/2/3/4/5/five.bas"});
        QCOMPARE(listed(), all);
        shot("subfolders");
        page->setLimits(5, 4);
        settle();
        QCOMPARE(listed(), all.first(4));   // a part of the second level
        QVERIFY(page->from()->tree()->missing().startsWith("Only the first 4 files"));
        // A selected file isn't pushed out by one that comes in before it.
        choose({"a/deep/x.bas"});
        write(at("tree/new.bas"), "10 CLS\n");
        page->from()->tree()->reload();
        settle();
        QCOMPARE(listed(), shown({"new.bas", "z.bas", "a/one.BBAS", "b/one.asm", "a/deep/x.bas"}));
        QCOMPARE(page->from()->tree()->chosen().size(), 1);
        page->from()->tree()->clearSelection();
        page->setLimits(0, 20);
        settle();
        QCOMPARE(listed(), QStringList({"new.bas", "z.bas"}));
        QVERIFY(page->from()->tree()->missing().isEmpty());
    }

    void all_files() {
        folders();
        page->setLimits(5, 3);
        filter("*");
        QCOMPARE(listed(), shown({"readme.md", "z.bas", "a/one.BBAS"}));   // the limit stays
        filter("");
        QCOMPARE(listed(), shown({"z.bas", "a/one.BBAS", "b/one.asm"}));
        // One that is opened is shown whatever it is called.
        page->setFile(at("tree/readme.md"));
        settle();
        QVERIFY(listed().contains("readme.md"));
        QCOMPARE(page->from()->tree()->chosen().size(), 1);
        // The user's own endings count.
        library::useSettings("ext.md = basic\n");
        page->setFolder(From, at("in"));
        page->setFolder(From, at("tree"));
        settle();
        QCOMPARE(listed().first(), "readme.md");
        library::useSettings("");
    }

    // D41: which files are shown is typed.
    void a_filter() {
        folders();
        const auto* tree = page->from()->tree();
        auto* field = named<QLineEdit>("From: which files are shown");
        QCOMPARE(tree->counted(), "6 of 7 files");
        filter("X.*");
        QCOMPARE(listed(), shown({"a/deep/x.bas"}));   // the name counts, not the folder
        QCOMPARE(tree->counted(), "1 of 7 files");
        shot("filter");
        page->setLimits(5, 1);   // only what matches counts for the limit
        QCOMPARE(listed(), shown({"a/deep/x.bas"}));
        page->setLimits(5, 20);
        filter("*.asm, *.MD");
        QCOMPARE(listed(), shown({"readme.md", "b/one.asm"}));
        filter("nothing");
        QVERIFY(listed().isEmpty());
        QCOMPARE(tree->missing(), "No file matches nothing");

        // While it is typed the selection isn't lost; one that isn't shown in the end is.
        filter("");
        choose({"z.bas", "b/one.asm"});
        field->setFocus();
        QTest::keyClicks(field, "*.b");
        QTRY_VERIFY(tree->files().isEmpty());
        QVERIFY(tree->chosen().isEmpty());
        QTest::keyClicks(field, "as");
        QTRY_COMPARE(tree->chosen().size(), 1);
        QTest::keyClick(field, Qt::Key_Return);
        settle();
        QCOMPARE(tree->chosen().size(), 1);
        filter("");
        QCOMPARE(tree->chosen().size(), 1);
        QCOMPARE(tree->chosen().first().name, "z.bas");

        // Escape ends it. Another folder keeps it.
        filter("one");
        QCOMPARE(tree->fileCount(), 2);
        page->setFolder(From, at("in"));
        settle();
        QCOMPARE(field->text(), "one");
        QCOMPARE(tree->fileCount(), 0);
        QTest::keyClick(field, Qt::Key_Escape);
        settle();
        QVERIFY(field->text().isEmpty() && tree->fileCount() > 0);

        // Drive X: has all files; afterwards the filter is back.
        const int all = int(QDir(at("in")).entryList(QDir::Files).size());
        filter("hello.*");
        QCOMPARE(tree->fileCount(), 1);
        drive();
        QVERIFY(!field->isEnabled() && field->text().isEmpty());
        QCOMPARE(tree->fileCount(), all);
        press("Transfer one file")->click();
        settle();
        QVERIFY(field->isEnabled());
        QCOMPARE(tree->fileCount(), 1);
    }

    // The menu: the usual files, all, and those used last, the latest first.
    void the_filters_used_last() {
        folders();
        filter("*.asm");
        filter("x");
        QStringList entries;
        QTimer::singleShot(0, this, [&] {
            auto* menu = qobject_cast<QMenu*>(QApplication::activePopupWidget());
            QVERIFY(menu);
            for (const QAction* a : menu->actions())
                if (!a->isSeparator()) entries.append(a->text() + (a->isChecked() ? "*" : ""));
            menu->setActiveAction(menu->actions().last());
            QTest::keyClick(menu, Qt::Key_Return);
        });
        named<QPushButton>("From: filters")->click();
        settle();
        QCOMPARE(entries, (QStringList{"Sharp files", "All files", "x*", "*.asm"}));
        QCOMPARE(named<QLineEdit>("From: which files are shown")->text(), "*.asm");
        QCOMPARE(listed(), shown({"b/one.asm"}));
    }

    void a_filter_on_a_floppy() {
        const QString image = out("F.floppy.yaml");
        library::drive({{"create", image}});
        page->setImage(To, image, 0);
        choose({"hello.bas", "notes.txt"});
        go()->click();
        settle();
        page->setImage(From, image, 0);
        settle();
        const int all = page->from()->tree()->fileCount();
        QVERIFY(all >= 2);
        filter("*.bas");
        QCOMPARE(page->from()->tree()->fileCount(), 1);
        QCOMPARE(page->from()->tree()->counted(), QString("1 of %1 files").arg(all));
    }

    // They go to the target itself, and two of one name don't replace each other.
    void files_of_subfolders() {
        folders();
        write(at("tree/b/x.bas"), "10 CLS\n");
        page->from()->tree()->reload();
        choose({"b/x.bas", "a/deep/x.bas"});
        pick("tokenize");
        QVERIFY2(outcome().startsWith("1 of 2"), qPrintable(outcome()));
        choose({"a/deep/x.bas"});
        go()->click();
        settle();
        QVERIFY(QFile::exists(out("x.bbas")));
        QCOMPARE(page->from()->tree()->chosen().size(), 1);
    }

    // The home folder is where the application starts: only its own files.
    void not_below_home() {
        folders();
        const QByteArray home = qgetenv("HOME");
        qputenv("HOME", at("tree").toUtf8());
        const bool moved = QDir::homePath() == at("tree");   // not on Windows
        page->from()->tree()->reload();
        const QStringList files = listed();
        qputenv("HOME", home);
        if (!moved) QSKIP("the home folder is not from HOME");
        QCOMPARE(files, QStringList{"z.bas"});
        QVERIFY(page->from()->tree()->missing().startsWith("Subfolders are not searched"));
    }

    void nothingSelected() {
        QVERIFY(offered().isEmpty());
        QVERIFY(!go()->isEnabled());
        auto* m = page->from()->tree()->model();
        QCOMPARE(m->rowCount(), 5);
        QTRY_COMPARE(m->index(1, FileModel::Holds).data().toString(), QString("BASIC listing"));
        QTRY_COMPARE(m->index(4, FileModel::Last).data().toString(), QString("needs address"));
        shot("nothing-selected");
    }

    void convertsAListing() {
        choose({"hello.bas"});
        QCOMPARE(offered().first(), QString("tokenize"));
        QCOMPARE(states(), QStringList{"hello.bbas new"});
        QVERIFY2(command().startsWith("sde convert ") && command().endsWith(intoOut()), qPrintable(command()));
        QVERIFY(!QFile::exists(out("hello.bbas")));
        shot("listing");
        go()->click();
        settle();
        QVERIFY2(QFile::exists(out("hello.bbas")), qPrintable(said()));
        QVERIFY2(said().startsWith("Converted "), qPrintable(said()));
        QCOMPARE(states(), QStringList{"hello.bbas written"});
        QVERIFY(!go()->isEnabled());
        shot("listing-written");
    }

    void aPocketComputerCanBeChosen() {
        choose({"hello.bas"});
        auto* machine = named<QComboBox>("For");
        QVERIFY(machine->isEnabled());
        QCOMPARE(machine->currentText(), QString("PC-1500"));
        machine->setCurrentIndex(machine->findText("PC-1403"));
        emit machine->activated(machine->currentIndex());
        settle();
        QCOMPARE(states(), QStringList{"hello.tap new"});
        QVERIFY(command().contains(" -d pc1403 "));
        // A file that names its computer decides for it.
        choose({"hello.bas", "mon.asm"});
        QVERIFY(!named<QComboBox>("For")->isEnabled());
    }

    void anExistingFileIsRefusedUntilReplacingIsOn() {
        write(out("hello.bbas"), "mine");
        page->to()->tree()->reload();
        choose({"hello.bas"});
        QCOMPARE(states(), QStringList{"hello.bbas refused"});
        QVERIFY(!go()->isEnabled());
        QVERIFY(command().isEmpty());
        for (auto* c : page->findChildren<QCheckBox*>())
            if (c->text().startsWith("Replace")) c->click();
        settle();
        QCOMPARE(states(), QStringList{"hello.bbas replaces"});
        shot("replaces");
        QCOMPARE(read(out("hello.bbas")), QByteArray("mine"));
        go()->click();
        settle();
        QVERIFY(read(out("hello.bbas")) != "mine");
    }

    void aFileThatAppearsAfterThePreviewIsNotReplaced() {
        choose({"hello.bas"});
        write(out("hello.bbas"), "mine");
        go()->click();
        settle();
        QCOMPARE(read(out("hello.bbas")), QByteArray("mine"));
        QVERIFY2(said().startsWith("Failed: "), qPrintable(said()));
    }

    void theSourcesAddressesCanBeOverridden() {
        choose({"mon.asm"});
        QCOMPARE(offered().first(), QString("assemble"));
        QCOMPARE(load()->text(), QString("E030"));
        QVERIFY(run()->isEnabled());
        QVERIFY(!command().contains("address"));
        load()->setFocus();
        load()->selectAll();
        QTest::keyClicks(load(), "E100");
        settle();
        QVERIFY2(command().contains("--start-address E100"), qPrintable(command()));
        shot("override");
        pick("tape");
        QVERIFY(!run()->isEnabled());
        QCOMPARE(load()->text(), QString("E100"));
        // The copy shows the source's own; what was typed comes back.
        pick("copy");
        QVERIFY(!load()->isEnabled());
        QCOMPARE(load()->text(), QString("E030"));
        pick("tape");
        QCOMPARE(load()->text(), QString("E100"));
        QCOMPARE(states(), QStringList{"mon.wav new"});
    }

    void bytesNeedALoadAddress() {
        choose({"prog.bin"});
        QVERIFY(!go()->isEnabled());
        QVERIFY2(outcome().contains("give the load address"), qPrintable(outcome()));
        QCOMPARE(go()->toolTip(), "Give the load address first");
        shot("needs-address");
        QTest::keyClicks(load(), "38C5");
        settle();
        QCOMPARE(states(), QStringList{"prog.ce158.bin new"});
        QTest::keyClicks(load(), "X");
        settle();
        QVERIFY(!go()->isEnabled());
    }

    void aSourceWithAMistakeShowsIt() {
        choose({"bad.asm"});
        QCOMPARE(offered(), QStringList{"copy"});
        QVERIFY2(said().contains("    bad.asm:4:5: error:"), qPrintable(said()));
        shot("mistake");
    }

    void aFloppyFileNamesItsHeader() {
        // SAVE M on a PC-1360: load 8030, run 8030.
        write(in("CHANGER.BIN"), QByteArray("\xFF\x30\x00\x00\x10\x03\x00\x00\x30\x80\x00\x30\x80\x00\x00\x0F\x02\x01\x37", 19));
        page->from()->tree()->reload();
        choose({"CHANGER.BIN"});
        QCOMPARE(offered().first(), QString("strip-header"));
        QVERIFY2(said().startsWith("CHANGER.BIN: PC-1360 machine code, CE-140F header"), qPrintable(said()));
        shot("floppy-file");
        pick("copy");
        QCOMPARE(load()->text() + ' ' + run()->text(), QString("8030 8030"));
        QVERIFY(!load()->isEnabled() && !run()->isEnabled());
        shot("floppy-copy");
    }

    void ontoAHostDrive() {
        write(out("long-name.bas"), "10 CLS\n");
        write(out("HELLO.BAS"), "mine");
        page->to()->tree()->reload();
        choose({"hello.bas"});
        auto* host = checkBox("Host drive rules");
        host->click();
        settle();
        QCOMPARE(offered(), (QStringList{"save", "save-ascii", "copy"}));
        QCOMPARE(states(), (QStringList{"HELLO.BAS refused", "long-name.bas unreadable"}));
        checkBox("Replace existing files")->click();
        settle();
        QCOMPARE(states(), (QStringList{"HELLO.BAS replaces", "long-name.bas unreadable"}));
        QVERIFY2(said().contains("store as SAVE → HELLO.BAS"), qPrintable(said()));
        QVERIFY2(command().contains(" --force host:") && command().endsWith("out:"), qPrintable(command()));
        shot("host-drive");
        go()->click();
        settle();
        QVERIFY2(read(out("HELLO.BAS")).startsWith(QByteArray("\xFF\x10", 2)), qPrintable(said()));
        // The copy is sde's --raw.
        choose({"notes.txt"});
        pick("copy");
        QVERIFY2(command().contains(" --raw "), qPrintable(command()));
        // A folder again.
        host->click();
        settle();
        QVERIFY(offered().contains("copy") && command().isEmpty());
        QCOMPARE(states(), QStringList{"notes.txt new"});
    }

    void aNameTheDriveCantHave() {
        write(in("much-too-long.bas"), "10 PRINT 1\n");
        page->from()->tree()->reload();
        checkBox("Host drive rules")->click();
        choose({"hello.bas", "much-too-long.bas"});
        QCOMPARE(offered().first(), QString("save"));
        QCOMPARE(states(), (QStringList{"HELLO.BAS new", "MUCH-TOO.BAS new"}));
        QVERIFY2(said().contains("MUCH-TOO.BAS (proposed"), qPrintable(said()));
        QVERIFY2(command().contains("much-too-long.bas host:") && command().endsWith(":MUCH-TOO.BAS"), qPrintable(command()));
        shot("proposed");
        editName("MUCH-TOO.BAS", "long.bas");
        QCOMPARE(states(), (QStringList{"HELLO.BAS new", "LONG.BAS new"}));
        QVERIFY(!said().contains("proposed"));
        // One that can't be is refused, and can be edited again.
        editName("LONG.BAS", "still-too-long.bas");
        QCOMPARE(states(), (QStringList{"HELLO.BAS new", "still-too-long.bas refused"}));
        editName("still-too-long.bas", "hello.bas");
        QCOMPARE(states(), (QStringList{"HELLO.BAS new", "HELLO.BAS refused"}));
        // Nothing: the proposal again.
        auto* m = page->to()->tree()->model();
        m->setData(m->index(1, FileModel::Name), "", Qt::EditRole);
        QCoreApplication::processEvents();
        settle();
        QCOMPARE(states(), (QStringList{"HELLO.BAS new", "MUCH-TOO.BAS new"}));
        editName("MUCH-TOO.BAS", "long.bas");
        go()->click();
        settle();
        QVERIFY(QFile::exists(out("HELLO.BAS")) && QFile::exists(out("LONG.BAS")));
    }

    void proposalsDontCollide() {
        write(in("CHANGER1360.bas"), "10 PRINT 1\n");
        write(in("CHANGER1403.bas"), "10 PRINT 2\n");
        write(in("CHANGER2.bas"), "10 PRINT 3\n");
        page->from()->tree()->reload();
        checkBox("Host drive rules")->click();
        choose({"CHANGER1360.bas", "CHANGER1403.bas", "CHANGER2.bas"});
        QCOMPARE(states(), (QStringList{"CHANGER2.BAS new", "CHANGER1.BAS new", "CHANGER3.BAS new"}));
    }

    void anyTargetNameCanBeChanged() {
        choose({"hello.bas"});
        const QString usual = states().first();
        editName(usual.section(' ', 0, 0), "mine.bbas");
        QCOMPARE(states(), QStringList{"mine.bbas new"});
        QVERIFY2(command().endsWith("mine.bbas"), qPrintable(command()));
        // Another conversion has its own name, and this one is kept.
        pick("copy");
        QCOMPARE(states(), QStringList{"hello.bas new"});
        editName("hello.bas", "copy.bas");
        go()->click();
        settle();
        QCOMPARE(read(out("copy.bas")), read(in("hello.bas")));
        pick("tokenize");
        QCOMPARE(states(), QStringList{"mine.bbas new"});

        // While the name is edited the list stays; Convert takes the name first.
        auto* t = page->to()->tree();
        for (int i = 0; i < t->model()->rowCount(); ++i)
            if (t->model()->index(i, FileModel::Name).data() == "mine.bbas") t->setCurrentIndex(t->model()->index(i, 0));
        t->editName();
        auto* e = named<QLineEdit>("Name in the target");
        QCOMPARE(e->text(), QString("mine.bbas"));
        write(out("other.txt"), "x");
        t->reload();
        settle();
        e->setText("yours.bbas");
        shot("editing");
        go()->click();
        QCoreApplication::processEvents();
        settle();
        QVERIFY(!QFile::exists(out("yours.bbas")));
        QCOMPARE(states(), QStringList{"yours.bbas new"});
        QCOMPARE(t->fileCount(), 2);
        go()->click();
        settle();
        QVERIFY(QFile::exists(out("yours.bbas")));
        QCOMPARE(states(), QStringList{"yours.bbas written"});

        // Files that are there aren't part of the plan.
        for (int i = 0; i < t->model()->rowCount(); ++i)
            QVERIFY(!(t->model()->index(i, FileModel::Name).flags() & Qt::ItemIsEditable));
    }

    void anUnreadableFileGetsAProposal() {
        // The window of the pictures isn't shown, so it can't be the active one.
        if (qEnvironmentVariableIsSet("SDE_GUI_SHOTS")) QSKIP("not while taking pictures");
        write(out("39chars.pc1600.bin"), "x");
        page->to()->tree()->reload();
        checkBox("Host drive rules")->click();
        settle();
        auto* m = page->to()->tree()->model();
        QCOMPARE(m->index(0, FileModel::Name).data().toString(), QString("39chars.pc1600.bin"));
        QVERIFY(!(m->index(0, FileModel::Name).flags() & Qt::ItemIsEditable));
        // Rename, with its dialog.
        window->activateWindow();
        QVERIFY(QTest::qWaitForWindowActive(window.get()));
        page->to()->tree()->setFocus();
        page->to()->tree()->setCurrentIndex(m->index(0, 0));
        QCOMPARE(page->active(), page->to()->tree());
        QTimer::singleShot(0, this, [&] {
            auto* d = qobject_cast<QInputDialog*>(QApplication::activeModalWidget());
            QVERIFY(d);
            QCOMPARE(d->textValue(), QString("39CHARS.BIN"));
            d->accept();
        });
        page->rename();
        settle();
        QVERIFY(QFile::exists(out("39CHARS.BIN")));
        QCOMPARE(states(), QStringList{});
    }

    void aComputerWithoutADrive() {
        // A PC-1500 program: CE-158 header.
        choose({"hello.bas"});
        QVERIFY(offered().contains("tokenize"));
        auto* machine = named<QComboBox>("For");
        const int pc1500 = machine->findData("pc1500");
        machine->setCurrentIndex(pc1500);
        emit machine->activated(pc1500);
        settle();
        go()->click();
        settle();
        QFile::copy(out("hello.bbas"), in("old.bbas"));
        page->from()->tree()->reload();
        auto* host = checkBox("Host drive rules");
        host->click();
        settle();
        // The listing goes there for another computer, the PC-1500's program not at all.
        machine = named<QComboBox>("For");
        QCOMPARE(machine->findData("pc1500"), -1);
        QVERIFY(machine->findData("pc1600") >= 0);
        choose({"old.bbas"});
        QVERIFY(!host->isEnabled() && !host->isChecked());
        QCOMPARE(host->toolTip(), QString("The PC-1500 has no disk drive"));
        QVERIFY(!page->to()->tree()->place().drive());
        QCOMPARE(offered().first(), QString("list"));
        shot("no-drive");
        // The drive comes back with a file that can go there.
        choose({"notes.txt"});
        QVERIFY(host->isEnabled() && host->isChecked());
        QCOMPARE(offered().first(), QString("sharp-text"));
        choose({"old.bbas"});
        choose({});
        QVERIFY(host->isEnabled() && host->isChecked());
    }

    void aFloppyImage() {
        const QString image = out("P.floppy.yaml");
        QVERIFY(library::drive({{"create", image}})["ok"].toBool());
        page->setImage(To, image, 1);
        settle();
        auto* host = checkBox("Host drive rules");
        QVERIFY(host->isChecked() && !host->isEnabled());
        choose({"hello.bas", "mon.asm", "notes.txt"});
        QCOMPARE(offered(), QStringList{"copy"});
        choose({"hello.bas"});
        QCOMPARE(states(), QStringList{"HELLO.BAS new"});
        QVERIFY2(command().endsWith("P.floppy.yaml:1:"), qPrintable(command()));
        go()->click();
        settle();
        choose({"mon.asm"});
        QCOMPARE(offered(), (QStringList{"assemble", "sharp-text", "copy"}));
        QVERIFY(load()->isEnabled() && run()->isEnabled());
        QVERIFY2(command().contains(" -f binary"), qPrintable(command()));
        go()->click();
        settle();
        QVERIFY2(said().contains("side 1:") && said().contains("bytes free"), qPrintable(said()));
        QCOMPARE(page->to()->tree()->fileCount(), 2);
        shot("floppy-image");

        // And back: the image is the source now.
        page->swap();
        settle();
        QVERIFY(page->from()->tree()->place().floppy());
        QCOMPARE(page->from()->tree()->place().side, 1);
        QTRY_COMPARE(page->from()->tree()->model()->index(1, FileModel::Holds).data().toString(), QString("PC-1403 machine code, CE-140F header"));
        QCOMPARE(page->from()->tree()->fileCount(), 2);
        page->setFolder(To, out(""));
        choose({"HELLO.BAS"});
        QCOMPARE(offered(), (QStringList{"list", "keep", "tape", "copy"}));
        QCOMPARE(states(), QStringList{"HELLO.bas new"});
        shot("from-a-floppy");
        go()->click();
        settle();
#ifdef Q_OS_WIN   // a listing has the system's line ends
        const QByteArray listing = "10 PRINT \"HELLO\"\r\n20 GOTO 10\r\n";
#else
        const QByteArray listing = "10 PRINT \"HELLO\"\n20 GOTO 10\n";
#endif
        QCOMPARE(read(out("HELLO.bas")), listing);
        choose({"MON.BIN"});
        QCOMPARE(load()->text(), QString("E030"));
        pick("copy");
        QVERIFY2(command().contains(" --raw ") && command().endsWith(intoOut()), qPrintable(command()));
        go()->click();
        settle();
        QVERIFY(read(out("MON.BIN")).startsWith("\xFF\x20"));
    }

    void aFullDisk() {
        const QString image = out("F.floppy.yaml");
        library::drive({{"create", image}});
        write(in("a.dat"), QByteArray(30000, 'a'));
        write(in("b.dat"), QByteArray(30000, 'b'));
        write(in("c.dat"), QByteArray(30000, 'c'));
        filter("*");   // .dat isn't an ending of ours
        page->setImage(To, image, 0);
        choose({"a.dat", "b.dat", "c.dat"});
        QCOMPARE(states(), (QStringList{"A.DAT new", "B.DAT new", "C.DAT refused"}));
        QVERIFY(said().contains("no space left on the disk"));
        go()->click();
        settle();
        QCOMPARE(page->to()->tree()->fileCount(), 2);
    }

    void theSettingsHostDriveIsRecognized() {
        library::useSettings("host.ce140f = " + dir->filePath("out") + '\n');
        page->setFolder(To, dir->filePath("in"));
        QVERIFY(!checkBox("Host drive rules")->isChecked());
        page->setFolder(To, dir->filePath("out"));
        const bool on = checkBox("Host drive rules")->isChecked();
        library::useSettings("");
        library::pretendConnected({});
        QVERIFY(on);
    }

    void severalFilesOfferWhatFitsAll() {
        choose({"hello.bas", "notes.txt"});
        QCOMPARE(offered(), QStringList{"copy"});
        QVERIFY(command().isEmpty());
        go()->click();
        settle();
        QCOMPARE(read(out("notes.txt")), read(in("notes.txt")));
        QCOMPARE(read(out("hello.bas")), read(in("hello.bas")));
    }

    void twoFilesThatMakeTheSameOne() {
        write(in("hello.BAS2"), "x");
        write(in("mon.bas"), "10 PRINT 1\n");
        page->from()->tree()->reload();
        choose({"mon.asm", "mon.bas"});
        pick("tape");
        QCOMPARE(states(), (QStringList{"mon.wav new", "mon.wav refused"}));
        QVERIFY2(said().contains("mon.asm already makes mon.wav"), qPrintable(said()));
    }

    void clicksSelectAndTheCheckboxToggles() {
        FileTree* t = page->from()->tree();
        const auto click = [&](int row, int column, Qt::KeyboardModifiers m = {}) {
            QTest::mouseClick(t->viewport(), Qt::LeftButton, m, t->visualRect(t->model()->index(row, column)).center());
            settle();
        };
        const auto names = [&] {
            QStringList s;
            for (const FileRow& r : t->chosen()) s.append(r.name);
            return s;
        };
        click(1, FileModel::Name);
        click(3, FileModel::Holds);
        QCOMPARE(names(), (QStringList{"hello.bas", "notes.txt"}));
        click(4, FileModel::Mark);
        click(1, FileModel::Name);
        QCOMPARE(names(), (QStringList{"notes.txt", "prog.bin"}));
        // The arrows only move, Space toggles.
        t->setFocus();
        QTest::keyClick(t, Qt::Key_Down);
        QCOMPARE(names(), (QStringList{"notes.txt", "prog.bin"}));
        QTest::keyClick(t, Qt::Key_Space);
        QCOMPARE(names(), (QStringList{"mon.asm", "notes.txt", "prog.bin"}));
        // Beside the files, and the context menu's button.
        QTest::mouseClick(t->viewport(), Qt::LeftButton, {}, QPoint(50, t->viewport()->height() - 5));
        QTest::mouseClick(t->viewport(), Qt::RightButton, {}, t->visualRect(t->model()->index(3, 1)).center());
        QCOMPARE(names(), (QStringList{"mon.asm", "notes.txt", "prog.bin"}));
        page->selectNone();
        QVERIFY(names().isEmpty());
        // A range leaves the others, too.
        click(4, FileModel::Name);
        QCOMPARE(names(), QStringList{"prog.bin"});
        click(0, FileModel::Name);
        QCOMPARE(names(), (QStringList{"bad.asm", "prog.bin"}));
        click(2, FileModel::Name, Qt::ShiftModifier);
        QCOMPARE(names(), (QStringList{"bad.asm", "hello.bas", "mon.asm", "prog.bin"}));
        page->selectAll();
        QCOMPARE(names().size(), 5);
        settle();
    }

    void swapAndAnEditedFile() {
        choose({"hello.bas"});
        // The file is edited while it is selected: the conversion takes it as it is now.
        write(in("hello.bas"), "10 PRINT \"A LONGER PROGRAM\"\n");
        go()->click();
        settle();
        QVERIFY(read(out("hello.bbas")).contains("A LONGER PROGRAM"));
        page->swap();
        settle();
        // windows: ok, Qt's paths have / everywhere
        QVERIFY(page->from()->tree()->place().folder.endsWith("/out"));
        QVERIFY(page->from()->tree()->chosen().isEmpty());
        choose({"hello.bbas"});
        QCOMPARE(offered().first(), QString("list"));
        QCOMPARE(states(), QStringList{"hello.bas refused"});
    }

    // The folder as drive X:. What there is to see before it is served.
    void theDriveBeforeItIsServed() {
        choose({"hello.bas"});
        write(in("a long name.bas"), "10 CLS\n");
        page->from()->tree()->reload();
        settle();
        drive();
        QVERIFY(!page->serving());
        QVERIFY(page->from()->tree()->chosen().isEmpty());
        QCOMPARE(page->from()->tree()->unreadable(), 1);
        // It is switched on in the middle, like the SDE Manager; below there is nothing to send.
        QVERIFY(!connector()->isEnabled() && !go()->isVisibleTo(page));   // nothing is plugged in
        QCOMPARE(connector()->text(), "Start drive X:");
        QVERIFY2(note().startsWith("Plug in"), qPrintable(note()));
        QCOMPARE(outcome(), QString());
        QCOMPARE(command(), driveCommand(Place::in(at("in"), true)));
        QVERIFY2(said().contains("5 files, each as it is stored") && said().contains("1 with a name that is not 8.3"), qPrintable(said()));
        QCOMPARE(typed(), QStringList{"FILES \"X:\"\nLOAD \"X:HELLO\"\nSAVE \"X:HELL2\""});
        const auto* m = page->from()->tree()->model();
        QCOMPARE(m->headerData(FileModel::Last, Qt::Horizontal).toString(), "Drive X:");
        QCOMPARE(m->index(0, FileModel::Last).data().toString(), "unreadable");
        QCOMPARE(m->index(2, FileModel::Last).data().toString(), "X:HELLO.BAS");
        // A click selects nothing. What doesn't apply is off, with the reason.
        click("hello.bas");
        QVERIFY(page->from()->tree()->chosen().isEmpty());
        QVERIFY(page->from()->tree()->current());
        QVERIFY(!load()->isVisibleTo(page) && !press("Dry run")->isVisibleTo(page));
        shot("drive-unplugged");
        plugged({"/dev/cu.usbmodem1"});
        QVERIFY(connector()->isEnabled());
        QCOMPARE(command(), driveCommand(Place::in(at("in"), true)));
        plugged({"/dev/cu.usbmodem1", "/dev/cu.usbmodem2"});
        QVERIFY(!connector()->isEnabled());   // which one?
        pick(named<QComboBox>("Interface"), 1);
        QVERIFY2(command().startsWith("sde drive -p ") && command().contains("cu.usbmodem1 host:"), qPrintable(command()));
        // An interface that can't be opened.
        connector()->click();
        QTRY_VERIFY(!page->serving());
        QVERIFY2(outcome().contains("/dev/cu.usbmodem1"), qPrintable(outcome()));
        QVERIFY(connector()->isEnabled());
        // Back: the same file is selected.
        go(To, "Folder");
        QCOMPARE(page->from()->tree()->chosen().size(), 1);
        QCOMPARE(page->from()->tree()->unreadable(), 0);
        QCOMPARE(go()->text(), "Convert 1 file");
        QVERIFY(go()->isVisibleTo(page) && !connector()->isVisibleTo(page));
    }

    // "…" gives a folder or an image, whichever the place is now. (The Mac's own dialog, which
    // offers both at once, isn't there offscreen; the menu is.)
    void aFolderOrAnImageFromOneButton() {
        QVERIFY(library::drive({{"create", in("Disk.floppy.yaml")}})["ok"].toBool());
        drive();
        const auto browse = [&](int entry, const QString& path) {
            QTimer::singleShot(0, this, [=, this] {
                auto* menu = qobject_cast<QMenu*>(QApplication::activePopupWidget());
                QVERIFY(menu);
                QTimer::singleShot(200, this, [=] {
                    auto* d = qobject_cast<QFileDialog*>(QApplication::activeModalWidget());
                    QVERIFY(d);
                    d->findChild<QLineEdit*>()->setText(path);
                    QMetaObject::invokeMethod(d, "accept");
                });
                menu->setActiveAction(menu->actions().at(entry));
                QTest::keyClick(menu, Qt::Key_Return);
            });
            named<QPushButton>("From: choose a folder or a floppy image")->click();
        };
        browse(1, in("Disk.floppy.yaml"));
        settle();
        QVERIFY(place(From, "Floppy image")->isChecked());
        QVERIFY(page->whole());   // the only way for it
        QCOMPARE(command(), driveCommand(Place::on(in("Disk.floppy.yaml"), 0)));
        browse(0, at("in"));
        settle();
        QVERIFY(place(From, "Folder")->isChecked());
        QVERIFY(!page->whole());   // another pair starts with its default
    }

    void aDriveOnAFloppyImage() {
        QVERIFY(library::drive({{"create", in("Disk.floppy.yaml")}})["ok"].toBool());
        page->setImage(From, in("Disk.floppy.yaml"), 1);
        go(To, "Pocket computer");
        pick(computer(), computer()->findText("PC-1403"));   // a PC-1600 takes it onto its own drives
        QCOMPARE(command(), driveCommand(Place::on(in("Disk.floppy.yaml"), 1)));
        QVERIFY2(said().startsWith("Disk, side 1 as drive X:, 0 files"), qPrintable(said()));
        QCOMPARE(carriers(), (QStringList{"serial!", "audio!", "interface*(d)"})); 
        QVERIFY(!press("Transfer one file")->isEnabled());
    }

#ifdef Q_OS_UNIX
    void theDriveIsServed() {
        FakeInterface device;
        drive();
        plugged({device.port()});
        connector()->click();
        QVERIFY(page->serving());
        QCOMPARE(connector()->text(), "Stop drive X:");
        QTRY_VERIFY2(said().contains("Written: SAVED.BAS (9 bytes)"), qPrintable(said()));
        auto* paper = page->findChild<QPlainTextEdit*>("paper");
        QCOMPARE(paper->toPlainText(), QString::fromUtf8("HI\n\nｱ年\nEND"));
        // The katakana and the kanji come from another font, but no line is higher or off its baseline.
        const auto height = [&](int n) { return paper->document()->documentLayout()->blockBoundingRect(paper->document()->findBlockByNumber(n)).height(); };
        const auto baseline = [&](int n) {
            const QTextLine l = paper->document()->findBlockByNumber(n).layout()->lineAt(0);
            return l.y() + l.ascent();
        };
        for (int n : {1, 2, 3}) {
            QCOMPARE(height(n), height(0));
            QCOMPARE(baseline(n), baseline(0));
        }
        QVERIFY2(!said().contains("HI"), qPrintable(said()));
        QCOMPARE(read(in("SAVED.BAS")), "10 CLS\r\n\x1A");
        const auto mark = [&](const QString& name) {
            const auto* m = page->from()->tree()->model();
            for (int i = 0; i < m->rowCount(); ++i)
                if (m->index(i, FileModel::Name).data() == name) return m->index(i, FileModel::Last).data().toString();
            return QString();
        };
        QTRY_COMPARE(mark("SAVED.BAS"), "saved");
        QCOMPARE(mark("hello.bas"), "X:HELLO.BAS");
        shot("drive-serving");
        // Nothing else uses the interface, or changes the folder, meanwhile; the steps stay.
        QVERIFY(!place(To, "Folder")->isEnabled());
        QCOMPARE(place(To, "Folder")->toolTip(), "Not while a transfer runs");
        QVERIFY(!named<QComboBox>("From: location")->isEnabled());
        QCOMPARE(typed().size(), 1);
        // The file still open is written before it ends.
        QVERIFY(!QFile::exists(in("D.TXT")));
        connector()->click();
        QTRY_VERIFY(!page->serving());
        QCOMPARE(read(in("D.TXT")), "1\r\n\x1A");
        QVERIFY2(said().endsWith("Drive X: is no longer served"), qPrintable(said()));
        QCOMPARE(connector()->text(), "Start drive X:");
        QVERIFY(connector()->isEnabled() && named<QComboBox>("From: location")->isEnabled());
        named<QPushButton>("Clear the printer's paper")->click();
        QVERIFY(paper->toPlainText().isEmpty());
        press("Transfer one file")->click();
        settle();
        QVERIFY(!page->whole());
    }

    // It is unplugged: said, and what the open file has is kept.
    void theInterfaceIsLost() {
        FakeInterface device;
        drive();
        plugged({device.port()});
        connector()->click();
        QTRY_VERIFY2(said().contains("Written: SAVED.BAS"), qPrintable(said()));
        QTest::qWait(100);
        device.unplug();
        QTRY_VERIFY_WITH_TIMEOUT(!page->serving(), 15000);
        QVERIFY2(!said().endsWith("Drive X: is no longer served"), qPrintable(said()));
        QCOMPARE(read(in("D.TXT")), "1\r\n\x1A");
        QVERIFY(outcome().endsWith("Drive X: is no longer served."));
        shot("drive-lost");
    }

    // The window closes while it serves: the open file is written.
    void closingEndsTheDrive() {
        FakeInterface device;
        drive();
        plugged({device.port()});
        connector()->click();
        QTRY_VERIFY2(said().contains("Written: SAVED.BAS"), qPrintable(said()));
        QTest::qWait(100);
        window.reset();
        QCOMPARE(read(in("D.TXT")), "1\r\n\x1A");
    }
#endif

    void darkAndKeyBar() {
        choose({"hello.bas", "mon.asm"});
        theme::setDark(*qApp, true);
        for (QAction* a : window->findChildren<QAction*>())
            if (a->text().contains("Norton")) a->trigger();
        QCoreApplication::processEvents();
        shot("dark");
        theme::setDark(*qApp, false);
    }
};

QTEST_MAIN(ConvertTest)
#include "convert_test.moc"
