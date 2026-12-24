// The Settings dialog (docs/gui-design/README.md, "Settings"). The settings shared with `sde` are
// the library's: each change is tried there and the answer shown. Nothing is stored before OK.
#pragma once

#include <QDialog>
#include <QJsonObject>
#include <QSettings>

#include "Jobs.hpp"
#include "Widgets.hpp"

class Links;
class QCheckBox;
class QComboBox;
class QLabel;
class QLineEdit;
class QListWidget;
class QStackedWidget;
class QVBoxLayout;

// What only this application has (D13).
struct OwnSettings {
    QString appearance = "system";   // or "light", "dark"
    bool askDelete = false;          // before a single file, too
    bool startHome = false;          // not with the folders of the last time
    int recent = 10;                 // places the lists keep
    int levels = 5;                  // of subfolders in the list at the left
    int most = 20;                   // files in it
    bool commander = false;          // Norton Commander keys
    static OwnSettings read(const QSettings& s);
    void write(QSettings& s) const;
    bool operator==(const OwnSettings&) const = default;
};

class SettingsDialog : public QDialog {
    Q_OBJECT
public:
    enum Page { General, Machines, Devices, Folders, Keyboard };
    SettingsDialog(const OwnSettings& own, const QStringList& recent, Links* links, QWidget* parent = nullptr);

    void showPage(Page page);
    const OwnSettings& own() const { return own_; }
    bool forgetRecent() const { return forget_; }
    const QJsonObject& changes() const { return changes_; }   // not stored yet
    bool idle() const { return !asking_.busy(); }             // for the tests

public slots:
    void accept() override;
    void restoreDefaults();   // of the page shown

private:
    struct Row {                 // of the table "Per machine"
        QString key;
        QWidget* line = nullptr;
        Chips* links = nullptr;
        QComboBox* port = nullptr;
        QCheckBox* flow = nullptr;
    };

    QWidget* generalPage();
    QWidget* machinesPage();
    QWidget* devicesPage();
    QWidget* foldersPage();
    QWidget* keyboardPage();
    void folderField(QLineEdit* field, const QString& key);

    void change(const QString& key, const QJsonValue& value);   // null: the default
    void change(const QJsonObject& several);
    void ask();                  // what is connected, with the settings as they are here
    void showAll();
    void showMachines();
    void showCurrent();          // the machine selected in the list
    void showDevices();
    void showPorts();
    void showFolders();
    void showOrigins();
    void say(const QString& problem);
    void editLinks();
    void tone();
    void level(bool on);
    void chooseFolder(const QString& key);

    QJsonObject setting(const QString& key) const { return now_["settings"][key].toObject(); }
    QString value(const QString& key) const { return setting(key)["value"].toString(); }
    QStringList keys() const;                    // of the computers, in the library's order
    QJsonObject computer(const QString& key) const;
    QStringList pageKeys(Page page) const;
    Origin* origin(const QString& key);          // shows where `key` comes from
    Origin* ownOrigin(std::function<bool()> changed, std::function<void()> reset);
    template <class T> Origin* ownOrigin(T OwnSettings::*field) {
        return ownOrigin([this, field] { return own_.*field != OwnSettings().*field; },
                         [this, field] { own_.*field = OwnSettings().*field; });
    }

    OwnSettings own_;
    QStringList recent_;
    bool forget_ = false;
    Links* links_;
    QJsonObject changes_, now_, connected_;

    QListWidget* pages_ = nullptr;
    QStackedWidget* stack_ = nullptr;
    QLabel *title_ = nullptr, *hint_ = nullptr, *problem_ = nullptr;
    QList<std::pair<QString, Origin*>> origins_;
    QList<std::pair<std::function<bool()>, Origin*>> ownOrigins_;
    QList<std::function<void()>> refresh_;       // the simple fields
    QList<std::function<void()>> typed_;         // takes what stands in a text field

    OrderList* order_ = nullptr;
    QList<Row> rows_;
    QPushButton* editLinks_ = nullptr;
    QVBoxLayout* portLines_ = nullptr;
    QComboBox *output_ = nullptr, *input_ = nullptr;
    QLabel* ownDevices_ = nullptr;
    QPushButton *tone_ = nullptr, *listen_ = nullptr;
    Meter* meter_ = nullptr;
    QLabel *levelText_ = nullptr, *socket_ = nullptr;
    QListWidget* recentList_ = nullptr;

    Jobs asking_, sounding_, listening_;   // last: they end before the widgets
};
