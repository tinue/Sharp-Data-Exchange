// The Convert screen end to end: real widgets, the real library, files in a temporary folder.
// With SDE_GUI_SHOTS=<folder> it also saves pictures of the window.
#include <QAbstractButton>
#include <QCheckBox>
#include <QComboBox>
#include <QDir>
#include <QFile>
#include <QJsonObject>
#include <QLabel>
#include <QLineEdit>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QTemporaryDir>
#include <QFileDialog>
#include <QInputDialog>
#include <QJsonArray>
#include <QAbstractTextDocumentLayout>
#include <QTest>
#include <QTextBlock>
#include <QLineEdit>
#include <QMenu>
#include <QTimer>

#include "ConvertPage.hpp"
#include "FakeInterface.hpp"
#include "Library.hpp"
#include "Links.hpp"
#include "MainWindow.hpp"
#include "Selection.hpp"
#include "Theme.hpp"
#include "Widgets.hpp"

class ConvertTest : public QObject {
    Q_OBJECT
    std::unique_ptr<QTemporaryDir> dir;
    std::unique_ptr<MainWindow> window;
    ConvertPage* page = nullptr;

    QString in(const QString& n) const { return dir->filePath("in/" + n); }
    QString out(const QString& n) const { return dir->filePath("out/" + n); }
    static void write(const QString& path, const QByteArray& data) {
        QFile f(path);
        if (!f.open(QIODevice::WriteOnly)) qFatal("cannot write %s", qPrintable(path));
        f.write(data);
    }
    static QByteArray read(const QString& path) {
        QFile f(path);
        return f.open(QIODevice::ReadOnly) ? f.readAll() : QByteArray("(missing)");
    }
    void settle() { QTRY_VERIFY_WITH_TIMEOUT(page->idle(), 10000); }
    void choose(const QStringList& names) {
        page->source()->choose(names);
        settle();
    }
    QStringList offered() const {
        QStringList s;
        for (auto* c : page->findChildren<OfferCard*>()) s.append(c->property("conversion").toString());
        return s;
    }
    void pick(const QString& conversion) {
        for (auto* c : page->findChildren<OfferCard*>())
            if (c->property("conversion") == conversion) c->click();
        settle();
    }
    template <class T> T* named(const QString& accessibleName) const {
        for (T* w : page->findChildren<T*>())
            if (w->accessibleName() == accessibleName) return w;
        qFatal("no widget %s", qPrintable(accessibleName));
    }
    QCheckBox* checkBox(const QString& text) const {
        for (auto* b : page->findChildren<QCheckBox*>())
            if (b->text() == text) return b;
        qFatal("no checkbox %s", qPrintable(text));
    }
    QPushButton* go() const {
        for (auto* b : page->findChildren<QPushButton*>())
            if (b->property("look") == "primary" && b != serve()) return b;
        return nullptr;
    }
    QString said() const { return page->findChild<QPlainTextEdit*>("lcd")->toPlainText(); }
    QString command() const { return named<QLineEdit>("The same as a command of sde")->text(); }
    static QString native(const char* path) { return QDir::toNativeSeparators(path); }
    // The target's rows with a state: "a.bbas new".
    QStringList states() const {
        QStringList s;
        auto* m = page->target()->model();
        for (int i = 0; i < m->rowCount(); ++i)
            if (const QString st = m->index(i, FileModel::Last).data().toString(); !st.isEmpty())
                s.append(m->index(i, FileModel::Name).data().toString() + ' ' + st);
        return s;
    }
    void editName(const QString& from, const QString& to) {
        auto* m = page->target()->model();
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
    QLineEdit* field(const QString& label) const {
        for (auto* l : page->findChildren<QLabel*>())
            if (l->text() == label) return qobject_cast<QLineEdit*>(l->buddy());
        return nullptr;
    }
    void shot(const QString& name) {
        const QString to = qEnvironmentVariable("SDE_GUI_SHOTS");
        if (!to.isEmpty()) QTest::qWait(50);   // a changed text is laid out later
        if (!to.isEmpty()) window->grab().save(to + '/' + name + ".png");
    }

    void plugged(const QStringList& interfaces) {
        library::pretendConnected({{"interfaces", QJsonArray::fromStringList(interfaces)}});
        window->links()->refresh();
        QTRY_COMPARE(window->links()->now()["interfaces"].toArray().size(), interfaces.size());
    }
    QPushButton* method(const QString& text) const { return named<QPushButton>("Method: " + text); }
    QPushButton* serve() const { return page->findChild<QPushButton*>("serve"); }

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
        window = std::make_unique<MainWindow>();
        page = window->convertPage();
        page->setSource(dir->filePath("in"));
        page->setTarget(dir->filePath("out"));
        if (qEnvironmentVariableIsSet("SDE_GUI_SHOTS")) window->setAttribute(Qt::WA_DontShowOnScreen);
        window->show();
        settle();
    }
    void cleanup() {
        window.reset();
        library::pretendConnected({});
    }

    void nothingSelected() {
        QVERIFY(offered().isEmpty());
        QVERIFY(!go()->isEnabled());
        auto* m = page->source()->model();
        QCOMPARE(m->rowCount(), 5);
        QTRY_COMPARE(m->index(1, FileModel::Holds).data().toString(), QString("BASIC listing"));
        QTRY_COMPARE(m->index(4, FileModel::Last).data().toString(), QString("needs address"));
        shot("nothing-selected");
    }

    void convertsAListing() {
        choose({"hello.bas"});
        QCOMPARE(offered().first(), QString("tokenize"));
        QCOMPARE(states(), QStringList{"hello.bbas new"});
        QVERIFY(command().startsWith("sde convert ") && command().endsWith(native("/out/")));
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
        auto* machine = named<QComboBox>("Pocket computer");
        QVERIFY(machine->isEnabled());
        QCOMPARE(machine->currentText(), QString("PC-1500"));
        machine->setCurrentIndex(machine->findText("PC-1403"));
        emit machine->activated(machine->currentIndex());
        settle();
        QCOMPARE(states(), QStringList{"hello.tap new"});
        QVERIFY(command().contains(" -d pc1403 "));
        // A file that names its computer decides for it.
        choose({"hello.bas", "mon.asm"});
        QVERIFY(!named<QComboBox>("Pocket computer")->isEnabled());
    }

    void anExistingFileIsRefusedUntilReplacingIsOn() {
        write(out("hello.bbas"), "mine");
        page->target()->reload();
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
        QCOMPARE(field("&Load address")->text(), QString("E030"));
        QVERIFY(field("&Run address")->isEnabled());
        QVERIFY(!command().contains("address"));
        field("&Load address")->setFocus();
        field("&Load address")->selectAll();
        QTest::keyClicks(field("&Load address"), "E100");
        settle();
        QVERIFY2(command().contains("--start-address E100"), qPrintable(command()));
        shot("override");
        pick("tape");
        QVERIFY(field("&Run address")->isReadOnly());
        QCOMPARE(field("&Load address")->text(), QString("E100"));
        // The copy shows the source's own; what was typed comes back.
        pick("copy");
        QVERIFY(field("&Load address")->isReadOnly());
        QCOMPARE(field("&Load address")->text(), QString("E030"));
        pick("tape");
        QCOMPARE(field("&Load address")->text(), QString("E100"));
        QCOMPARE(states(), QStringList{"mon.wav new"});
    }

    void bytesNeedALoadAddress() {
        choose({"prog.bin"});
        QVERIFY(!go()->isEnabled());
        QVERIFY(said().contains("give its load address"));
        shot("needs-address");
        QTest::keyClicks(field("&Load address"), "38C5");
        settle();
        QCOMPARE(states(), QStringList{"prog.ce158.bin new"});
        QTest::keyClicks(field("&Load address"), "X");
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
        page->source()->reload();
        choose({"CHANGER.BIN"});
        QCOMPARE(offered().first(), QString("strip-header"));
        QVERIFY2(said().startsWith("CHANGER.BIN: PC-1360 machine code, CE-140F header"), qPrintable(said()));
        shot("floppy-file");
        pick("copy");
        QCOMPARE(field("&Load address")->text() + ' ' + field("&Run address")->text(), QString("8030 8030"));
        QVERIFY(field("&Load address")->isReadOnly() && field("&Run address")->isReadOnly());
        shot("floppy-copy");
    }

    void ontoAHostDrive() {
        write(out("long-name.bas"), "10 CLS\n");
        write(out("HELLO.BAS"), "mine");
        page->target()->reload();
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
        page->source()->reload();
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
        auto* m = page->target()->model();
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
        page->source()->reload();
        checkBox("Host drive rules")->click();
        choose({"CHANGER1360.bas", "CHANGER1403.bas", "CHANGER2.bas"});
        QCOMPARE(states(), (QStringList{"CHANGER2.BAS new", "CHANGER1.BAS new", "CHANGER3.BAS new"}));
    }

    void anyTargetNameCanBeChanged() {
        choose({"hello.bas"});
        const QString usual = states().first();
        editName(usual.section(' ', 0, 0), "mine.bbas");
        QCOMPARE(states(), QStringList{"mine.bbas new"});
        QVERIFY2(command().endsWith(native("/out/mine.bbas")), qPrintable(command()));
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
        auto* t = page->target();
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
        page->target()->reload();
        checkBox("Host drive rules")->click();
        settle();
        auto* m = page->target()->model();
        QCOMPARE(m->index(0, FileModel::Name).data().toString(), QString("39chars.pc1600.bin"));
        QVERIFY(!(m->index(0, FileModel::Name).flags() & Qt::ItemIsEditable));
        // Rename, with its dialog.
        window->activateWindow();
        QVERIFY(QTest::qWaitForWindowActive(window.get()));
        page->target()->setFocus();
        page->target()->setCurrentIndex(m->index(0, 0));
        QCOMPARE(page->active(), page->target());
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
        auto* machine = named<QComboBox>("Pocket computer");
        const int pc1500 = machine->findData("pc1500");
        machine->setCurrentIndex(pc1500);
        emit machine->activated(pc1500);
        settle();
        go()->click();
        settle();
        QFile::copy(out("hello.bbas"), in("old.bbas"));
        page->source()->reload();
        auto* host = checkBox("Host drive rules");
        host->click();
        settle();
        // The listing goes there for another computer, the PC-1500's program not at all.
        QCOMPARE(machine->findData("pc1500"), -1);
        QVERIFY(machine->findData("pc1600") >= 0);
        choose({"old.bbas"});
        QVERIFY(!host->isEnabled() && !host->isChecked());
        QCOMPARE(host->toolTip(), QString("The PC-1500 has no disk drive"));
        QVERIFY(!page->target()->place().drive());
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
        page->setTargetImage(image, 1);
        settle();
        auto* host = checkBox("Host drive rules");
        QVERIFY(host->isChecked() && !host->isEnabled());
        choose({"hello.bas", "mon.asm", "notes.txt"});
        QCOMPARE(offered(), QStringList{"copy"});
        choose({"hello.bas"});
        QCOMPARE(states(), QStringList{"HELLO.BAS new"});
        QVERIFY2(command().endsWith(native("/out/P.floppy.yaml:1:")), qPrintable(command()));
        go()->click();
        settle();
        choose({"mon.asm"});
        QCOMPARE(offered(), (QStringList{"assemble", "sharp-text", "copy"}));
        QVERIFY(!field("&Load address")->isReadOnly() && !field("&Run address")->isReadOnly());
        QVERIFY2(command().contains(" -f binary"), qPrintable(command()));
        go()->click();
        settle();
        QVERIFY2(said().contains("side 1:") && said().contains("bytes free"), qPrintable(said()));
        QCOMPARE(page->target()->fileCount(), 2);
        shot("floppy-image");

        // And back: the image is the source now.
        page->swap();
        settle();
        QVERIFY(page->source()->place().floppy());
        QCOMPARE(page->source()->place().side, 1);
        QTRY_COMPARE(page->source()->model()->index(1, FileModel::Holds).data().toString(), QString("PC-1403 machine code, CE-140F header"));
        QCOMPARE(page->source()->fileCount(), 2);
        page->setTarget(out(""));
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
        QCOMPARE(field("&Load address")->text(), QString("E030"));
        pick("copy");
        QVERIFY2(command().contains(" --raw ") || command().endsWith(native("/out/")), qPrintable(command()));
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
        page->source()->reload();
        page->setTargetImage(image, 0);
        choose({"a.dat", "b.dat", "c.dat"});
        QCOMPARE(states(), (QStringList{"A.DAT new", "B.DAT new", "C.DAT refused"}));
        QVERIFY(said().contains("no space left on the disk"));
        go()->click();
        settle();
        QCOMPARE(page->target()->fileCount(), 2);
    }

    void theSettingsHostDriveIsRecognized() {
        library::useSettings("host.ce140f = " + dir->filePath("out") + '\n');
        page->setTarget(dir->filePath("in"));
        QVERIFY(!checkBox("Host drive rules")->isChecked());
        page->setTarget(dir->filePath("out"));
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
        page->source()->reload();
        choose({"mon.asm", "mon.bas"});
        pick("tape");
        QCOMPARE(states(), (QStringList{"mon.wav new", "mon.wav refused"}));
        QVERIFY2(said().contains("mon.asm already makes mon.wav"), qPrintable(said()));
    }

    void clicksSelectAndTheCheckboxToggles() {
        FileTree* t = page->source();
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
        QVERIFY(page->source()->place().folder.endsWith("/out"));
        QVERIFY(page->source()->chosen().isEmpty());
        choose({"hello.bbas"});
        QCOMPARE(offered().first(), QString("list"));
        QCOMPARE(states(), QStringList{"hello.bas refused"});
    }

    // The source as drive X:. What there is to see before it is served.
    void theDriveBeforeItIsServed() {
        choose({"hello.bas"});
        write(in("a long name.bas"), "10 CLS\n");
        page->source()->reload();
        settle();
        method("Disk drive X:")->click();
        settle();
        QVERIFY(page->driving() && !page->serving());
        QVERIFY(page->source()->chosen().isEmpty());
        QCOMPARE(page->source()->unreadable(), 1);
        QVERIFY(!serve()->isEnabled());   // nothing is plugged in
        QCOMPARE(command(), "sde drive " + selection::driveArgument(Place::in(dir->filePath("in"), true)));
        QVERIFY2(said().contains("5 files, each as it is stored") && said().contains("1 file with a name that is not 8.3"), qPrintable(said()));
        QVERIFY(named<QLabel>("Sample commands")->text() == "FILES \"X:\"\nLOAD \"X:HELLO\"\nSAVE \"X:HELL2\"");
        // A click selects nothing.
        FileTree* t = page->source();
        QTest::mouseClick(t->viewport(), Qt::LeftButton, {}, t->visualRect(t->model()->index(1, FileModel::Name)).center());
        QVERIFY(t->chosen().isEmpty());
        QVERIFY(t->current());
        shot("drive-unplugged");
        window->resize(1060, 660);
        QCoreApplication::processEvents();
        shot("drive-small");
        plugged({"/dev/cu.usbmodem1"});
        QVERIFY(serve()->isEnabled());
        plugged({"/dev/cu.usbmodem1", "/dev/cu.usbmodem2"});
        QVERIFY2(command().startsWith("sde drive -p cu.usbmodem1 host:"), qPrintable(command()));
        // An interface that can't be opened.
        serve()->click();
        QTRY_VERIFY(!page->serving());
        QVERIFY2(said().contains("/dev/cu.usbmodem1"), qPrintable(said()));
        QVERIFY(serve()->isEnabled());
        // Back: the same files are selected.
        method("Convert files")->click();
        settle();
        QCOMPARE(page->source()->chosen().size(), 1);
        QCOMPARE(page->source()->unreadable(), 0);
        QVERIFY(go()->isEnabled());
        QCOMPARE(go()->text(), "Convert 1 file →");
    }

    // "…" gives a folder or an image, whichever the source is now. (The Mac's own dialog, which
    // offers both at once, isn't there offscreen; the menu is.)
    void aFolderOrAnImageFromOneButton() {
        QVERIFY(library::drive({{"create", in("Disk.floppy.yaml")}})["ok"].toBool());
        method("Disk drive X:")->click();
        const auto pick = [&](int entry, const QString& path) {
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
            named<QPushButton>("Choose the source")->click();
        };
        pick(1, in("Disk.floppy.yaml"));
        settle();
        QVERIFY(named<QPushButton>("Source: Floppy image")->isChecked());
        QCOMPARE(command(), "sde drive " + selection::driveArgument(Place::on(in("Disk.floppy.yaml"), 0)));
        pick(0, dir->filePath("in"));
        settle();
        QVERIFY(named<QPushButton>("Source: Folder")->isChecked());
        QCOMPARE(command(), "sde drive " + selection::driveArgument(Place::in(dir->filePath("in"), true)));
    }

    void aDriveOnAFloppyImage() {
        QVERIFY(library::drive({{"create", in("Disk.floppy.yaml")}})["ok"].toBool());
        method("Disk drive X:")->click();
        page->setSourceImage(in("Disk.floppy.yaml"), 1);
        settle();
        QCOMPARE(command(), "sde drive " + selection::driveArgument(Place::on(in("Disk.floppy.yaml"), 1)));
        QVERIFY2(said().startsWith("Disk, side 1 as drive X:, 0 files"), qPrintable(said()));
    }

#ifdef Q_OS_UNIX
    void theDriveIsServed() {
        FakeInterface device;
        method("Disk drive X:")->click();
        plugged({device.port()});
        serve()->click();
        QVERIFY(page->serving());
        QCOMPARE(serve()->text(), "Stop Serving Drive X:");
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
        const auto listed = [&] {
            const auto* m = page->source()->model();
            for (int i = 0; i < m->rowCount(); ++i)
                if (m->index(i, FileModel::Name).data() == "SAVED.BAS") return true;
            return false;
        };
        QTRY_VERIFY(listed());
        shot("drive-serving");
        // Nothing else uses the interface, or changes the source, meanwhile.
        window->setMode(MainWindow::Put);
        QVERIFY(page->isVisible());
        method("Convert files")->click();
        QVERIFY(page->driving() && !method("Convert files")->isEnabled());
        QVERIFY(!named<QComboBox>("Source location")->isEnabled());
        // The file still open is written before it ends.
        QVERIFY(!QFile::exists(in("D.TXT")));
        serve()->click();
        QTRY_VERIFY(!page->serving());
        QCOMPARE(read(in("D.TXT")), "1\r\n\x1A");
        QVERIFY2(said().endsWith("Drive X: is no longer served"), qPrintable(said()));
        QCOMPARE(serve()->text(), "Serve as Drive X:");
        QVERIFY(serve()->isEnabled() && named<QComboBox>("Source location")->isEnabled());
        named<QPushButton>("Clear the printer's paper")->click();
        QVERIFY(paper->toPlainText().isEmpty());
        method("Convert files")->click();
        QVERIFY(!page->driving());
    }

    // It is unplugged: said, and what the open file has is kept.
    void theInterfaceIsLost() {
        FakeInterface device;
        method("Disk drive X:")->click();
        plugged({device.port()});
        serve()->click();
        QTRY_VERIFY2(said().contains("Written: SAVED.BAS"), qPrintable(said()));
        QTest::qWait(100);
        device.unplug();
        QTRY_VERIFY_WITH_TIMEOUT(!page->serving(), 15000);
        QVERIFY2(!said().endsWith("Drive X: is no longer served"), qPrintable(said()));
        QCOMPARE(read(in("D.TXT")), "1\r\n\x1A");
        shot("drive-lost");
    }

    // The window closes while it serves: the open file is written.
    void closingEndsTheDrive() {
        FakeInterface device;
        method("Disk drive X:")->click();
        plugged({device.port()});
        serve()->click();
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
