// The Transfer screen for the tests: real widgets, the real library, files in a temporary folder.
// With SDE_GUI_SHOTS=<folder> pictures of the window are saved there.
#pragma once

#include <QAbstractItemModel>
#include <QApplication>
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
#include <memory>

#include "Library.hpp"
#include "Links.hpp"
#include "MainWindow.hpp"
#include "Selection.hpp"
#include "Theme.hpp"
#include "TransferPage.hpp"
#include "Widgets.hpp"

class Screen : public QObject {
    Q_OBJECT
protected:
    static constexpr auto From = PlacePanel::From;
    static constexpr auto To = PlacePanel::To;
    std::unique_ptr<QTemporaryDir> dir;
    std::unique_ptr<MainWindow> window;
    TransferPage* page = nullptr;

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
    // Sending the SDE Manager takes 5 s, on a busy CI machine twice that.
    void settle() { QTRY_VERIFY_WITH_TIMEOUT(page->idle(), 30000); }

    // The window with the folder `from` at the left and `to` at the right.
    void open(const QString& from, const QString& to) {
        window = std::make_unique<MainWindow>();
        page = window->page();
        page->setFolder(From, from);
        page->setFolder(To, to);
        if (qEnvironmentVariableIsSet("SDE_GUI_SHOTS")) window->setAttribute(Qt::WA_DontShowOnScreen);
        window->show();
        QTRY_VERIFY(!window->links()->now().isEmpty());
        settle();
    }
    void connected(const QJsonObject& what) {
        library::pretendConnected(what);
        if (!window) return;
        const QJsonObject now = library::links();
        window->links()->refresh();
        QTRY_COMPARE(window->links()->now(), now);
        settle();
    }

    // ── Doing
    void choose(const QStringList& names) {
        page->from()->tree()->choose(names);
        settle();
    }
    void click(const QString& file, Qt::KeyboardModifiers m = {}) {
        FileTree* t = page->from()->tree();
        const auto* rows = t->model();
        for (int i = 0; i < rows->rowCount(); ++i)
            if (const QModelIndex x = rows->index(i, FileModel::Name); x.data() == file) {
                QTest::mouseClick(t->viewport(), Qt::LeftButton, m, t->visualRect(x).center());
                return settle();
            }
        qFatal("no file %s", qPrintable(file));
    }
    QPushButton* place(PlacePanel::Side side, const QString& name) const { return named<QPushButton>((side == From ? "From: " : "To: ") + name); }
    void go(PlacePanel::Side side, const QString& name) {   // to a place
        if (!place(side, name)->isEnabled()) qFatal("%s is off: %s", qPrintable(name), qPrintable(place(side, name)->toolTip()));
        place(side, name)->click();
        settle();
    }
    void pick(const QString& form) {
        for (auto* c : page->channel()->findChildren<OfferCard*>())
            if (c->property("form") == form && c->isVisibleTo(page)) {
                c->click();
                break;
            }
        settle();
    }
    void pick(QComboBox* box, int i) {
        box->setCurrentIndex(i);
        emit box->activated(i);
        settle();
    }
    void type(const QString& field, const QString& text) {
        auto* f = named<QLineEdit>(field);
        f->selectAll();
        if (text.isEmpty()) QTest::keyClick(f, Qt::Key_Backspace);
        else QTest::keyClicks(f, text);
        settle();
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

    // Which files are shown at the left, typed and finished with Return.
    void filter(const QString& text) {
        type("From: which files are shown", text);
        QTest::keyClick(named<QLineEdit>("From: which files are shown"), Qt::Key_Return);
        settle();
    }

    // ── Seeing
    template <class T> T* named(const QString& name) const {
        for (T* w : page->findChildren<T*>())
            if (w->accessibleName() == name) return w;
        qFatal("no widget %s", qPrintable(name));
    }
    QCheckBox* checkBox(const QString& start) const {
        for (auto* b : page->findChildren<QCheckBox*>())
            if (b->text().startsWith(start)) return b;
        qFatal("no checkbox %s", qPrintable(start));
    }
    QPushButton* press(const QString& start) const {
        for (auto* b : page->findChildren<QPushButton*>())
            if (b->text().startsWith(start)) return b;
        qFatal("no button %s", qPrintable(start));
    }
    // What switches a channel on and off, in the middle: the button, and how it stands.
    QPushButton* connector() const { return page->channel()->findChild<QPushButton*>("connect"); }
    QString note() const { return page->channel()->findChild<QLabel*>("connectNote")->text(); }
    QPushButton* go() const { return page->findChild<QPushButton*>("go"); }
    QAbstractButton* carrier(const QString& key) const {
        for (auto* b : page->channel()->findChildren<QAbstractButton*>())
            if (b->property("carrier") == key && b->isVisibleTo(page)) return b;   // not one that is about to be deleted
        qFatal("nothing carries it by %s", qPrintable(key));
    }
    void carry(const QString& key) {
        carrier(key)->click();
        settle();
    }
    // As shown: * the one in use, ! refused, (d) the default.
    QStringList carriers() const {
        QStringList s;
        for (auto* b : page->channel()->findChildren<QAbstractButton*>())
            if (const QString key = b->property("carrier").toString(); !key.isEmpty() && b->isVisibleTo(page)) {
                auto* l = qobject_cast<LinkCard*>(b);
                s.append(key + (b->isChecked() ? "*" : "") + (b->isEnabled() ? "" : "!") + (l && l->usual() ? "(d)" : ""));
            }
        return s;
    }
    QStringList offered() const {
        QStringList s;
        for (auto* c : page->channel()->findChildren<OfferCard*>())
            if (const QString f = c->property("form").toString(); !f.isEmpty() && c->isVisibleTo(page)) s.append(f + (c->isEnabled() ? "" : "!"));
        return s;
    }
    QString form() const {
        for (auto* c : page->channel()->findChildren<OfferCard*>())
            if (c->isChecked() && c->isVisibleTo(page) && !c->property("form").toString().isEmpty()) return c->property("form").toString();
        return {};
    }
    QString said() const { return page->bottom()->lines().join('\n'); }
    QString outcome() const { return page->bottom()->outcome(); }
    QString command() const { return page->bottom()->command(); }
    QComboBox* computer(PlacePanel::Side side = To) const { return named<QComboBox>(side == To ? "To: pocket computer" : "From: pocket computer"); }
    QLineEdit* load() const { return named<QLineEdit>("Load address"); }
    QLineEdit* run() const { return named<QLineEdit>("Run address"); }
    // The rows at the right with a state: "a.bbas new".
    QStringList states() const {
        QStringList s;
        const auto* m = page->to()->tree()->model();
        for (int i = 0; i < m->rowCount(); ++i)
            if (const QString st = m->index(i, FileModel::Last).data().toString(); !st.isEmpty())
                s.append(m->index(i, FileModel::Name).data().toString() + ' ' + st);
        return s;
    }
    QStringList typed() const {   // what the steps say to type
        QStringList s;
        for (auto* l : (page->way() == TransferPage::Receive ? page->from() : page->to())->findChildren<QLabel*>("lcd"))
            if (l->isVisibleTo(page)) s.append(l->text());
        return s;
    }
    void shot(const QString& name) {
        const QString to = qEnvironmentVariable("SDE_GUI_SHOTS");
        if (!to.isEmpty()) QTest::qWait(50);   // new rows and texts are laid out later
        if (!to.isEmpty()) window->grab().save(to + '/' + name + ".png");
    }
};
