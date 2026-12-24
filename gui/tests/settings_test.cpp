// The Settings dialog with the real library on settings given as text, and made-up devices:
// ~/.sderc is neither read nor written, and no device is opened.
// With SDE_GUI_SHOTS=<folder> it also saves pictures of each page.
#include <QCheckBox>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QRadioButton>
#include <QTemporaryDir>
#include <QTest>
#include <QTimer>

#include "Library.hpp"
#include "Links.hpp"
#include "MainWindow.hpp"
#include "Settings.hpp"
#include "Theme.hpp"

class SettingsTest : public QObject {
    Q_OBJECT
    std::unique_ptr<Links> links;
    std::unique_ptr<SettingsDialog> dialog;
    QTemporaryDir own;

    void open(const QString& settings) {
        library::useSettings(settings);
        dialog.reset();
        links = std::make_unique<Links>();
        QTRY_VERIFY(!links->now().isEmpty());
        dialog = std::make_unique<SettingsDialog>(OwnSettings(), QStringList{"/tmp/a", "/tmp/b"}, links.get());
        if (qEnvironmentVariableIsSet("SDE_GUI_SHOTS")) dialog->setAttribute(Qt::WA_DontShowOnScreen);
        dialog->show();
        settle();
    }
    void settle() {
        QCoreApplication::processEvents();
        QTRY_VERIFY(dialog->idle());
        QCoreApplication::processEvents();
    }
    template <class T> T* named(const QString& name) const {
        for (T* w : dialog->findChildren<T*>())
            if (w->accessibleName() == name) return w;
        qFatal("no widget %s", qPrintable(name));
    }
    template <class T> T* texted(const QString& text) const {
        for (T* w : dialog->findChildren<T*>())
            if (w->text() == text) return w;
        qFatal("no widget with the text %s", qPrintable(text));
    }
    void pick(QComboBox* box, const QString& text) {
        const int i = box->findText(text);
        if (i < 0) qFatal("no entry %s", qPrintable(text));
        box->setCurrentIndex(i);
        emit box->activated(i);
        settle();
    }
    OrderList* order() const { return named<OrderList>("Machines in order"); }
    QString problem() const {
        auto* l = dialog->findChild<QLabel*>("warning");
        return l->isHidden() ? QString() : l->text();
    }
    // The settings file after OK.
    QString stored() {
        dialog->accept();
        if (dialog->result() != QDialog::Accepted) return "(not accepted)";
        return library::trySettings({})["text"].toString();
    }
    void shot(const QString& name) {
        const QString to = qEnvironmentVariable("SDE_GUI_SHOTS");
        settle();
        if (!to.isEmpty()) dialog->grab().save(to + "/settings-" + name + ".png");
    }

private slots:
    void initTestCase() {
        QCoreApplication::setOrganizationName("SdeTest");
        QCoreApplication::setApplicationName("SdeTest");
        QSettings::setDefaultFormat(QSettings::IniFormat);
        QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, own.path());
        library::pretendConnected({{"ports", QJsonArray{"/dev/cu.usbserial-FTD4RJIR", "/dev/cu.usbserial-1420"}},
                                   {"outputs", QJsonArray{"Speakers", "CalDigit Thunderbolt 3 Audio"}},
                                   {"inputs", QJsonArray{"Microphone", "CalDigit Thunderbolt 3 Audio"}}});
        theme::apply(*qApp);
        theme::setDark(*qApp, false);
    }
    void cleanup() {
        dialog.reset();
        links.reset();
    }

    void ok_without_a_change_stores_nothing() {
        open("# mine\ndevice = pc1403\n");
        QVERIFY(dialog->changes().isEmpty());
        QCOMPARE(stored(), QString("# mine\ndevice = pc1403\n"));
    }

    void pictures() {
        open("audio.output = CalDigit\naudio.input = CalDigit Thunderbolt 3 Audio\ndevice = pc1600, pc1500, pc1403, pc1360, pc1402\n"
             "pc1600.port = cu.usbserial-FTD4RJIR\npc1500.port = cu.usbserial-D30IUOSH\npc1600.link = serial, emulator, audio\n"
             "pc1403.audio.output = Speakers\nhost.ce1600f = ~/pc1600/s3\n");
        const std::pair<SettingsDialog::Page, const char*> pages[] = {
            {SettingsDialog::General, "general"}, {SettingsDialog::Machines, "machines"}, {SettingsDialog::Devices, "devices"},
            {SettingsDialog::Folders, "folders"}, {SettingsDialog::Keyboard, "keyboard"}};
        for (const auto& [page, name] : pages) {
            dialog->showPage(page);
            dialog->resize(1120, 720);
            shot(name);
            dialog->resize(dialog->minimumSize());
            shot(QString(name) + "-small");
        }
        theme::setDark(*qApp, true);
        dialog->resize(1120, 720);
        dialog->showPage(SettingsDialog::Machines);
        shot("machines-dark");
        dialog->showPage(SettingsDialog::Devices);
        shot("devices-dark");
        theme::setDark(*qApp, false);
        QCOMPARE(problem(), QString());
        QVERIFY(dialog->changes().isEmpty());
    }

    void faceplates_of_the_machines() {
        for (const char* key : {"pc1261", "pc1350", "pc1360", "pc1360k", "pc1401", "pc1403", "pc1421", "pc1475", "pc1500", "pc1600"})
            QVERIFY2(!faceplate(key).isNull(), key);
    }

    void the_order_of_the_machines() {
        open("device = pc1403, pc1402\n");
        dialog->showPage(SettingsDialog::Machines);
        QCOMPARE(order()->ticked(), (QStringList{"pc1403", "pc1402"}));
        QCOMPARE(order()->count(), library::trySettings({})["computers"].toArray().size());
        order()->select("pc1402");
        order()->move(-1);
        settle();
        QCOMPARE(order()->currentKey(), QString("pc1402"));
        order()->select("pc1600");
        order()->setFocus();
        QTest::keyClick(order(), Qt::Key_Space);
        settle();
        QCOMPARE(stored(), QString("device = pc1402, pc1403, pc1600\n"));
    }

    void a_checkbox_is_clicked() {
        open("device = pc1403, pc1600\n");
        dialog->showPage(SettingsDialog::Machines);
        settle();
        const QRect row = order()->visualItemRect(order()->item(0));
        QTest::mouseClick(order()->viewport(), Qt::LeftButton, {}, QPoint(row.left() + 33, row.center().y()));
        settle();
        QCOMPARE(order()->ticked(), QStringList{"pc1600"});
        // The last one stays: the library wants one.
        order()->toggle(0);
        settle();
        QVERIFY(!problem().isEmpty());
        QCOMPARE(order()->ticked(), QStringList{"pc1600"});
        texted<QPushButton>("Built-in order")->click();
        settle();
        QCOMPARE(problem(), QString());
        QCOMPARE(stored(), QString());
    }

    void a_port_for_one_machine() {
        open("");
        pick(named<QComboBox>("Serial port of the PC-1600"), "cu.usbserial-1420");
        auto* owner = named<QComboBox>("cu.usbserial-1420 belongs to");
        QCOMPARE(owner->currentText(), QString("PC-1600"));
        pick(owner, "PC-1500");
        QCOMPARE(named<QComboBox>("Serial port of the PC-1600")->currentText(), QString("automatic"));
        auto* flow = named<QCheckBox>("RTS/CTS for the PC-1600");
        QVERIFY(flow->isChecked());
        flow->click();
        settle();
        QCOMPARE(stored(), QString("pc1500.port = cu.usbserial-1420\npc1600.no-flowcontrol = true\n"));
    }

    void a_port_that_is_not_plugged_in() {
        open("pc1500.port = cu.usbserial-D30IUOSH\n");
        QCOMPARE(named<QComboBox>("Serial port of the PC-1500")->currentText(), QString("cu.usbserial-D30IUOSH (not connected)"));
        pick(named<QComboBox>("cu.usbserial-D30IUOSH belongs to"), "any machine");
        QCOMPARE(stored(), QString());
    }

    void links_of_a_machine() {
        open("");
        order()->select("pc1401");   // has only tapes
        settle();
        QVERIFY(!texted<QPushButton>("Edit links of the selected machine…")->isEnabled());
        order()->select("pc1600");
        settle();
        QTimer::singleShot(0, dialog.get(), [] {
            auto* d = qobject_cast<QDialog*>(QApplication::activeModalWidget());
            auto* list = d->findChild<OrderList*>();
            list->select("audio");
            list->toggle(list->currentRow());
            list->move(-2);
            d->accept();
        });
        texted<QPushButton>("Edit links of the selected machine…")->click();
        settle();
        QCOMPARE(stored(), QString("pc1600.link = audio, serial, emulator\n"));
    }

    void fields_and_defaults() {
        open("eol = cr\naudio.output = CalDigit\n");
        auto* out = named<QComboBox>("Audio output");
        QCOMPARE(out->currentText(), QString("CalDigit Thunderbolt 3 Audio"));
        pick(named<QComboBox>("Audio input"), "Microphone (system default)");
        auto* dir = named<QLineEdit>("Folder of the emulator’s sockets");
        dialog->showPage(SettingsDialog::Devices);
        dir->setFocus();
        dir->selectAll();
        QTest::keyClicks(dir, "/tmp/emu");   // still in the field at OK
        QCOMPARE(stored(), QString("eol = cr\naudio.output = CalDigit\naudio.input = Microphone\nemulator.dir = /tmp/emu\n"));
        open("eol = cr\naudio.output = CalDigit\n");
        dialog->showPage(SettingsDialog::General);
        dialog->restoreDefaults();
        settle();
        QCOMPARE(stored(), QString("audio.output = CalDigit\n"));
    }

    void detection() {
        open("");
        for (const char* t : {"Keywords", "Characters", "Structure", "Ports", "Trust the extension first"}) {
            QVERIFY(texted<QCheckBox>(t)->isChecked());
            texted<QCheckBox>(t)->click();
        }
        settle();
        QCOMPARE(stored(), QString("detect.device = \ndetect.extension = off\n"));
    }

    void lines_that_are_ignored_are_named() {
        open("colour = red\n");
        QVERIFY2(problem().contains("colour"), qPrintable(problem()));
    }

    // Through the window: its own settings take effect and are kept.
    void the_applications_own() {
        library::useSettings("");
        MainWindow window;
        QAction* action = nullptr;
        for (QAction* a : window.findChildren<QAction*>())
            if (a->text() == "&Settings…") action = a;
        QVERIFY(action);
        QTimer::singleShot(0, &window, [] {
            auto* d = qobject_cast<SettingsDialog*>(QApplication::activeModalWidget());
            for (auto* b : d->findChildren<QRadioButton*>())
                if (b->text().contains("Norton")) b->click();
            for (auto* b : d->findChildren<QCheckBox*>())
                if (b->text() == "Also for a single file") b->click();
            for (auto* b : d->findChildren<QComboBox*>()) {
                const int at = b->accessibleName() == "Levels of subfolders" ? b->findData(2) : b->accessibleName() == "Files shown at most" ? b->findData(50) : -1;
                if (at < 0) continue;
                b->setCurrentIndex(at);
                emit b->activated(at);
            }
            d->accept();
        });
        action->trigger();
        QVERIFY(action->shortcuts().contains(QKeySequence("F9")));
        const OwnSettings kept = OwnSettings::read(QSettings());
        QVERIFY(kept.commander && kept.askDelete);
        QCOMPARE(kept.levels, 2);
        QCOMPARE(kept.most, 50);
        QCOMPARE(kept.appearance, QString("system"));
    }
};

QTEST_MAIN(SettingsTest)
#include "settings_test.moc"
