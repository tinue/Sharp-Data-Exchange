// Put and Get end to end: real widgets and the real library. A pseudo-terminal stands in for
// the emulator's socket; ports and audio devices are made up, so nothing real is ever opened.
// With SDE_GUI_SHOTS=<folder> it also saves pictures of the window.
#include <QAbstractButton>
#include <QCheckBox>
#include <QClipboard>
#include <QComboBox>
#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonObject>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QTemporaryDir>
#include <QTest>
#include <QTimer>

#include "FileTree.hpp"
#include "Library.hpp"
#include "Links.hpp"
#include "MainWindow.hpp"
#include "Selection.hpp"
#include "Theme.hpp"
#include "TransferPage.hpp"
#include "Widgets.hpp"

#ifdef Q_OS_UNIX
#include <fcntl.h>
#include <stdlib.h>
#include <termios.h>
#include <unistd.h>
#endif

class TransferTest : public QObject {
    Q_OBJECT
    std::unique_ptr<QTemporaryDir> dir;
    std::unique_ptr<MainWindow> window;
    TransferPage* page = nullptr;
    int far = -1, near_ = -1;   // the pocket computer's end of the emulator's socket

    QString at(const QString& n) const { return dir->filePath(n); }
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
    void connected(const QStringList& ports, const QStringList& interfaces = {}) {
        library::pretendConnected({{"ports", QJsonArray::fromStringList(ports)},
                                   {"outputs", QJsonArray{"Speakers", "CalDigit Thunderbolt 3 Audio"}},
                                   {"inputs", QJsonArray{"Microphone"}},
                                   {"interfaces", QJsonArray::fromStringList(interfaces)}});
    }
    void open(const QStringList& ports, MainWindow::Mode mode) {
        connected(ports);
        window = std::make_unique<MainWindow>();
        window->setMode(mode);
        page = mode == MainWindow::Put ? window->putPage() : window->getPage();
        if (mode == MainWindow::Get) page->setFolder(at("got"));
        window->show();
        QTRY_VERIFY(!window->links()->now().isEmpty());
        settle();
    }
    void send(const QString& file) {
        page->setFile(at(file));
        settle();
    }
    LinkCard* card(const QString& title) const {
        for (auto* c : page->findChildren<LinkCard*>())
            if (c->text() == title) return c;
        qFatal("no card %s", qPrintable(title));
    }
    template <class T> T* named(const QString& name) const {
        for (T* w : page->findChildren<T*>())
            if (w->accessibleName() == name) return w;
        qFatal("no widget %s", qPrintable(name));
    }
    QPushButton* press(const QString& text) const {
        for (auto* b : page->findChildren<QPushButton*>())
            if (b->text() == text) return b;
        qFatal("no button %s", qPrintable(text));
    }
    QPushButton* go() const {
        for (auto* b : page->findChildren<QPushButton*>())
            if (b->property("look") == "primary") return b;
        return nullptr;
    }
    OfferCard* form(const QString& title) const {
        for (auto* c : page->findChildren<OfferCard*>())
            if (c->text() == title && c->isVisibleTo(page)) return c;
        return nullptr;
    }
    QStringList forms() const {   // the one in use with a *, one refused with a !
        QStringList s;
        for (auto* c : page->findChildren<OfferCard*>())
            if (c->isVisibleTo(page)) s.append(c->text() + (c->isChecked() ? "*" : "") + (c->isEnabled() ? "" : "!"));
        return s;
    }
    void type(const QString& field, const QString& text) {
        auto* f = named<QLineEdit>(field);
        f->selectAll();
        if (text.isEmpty()) QTest::keyClick(f, Qt::Key_Backspace);
        else QTest::keyClicks(f, text);
        settle();
    }
    QComboBox* computer() const { return named<QComboBox>("Pocket computer"); }
    void pick(QComboBox* box, int i) {
        box->setCurrentIndex(i);
        emit box->activated(i);
        settle();
    }
    ResultBox* result() const { return page->findChild<ResultBox*>(); }
    QString log() const { return named<QPlainTextEdit>("Transfer log")->toPlainText(); }
    QString command() const {
        press("Show command")->click();
        return QGuiApplication::clipboard()->text();
    }
    QStringList typed() const {   // what the steps say to type
        QStringList s;
        for (auto* l : page->findChildren<QLabel*>("lcd"))
            if (l->parentWidget() != result()) s.append(l->text());
        return s;
    }
    void shot(const QString& name) {
        const QString to = qEnvironmentVariable("SDE_GUI_SHOTS");
        QCoreApplication::processEvents();   // new rows are laid out later
        if (!to.isEmpty()) window->grab().save(to + '/' + name + ".png");
    }
    // Answers the next message box with the button of this text.
    void answer(const QString& text) {
        QTimer::singleShot(0, this, [this, text] {
            auto* box = qobject_cast<QMessageBox*>(QApplication::activeModalWidget());
            if (!box) return answer(text);
            for (auto* b : box->buttons())
                if (b->text() == text) return b->click();
            qFatal("no button %s", qPrintable(text));
        });
    }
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
#ifdef Q_OS_UNIX
        if (far >= 0) ::close(far);
        if (near_ >= 0) ::close(near_);
#endif
        far = near_ = -1;
    }

    void before_a_file_is_chosen() {
        open({"/dev/cu.usbserial-FTD4RJIR"}, MainWindow::Put);
        QVERIFY(!go()->isEnabled());
        QCOMPARE(go()->text(), "Send");
        QCOMPARE(card("Serial cable")->state(), "Plugged in");
        QCOMPARE(card("Calc-U-1600")->state(), "Not running");
        QCOMPARE(card("Cassette (audio)")->state(), "Available");
        QVERIFY(typed().isEmpty());
        page->setFolder(dir->path());
        settle();
        QCOMPARE(page->files()->fileCount(), 4);
        QVERIFY(forms().isEmpty());
        shot("put-empty");
    }

    // The file decides the computer, the computer the channel.
    void the_file_decides() {
        open({"/dev/cu.usbserial-FTD4RJIR"}, MainWindow::Put);
        send("globe.bas");
        QCOMPARE(computer()->currentText(), "PC-1600");
        QCOMPARE(computer()->count(), 2);   // and the PC-1360
        QVERIFY(computer()->isEnabled());
        QCOMPARE(page->files()->chosen().first().name, "globe.bas");
        QCOMPARE(named<QLabel>("From")->text(), "BASIC listing");
        QCOMPARE(named<QLabel>("To")->text(), "PC-1600");
        QVERIFY(card("Serial cable")->isChecked());
        QCOMPARE(card("Serial cable")->detail(), "cu.usbserial-FTD4RJIR · 9600 baud");
        QCOMPARE(typed().size(), 2);
        QVERIFY(typed()[0].contains("OUTSTAT"));
        QCOMPARE(typed()[1], "LOAD \"COM1:\"");
        QVERIFY(go()->isEnabled());
        QVERIFY2(go()->text().startsWith("Send ") && go()->text().endsWith(" bytes"), qPrintable(go()->text()));
        QVERIFY2(log().contains("PC-1600") && log().contains("→ tokenized → serial"), qPrintable(log()));
        QCOMPARE(named<QComboBox>("Port")->currentText(), "cu.usbserial-FTD4RJIR (auto)");
        shot("put-serial");
        QCOMPARE(command(), "sde put " + selection::shellPath(at("globe.bas")));

        // Without RTS/CTS there is no OUTSTAT to type.
        for (auto* b : page->findChildren<QCheckBox*>())
            if (b->text() == "RTS/CTS") b->click();
        settle();
        QVERIFY(!typed()[0].contains("OUTSTAT"));
        QVERIFY(command().contains("--no-flowcontrol"));

        // That choice ends with the PC-1600.
        send("mon.asm");
        QCOMPARE(computer()->currentText(), "PC-1403");
        QVERIFY(!computer()->isEnabled());
        QVERIFY(card("Cassette (audio)")->isChecked());
        QVERIFY(!card("Serial cable")->isEnabled());
        QCOMPARE(typed(), QStringList{"CLOAD M"});
        QVERIFY2(go()->isEnabled(), qPrintable(result()->text()));
        QCOMPARE(go()->text(), "Play tape");
        shot("put-tape");
    }

    // The last choice wins: a channel takes a computer that has it, a computer a channel it has.
    void choices() {
        open({"/dev/cu.usbserial-FTD4RJIR", "/dev/cu.usbserial-X"}, MainWindow::Put);
        send("hello.bas");
        QCOMPARE(computer()->currentText(), "PC-1403");
        QVERIFY(card("Cassette (audio)")->isChecked());
        card("Serial cable")->click();
        settle();
        QCOMPARE(computer()->currentText(), "PC-1600");
        QCOMPARE(command(), "sde put -d pc1600 " + selection::shellPath(at("hello.bas")));
        pick(computer(), computer()->findText("PC-1403"));
        QVERIFY(card("Cassette (audio)")->isChecked());
        QVERIFY(!card("Serial cable")->isChecked());

        pick(computer(), computer()->findText("PC-1600"));
        pick(named<QComboBox>("Port"), 2);
        QCOMPARE(card("Serial cable")->detail(), "cu.usbserial-X · 9600 baud");
        QCOMPARE(command(), "sde put -d pc1600 -p cu.usbserial-X " + selection::shellPath(at("hello.bas")));
        card("Cassette (audio)")->click();
        settle();
        QCOMPARE(computer()->currentText(), "PC-1600");
        pick(named<QComboBox>("Output"), 2);
        QCOMPARE(command(), "sde put -d pc1600 -p " + selection::shellPath("CalDigit Thunderbolt 3 Audio") + " -f wav " + selection::shellPath(at("hello.bas")));
    }

    // The Sharp Pocket Interface: a PC-1403 takes it while it is plugged in.
    void the_drive_of_the_interface() {
        open({"/dev/cu.usbserial-FTD4RJIR"}, MainWindow::Put);
        send("hello.bas");
        QVERIFY(card("Cassette (audio)")->isChecked());
        QCOMPARE(card("Disk drive X:")->state(), "Not plugged in");
        connected({"/dev/cu.usbserial-FTD4RJIR"}, {"/dev/cu.usbmodem1"});
        window->links()->refresh();
        QTRY_COMPARE(card("Disk drive X:")->state(), "Plugged in");
        settle();
        card("Disk drive X:")->click();
        settle();
        QCOMPARE(computer()->currentText(), "PC-1403");
        QVERIFY(card("Disk drive X:")->isChecked());
        QCOMPARE(card("Disk drive X:")->detail(), "cu.usbmodem1");
        QCOMPARE(named<QComboBox>("Interface")->currentText(), "cu.usbmodem1 (auto)");
        QCOMPARE(typed(), QStringList{"LOAD \"X:HELLO\""});
        QCOMPARE(forms(), (QStringList{"Tokenized*", "As text"}));
        QVERIFY(go()->isEnabled());
        QVERIFY2(go()->text().startsWith("Send "), qPrintable(go()->text()));
        QCOMPARE(command(), "sde put -d pc1403 " + selection::shellPath(at("hello.bas")));
        shot("put-drive");
        // The PC-1600 has another drive.
        pick(computer(), computer()->findText("PC-1600"));
        QVERIFY(card("Serial cable")->isChecked());
        QCOMPARE(typed().last(), "LOAD \"COM1:\"");
    }

    // A click in the list picks one file; another click on another file that one.
    void picking() {
        open({"/dev/cu.usbserial-FTD4RJIR"}, MainWindow::Put);
        page->setFolder(dir->path());
        FileTree* t = page->files();
        const auto click = [&](int row) {
            QTest::mouseClick(t->viewport(), Qt::LeftButton, {}, t->visualRect(t->model()->index(row, FileModel::Name)).center());
            settle();
        };
        click(0);   // globe, hello, mon, notes
        QCOMPARE(go()->text().left(5), "Send ");
        click(2);
        QCOMPARE(t->chosen().size(), 1);
        QCOMPARE(named<QLabel>("From")->text(), "Assembly source");
        // It is gone: nothing to send.
        QFile::remove(at("mon.asm"));
        t->reload();
        settle();
        QVERIFY(!go()->isEnabled());
        QCOMPARE(named<QLabel>("From")->text(), "No file");
    }

    // A listing goes tokenized unless "As text" is picked; a tape has no text.
    void send_as() {
        open({"/dev/cu.usbserial-FTD4RJIR"}, MainWindow::Put);
        send("globe.bas");
        QCOMPARE(forms(), (QStringList{"Tokenized*", "As text"}));
        form("As text")->click();
        settle();
        QCOMPARE(forms(), (QStringList{"Tokenized", "As text*"}));
        QCOMPARE(go()->text(), "Send 3 lines");
        QVERIFY2(log().contains("→ as text →"), qPrintable(log()));
        QCOMPARE(command(), "sde put -f ascii " + selection::shellPath(at("globe.bas")));
        shot("put-as-text");
        card("Cassette (audio)")->click();
        settle();
        QCOMPARE(forms(), (QStringList{"Tokenized*", "As text!"}));
        // Another file has its own choice, and this one keeps it.
        send("hello.bas");
        QCOMPARE(forms().first(), "Tokenized*");
        send("globe.bas");
        card("Serial cable")->click();
        settle();
        QCOMPARE(forms(), (QStringList{"Tokenized", "As text*"}));
        form("Tokenized")->click();
        settle();
        QCOMPARE(command(), "sde put -d pc1600 " + selection::shellPath(at("globe.bas")));
    }

    void addresses() {
        write(at("raw.bin"), QByteArray::fromHex("3e01c900ff8007"));
        write(at("run.asm"), ".cpu z80\n.machine pc1600\n.org 0xC100\n.entry go\ngo: ret\n");
        open({"/dev/cu.usbserial-FTD4RJIR"}, MainWindow::Put);
        send("raw.bin");
        pick(computer(), computer()->findText("PC-1600"));
        QCOMPARE(forms(), (QStringList{"Add a header*", "Bytes as they are"}));
        QVERIFY(!go()->isEnabled());
        QCOMPARE(result()->title(), "An address is needed");
        shot("put-needs-address");
        type("Load address", "C100");
        QVERIFY2(go()->isEnabled(), qPrintable(result()->text()));
        QVERIFY(command().contains("--start-address C100 "));
        QCOMPARE(typed().last(), "BLOAD \"COM1:\"");
        type("Load address", "xyz");
        QVERIFY(!go()->isEnabled());
        form("Bytes as they are")->click();
        settle();
        QVERIFY(go()->isEnabled());
        QCOMPARE(go()->text(), "Send 7 bytes");
        QVERIFY(command().contains(" --raw "));
        card("Cassette (audio)")->click();   // which can't have them
        settle();
        QCOMPARE(forms(), (QStringList{"Add a header*", "Bytes as they are!"}));

        // Those of a source can be replaced.
        send("run.asm");
        card("Serial cable")->click();
        settle();
        QCOMPARE(forms(), QStringList{"Assemble*"});
        QCOMPARE(named<QLineEdit>("Load address")->text(), "C100");
        QCOMPARE(named<QLineEdit>("Run address")->text(), "C100");
        QVERIFY(!command().contains("address"));
        type("Load address", "C200");
        QVERIFY(command().contains("--start-address C200 --run-address C100 "));
        QVERIFY2(go()->isEnabled(), qPrintable(result()->text()));
        shot("put-assemble");
        send("globe.bas");
        QVERIFY(!named<QLineEdit>("Load address")->isVisible());
    }

    void what_cannot_be_sent() {
        open({}, MainWindow::Put);
        send("notes.txt");
        QVERIFY(!go()->isEnabled());
        QCOMPARE(result()->title(), "This can't be sent");
        send("globe.bas");
        card("Serial cable")->click();
        settle();
        QCOMPARE(result()->title(), "Not connected");
        QVERIFY(!go()->isEnabled());
        QCOMPARE(typed().size(), 2);   // still says what to do
        shot("put-not-connected");
        // The cable is plugged in.
        connected({"/dev/cu.usbserial-FTD4RJIR"});
        window->links()->refresh();
        QTRY_VERIFY_WITH_TIMEOUT(go()->isEnabled(), 5000);
    }

    void dry_run() {
        open({"/dev/cu.usbserial-FTD4RJIR"}, MainWindow::Put);
        send("globe.bas");
        press("Dry run")->click();
        settle();
        QVERIFY2(log().contains("nothing transmitted"), qPrintable(log()));
        QVERIFY(go()->isEnabled());
    }

#ifdef Q_OS_UNIX
    void sent_through_the_emulator_and_back() {
        socket();
        open({}, MainWindow::Put);
        send("globe.bas");
        QCOMPARE(page->files()->fileCount(), 4);   // without the port, which is in the same folder
        QVERIFY(card("Calc-U-1600")->isChecked());
        QCOMPARE(card("Calc-U-1600")->state(), "Running");
        go()->click();
        QVERIFY(page->running());
        QByteArray sent;
        QTRY_VERIFY_WITH_TIMEOUT((sent += arrived(), page->idle()), 10000);
        sent += arrived();
        QCOMPARE(result()->title(), "Sent to the PC-1600");
        QCOMPARE(go()->text(), "Send again");
        QVERIFY(sent.startsWith('\xff'));   // tokenized, behind its header
        QVERIFY2(log().contains(QString("Sent %1 bytes").arg(sent.size())), qPrintable(log()));
        shot("put-done");

        // And back, under the name in its header, or the one for a file without.
        window->setMode(MainWindow::Get);
        page = window->getPage();
        page->setFolder(at("got"));
        settle();
        card("Calc-U-1600")->click();
        settle();
        QCOMPARE(computer()->currentText(), "PC-1600");
        QCOMPARE(command(), "sde get -d pc1600emul " + selection::shellPath(at("got")));
        const auto receive = [&] {
            go()->click();
            QCOMPARE(go()->text(), "Stop listening");
            QTest::qWait(300);
            QCOMPARE(::write(far, sent.constData(), size_t(sent.size())), sent.size());
            settle();
        };
        QCOMPARE(page->files()->model()->index(0, FileModel::Last).data().toString(), "arrives here");
        receive();
        QStringList got = QDir(at("got")).entryList(QDir::Files);
        QCOMPARE(got.size(), 1);
        QVERIFY2(read(at("got/" + got[0])).contains("LLINE"), qPrintable(got[0]));
        QCOMPARE(result()->title(), "Saved " + got[0]);
        shot("get-done");

        // The name is taken now.
        answer("Keep Both");
        receive();
        QCOMPARE(QDir(at("got")).entryList(QDir::Files).size(), 2);
        write(at("got/" + got[0]), "old");
        answer("Replace");
        receive();
        QCOMPARE(QDir(at("got")).entryList(QDir::Files).size(), 2);
        QVERIFY(read(at("got/" + got[0])).contains("LLINE"));

        // Under the name given.
        type("File name", "mine.bas");
        QCOMPARE(page->files()->model()->index(0, FileModel::Name).data().toString(), "mine.bas");
        QCOMPARE(command(), "sde get -d pc1600emul " + selection::shellPath(at("got/mine.bas")));
        receive();
        QCOMPARE(result()->title(), "Saved mine.bas");
        QVERIFY(read(at("got/mine.bas")).contains("LLINE"));
    }

    // Machine code says how it is started; a link that fails says why, and can be tried again.
    void machine_code_and_a_failure() {
        socket();
        write(at("run.asm"), ".cpu z80\n.machine pc1600\n.org 0xC100\n.usage \"CALL &C100\"\nret\n");
        open({}, MainWindow::Put);
        send("run.asm");
        QVERIFY2(go()->isEnabled(), qPrintable(result()->text()));
        go()->click();
        QTRY_VERIFY_WITH_TIMEOUT((arrived(), page->idle()), 10000);
        QCOMPARE(result()->typed(), "CALL &C100");
        shot("put-machine");
        QFile::remove(at("calcu1600-rs232c.serial"));
        write(at("calcu1600-rs232c.serial"), "no terminal");
        go()->click();
        settle();
        QCOMPARE(result()->title(), "It was not sent");
        QVERIFY(!result()->text().isEmpty());
        QCOMPARE(go()->text(), "Try again");
        shot("put-failed");
    }

    void cancelled() {
        socket();
        open({}, MainWindow::Get);
        card("Calc-U-1600")->click();
        settle();
        go()->click();
        QVERIFY(page->running());
        // Nothing else can be chosen, and closing asks.
        QVERIFY(!card("Serial cable")->isEnabled());
        shot("get-waiting");
        answer("Continue");
        QVERIFY(!window->close());
        QVERIFY(page->running());
        go()->click();
        QVERIFY(!page->running());
        QCOMPARE(result()->title(), "Nothing was saved");
        QVERIFY(card("Serial cable")->isEnabled());
        QVERIFY(QDir(at("got")).isEmpty());

        // A Put, in the middle: the pocket computer is told about.
        window->setMode(MainWindow::Put);
        page = window->putPage();
        QByteArray big;
        for (int i = 1; i < 900; ++i) big += QByteArray::number(i) + " CLS:LLINE 0,1:REM ABCDEFGHIJKLMNOPQRSTUVWXYZ\n";
        write(at("big.bas"), big);
        send("big.bas");
        go()->click();
        QTRY_VERIFY_WITH_TIMEOUT(named<Meter>("Progress")->value() > 0 && arrived().size() >= 0, 10000);
        shot("put-running");
        go()->click();
        QCOMPARE(result()->title(), "The PC-1600 may still be waiting");
        QVERIFY(result()->text().startsWith("It got part"));
        shot("put-cancelled");
    }
#endif

    void get_over_audio() {
        open({"/dev/cu.usbserial-FTD4RJIR"}, MainWindow::Get);
        QCOMPARE(computer()->currentText(), "PC-1600");   // whose port is plugged in
        QVERIFY(typed()[0].contains("SNDSTAT"));
        shot("get-serial");
        pick(computer(), computer()->findText("PC-1403"));
        QVERIFY(card("Cassette (audio)")->isChecked());
        QCOMPARE(typed(), QStringList{"CSAVE"});
        QCOMPARE(command(), "sde get -d pc1403 " + selection::shellPath(at("got")));
        pick(computer(), computer()->findText("PC-1500"));
        card("Cassette (audio)")->click();
        settle();
        QCOMPARE(command(), "sde get -d pc1500 --set pc1500.link=audio " + selection::shellPath(at("got")));
        shot("get-tape");
        // As the library reports a tape.
        page->progress({{"event", "tape"}, {"found", true}, {"name", "ORBIT"}, {"done", 640}, {"level", -14.2}, {"seconds", 3.0},
                        {"kind", QJsonObject{{"code", "tape-kind.basic"}}}});
        QCOMPARE(named<QLabel>("Lead-in")->text(), "✓ Lead-in\ntone found");
        QCOMPARE(named<QLabel>("Header")->text(), "✓ Header\nBASIC program “ORBIT”");
        QCOMPARE(named<QLabel>("Data")->text(), "Data\n640 bytes");
        QCOMPARE(named<Meter>("Input level")->value(), -14);
        window->resize(window->minimumSize());
        shot("get-tape-small");
        form("Cassette recording")->click();
        settle();
        QVERIFY(command().contains("-f wav"));
    }

    void in_the_dark() {
        theme::setDark(*qApp, true);
        open({"/dev/cu.usbserial-FTD4RJIR"}, MainWindow::Put);
        send("globe.bas");
        shot("put-dark");
        window->resize(window->minimumSize());
        shot("put-small");
        QCOMPARE(window->size(), window->minimumSize());
        // Nothing needs more room than there is.
        for (MainWindow::Mode m : {MainWindow::Put, MainWindow::Get}) {
            window->setMode(m);
            QCoreApplication::processEvents();
            const QWidget* w = m == MainWindow::Put ? window->putPage() : window->getPage();
            QVERIFY2(w->minimumSizeHint().height() <= w->height() && w->minimumSizeHint().width() <= w->width(),
                     qPrintable(QString("%1x%2 in %3x%4").arg(w->minimumSizeHint().width()).arg(w->minimumSizeHint().height()).arg(w->width()).arg(w->height())));
        }
        theme::setDark(*qApp, false);
    }
};

QTEST_MAIN(TransferTest)
#include "transfer_test.moc"
