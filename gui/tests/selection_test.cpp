// The logic of a selection on real files, examined by the library.
#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QTemporaryDir>
#include <QTest>

#include "Filter.hpp"
#include "Library.hpp"
#include "Selection.hpp"

using namespace selection;

class SelectionTest : public QObject {
    Q_OBJECT
    QTemporaryDir dir;

    File file(const QString& name, const QByteArray& data, const QString& device = {}) {
        const QString path = dir.filePath(name);
        QFile f(path);
        if (!f.open(QIODevice::WriteOnly)) qFatal("cannot write");
        f.write(data);
        f.close();
        QJsonObject r{{"input", path}};
        if (!device.isEmpty()) r["device"] = device;
        return {name, path, library::examine(r)};
    }
    static QStringList names(const QList<File>& files) {
        QStringList n;
        for (const Offer& o : offers(files)) n.append(o.conversion);
        return n;
    }

private slots:
    void filters() {
        const auto all = [](const QString& text, const QStringList& names) {
            const Filter f(text);
            return std::all_of(names.begin(), names.end(), [&](const QString& n) { return f.matches(n); });
        };
        const auto none = [](const QString& text, const QStringList& names) {
            const Filter f(text);
            return std::none_of(names.begin(), names.end(), [&](const QString& n) { return f.matches(n); });
        };
        QVERIFY(Filter("").isEmpty() && Filter(" , ").isEmpty());
        QVERIFY(all("DWX.*", {"DWX.BAS", "dwx.bin", "DWX", "dwx.old.bas"}) && none("DWX.*", {"DWX2.BAS", "ADWX.BAS"}));
        QVERIFY(all("*.BAS,*.BIN", {"a.bas", "B.Bin"}) && none("*.BAS , *.BIN", {"a.bbas", "bas", "a.bas.txt"}));
        QVERIFY(all("*.*", {"a.bas", "README"}) && all("*", {"a.bas", "README"}));
        QVERIFY(all("dwx", {"MyDWX2.bas"}) && none("dwx", {"dw.x"}));
        QVERIFY(all("G?.bas", {"g1.bas"}) && none("G?.bas", {"g.bas", "g12.bas"}));
        QVERIFY(all("a[1]+.*", {"A[1]+.bas"}) && none("a[1].*", {"a1.bas"}));   // only * and ? are special
        QVERIFY(all(QString::fromUtf8("\u00fc.*"), {QString::fromUtf8("u\u0308.bas")}));
    }
    void initTestCase() { library::useSettings(""); }

    // A file whose computer is fixed decides for the others.
    void computersOfAFileThatFitsSeveral() {
        const File any = file("any.bas", "10 PRINT 1\n");
        Computers c = computers({any}, {});
        QVERIFY(c.canChoose());
        QCOMPARE(c.wanted, QStringList{""});
        QCOMPARE(computers({any}, "pc1403").wanted, QStringList{"pc1403"});
        QCOMPARE(computers({any}, "pc9").wanted, QStringList{""});
        // A file whose computer is fixed decides for the others.
        const File source = file("s.asm", ".cpu sc61860\n.machine pc1403\n.org 0x8030\nrtn\n");
        QCOMPARE(source.devices().size(), 1);
        c = computers({any, source}, "pc1500");
        QVERIFY(!c.canChoose());
        QCOMPARE(c.wanted, (QStringList{"pc1403", ""}));
    }

    // As on Windows, where the library may use either separator.
    void messagesWithoutThePlace() {
        const Place folder = Place::in("C:/progs");
        QCOMPARE(withoutPlace("C:/progs/A.BAS and C:\\progs\\B.BAS exist", folder, '\\'), QString("A.BAS and B.BAS exist"));
        const Place side{"C:/progs", "C:/progs/P.floppy.yaml", 1};
        QCOMPARE(withoutPlace("C:\\progs\\P.floppy.yaml:1:A.BAS exists", side, '\\'), QString("A.BAS exists"));
        QCOMPARE(withoutPlace("/progs/A.BAS exists", Place::in("/progs"), '/'), QString("A.BAS exists"));
    }

    void offersFitAllFiles() {
        const File listing = file("a.bas", "10 PRINT 1\n", "pc1500");
        const File text = file("t.txt", "Hello\n");
        QCOMPARE(names({listing}), (QStringList{"tokenize", "tape", "tape-image", "bare-lines", "copy"}));
        QCOMPARE(offers({listing})[0].title, QString("Tokenize"));
        QCOMPARE(names({listing, text}), QStringList{"copy"});
        QCOMPARE(names({}), QStringList{});
    }

    void addressFields() {
        const File source = file("s.asm", ".cpu sc61860\n.machine pc1403\n.org 0x8030\n.entry go\ngo: rtn\n");
        const File bytes = file("b.bin", QByteArray("\x02\x01\x03\x00\x37", 5), "pc1403");
        Addresses a = addresses({source}, "assemble");
        QVERIFY(a.load && a.run && a.fromSource && !a.required);
        QCOMPARE(a.loadDefault, QString("8030"));
        a = addresses({source}, "tape");
        QVERIFY(a.load && !a.run);
        a = addresses({bytes}, "add-header");
        QVERIFY(a.load && a.run && a.required);
        QVERIFY(!addresses({source, bytes}, "tape").load);
        QVERIFY(!addresses({source}, "copy").load);

        // What can't be changed is shown, with what becomes of it.
        a = addresses({source}, "copy");
        QCOMPARE(a.ownLoad, QString("8030"));
        QCOMPARE(a.why, QString("The addresses stay in the source"));
        const File saved = file("S.BIN", QByteArray("\xFF\x30\x00\x00\x10\x03\x00\x00\x30\x80\x00\x31\x80\x00\x00\x0F\x02\x01\x37", 19));
        a = addresses({saved}, "copy");
        QVERIFY(!a.load && !a.run);
        QCOMPARE(a.ownLoad + ' ' + a.ownRun, QString("8030 8031"));
        QCOMPARE(a.why, QString("The addresses will be copied"));
        QCOMPARE(addresses({saved}, "strip-header").why, QString("The addresses will be stripped"));
        QCOMPARE(addresses({saved}, "tape").why, QString("The load address will be copied, the run address will be stripped"));
        const File basic = file("a.bas", "10 PRINT 1\n");
        QCOMPARE(addresses({basic}, "tokenize").why, QString("This file has no addresses"));
        QCOMPARE(addresses({basic, saved}, "copy").why, QString("S.BIN: The addresses will be copied"));
        QCOMPARE(addresses({saved, saved}, "copy").why, QString("The addresses will be copied"));
        const File bad = file("bad.asm", ".cpu sc61860\n.machine pc1403\n.org 0x8030\nnonsense Y\n");
        QCOMPARE(addresses({bad}, "copy").why, QString("The source does not assemble"));

        // Only what differs from the source is asked for.
        a = addresses({source}, "assemble");
        QJsonObject r = request(source, {}, {"assemble", "8030", "&8031"}, a, Place::in("/out"));
        QVERIFY(!r.contains("start_address"));
        QCOMPARE(r["run_address"].toInt(), 0x8031);
        r = request(bytes, "pc1403", {"tape", "0xE030", "E031"}, addresses({bytes}, "tape"), Place::in("/out"));
        QCOMPARE(r["start_address"].toInt(), 0xE030);
        QVERIFY(!r.contains("run_address"));
        QCOMPARE(r["format"].toString(), QString("wav"));
    }

    void typedAddresses() {
        QCOMPARE(parseAddress(" &40c5 ").value(), 0x40C5u);
        QCOMPARE(parseAddress("1C000").value(), 0x1C000u);
        QVERIFY(!parseAddress("") && !parseAddress("40G5") && !parseAddress("1234567"));
        QCOMPARE(formatAddress(0xC5), QString("00C5"));
    }
};

QTEST_GUILESS_MAIN(SelectionTest)
#include "selection_test.moc"
