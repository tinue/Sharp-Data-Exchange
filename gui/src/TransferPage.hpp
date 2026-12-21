// Put and Get (D33): a folder's files, the channel with the form a file is sent or written in, the
// pocket computer with the steps to type on it, and the transfer (docs/gui-design/README.md).
// One page for each direction.
#pragma once

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QSettings>
#include <QTimer>
#include <QWidget>
#include <optional>

#include "Jobs.hpp"

class Faceplates;
class FileTree;
class LinkCard;
class Links;
class Meter;
class OfferCard;
class Panel;
class QButtonGroup;
class QCheckBox;
class QComboBox;
class QLabel;
class QLineEdit;
class QPlainTextEdit;
class QPushButton;
class QStackedWidget;
class QVBoxLayout;
class ResultBox;

class TransferPage : public QWidget {
    Q_OBJECT
public:
    enum Direction { Put, Get };
    TransferPage(Direction direction, Links* links, QWidget* parent = nullptr);

    void setFile(const QString& path);       // Put: shows its folder and picks it
    void setFolder(const QString& folder);   // of the files to send, or to save to
    const QString& folder() const { return folder_; }
    FileTree* files() const { return tree_; }
    void setActive(bool on);                  // whether the page is in front: only then it plans
    void settingsChanged();                   // those shared with `sde`
    void setRecent(int keep, bool forget);    // how many folders the list keeps
    const QStringList& recent() const { return recent_; }
    void restore(const QSettings& s);
    void save(QSettings& s) const;

    bool running() const { return state_ == Running; }
    bool canStart() const { return ready_ && !running(); }
    QString startText() const;   // "Send 1,104 bytes", "Play tape", "Start listening"
    // For the tests: nothing is being looked at or transferred.
    bool idle() const { return !looking_.busy() && !running_.busy() && !typing_.isActive(); }
    void progress(const QJsonObject& event);   // an event of the transfer (library.md)

public slots:
    void choose();         // the file to send, or the folder to save to
    void chooseFolder();
    void start();
    void cancel();
    void dryRun();
    void showCommand();   // in the log, and on the clipboard

signals:
    void status(const QString& text);
    void changed();   // running(), canStart() or startText() is another

protected:
    void dragEnterEvent(QDragEnterEvent* e) override;
    void dropEvent(QDropEvent* e) override;

private:
    enum State { Idle, Running, Done, Cancelled, Failed };
    struct Channel {
        QString key;
        LinkCard* card = nullptr;
        QComboBox* port = nullptr;   // the first entry: chosen by the settings
    };

    Panel* filePanel();
    Panel* channelPanel();
    Panel* computerPanel();
    Panel* transferPanel();

    void picked();        // another file, or the same one changed
    bool dropMisfits();   // choices that the file doesn't allow; whether there were any
    void look();          // examines the file and plans its transfer
    void planned(const QJsonObject& examined, const QJsonObject& plan, const QJsonObject& run, const QStringList& log);
    void showFolder();
    void showFile();
    void showChannels();
    void showPorts();
    void showForms();
    void showAddresses();
    void showComputer();
    void showSteps();
    void showButtons();
    void showArriving(const QString& name = {});   // Get: the row of the file to come
    void reset();         // back to "nothing sent yet"
    void say(const QString& line);
    void finish(State state, const QJsonObject& answer);
    void received(const QString& from);   // moves the files from there to the folder

    Channel* channel(const QString& key);
    QJsonObject request() const;          // as chosen by the user
    QJsonArray fits() const;              // the computers to choose from
    QJsonArray forms() const;             // a file can be sent, or written, in
    QJsonObject form() const;             // the one in use
    QString addressError() const;
    QString fileName() const;
    bool has(const QJsonValue& computer, const QString& link) const;
    QString nameOf(const QString& computer) const;
    QString computerName() const { return nameOf(plan_["device"].toString()); }
    QString link() const;                 // the channel in use
    QString command() const;
    QString brief(QString text) const;   // without the folders, which are shown

    const Direction direction_;
    Links* links_;
    State state_ = Idle;
    bool ready_ = false;
    bool active_ = true, stale_ = false;

    QString file_, folder_;
    int keep_ = 10;
    QStringList recent_;   // folders, the last one first
    // The user's choices; empty: as the library decides.
    QString device_, link_;
    std::optional<bool> flow_;
    QHash<QString, QJsonObject> chosenForm_;   // per file; a Get has one
    QString usualForm_;                        // without a choice
    std::optional<QString> load_, run_;        // as typed
    QString ownLoad_, ownRun_;                 // the file's own

    QJsonObject examined_, plan_, dry_, asked_;
    QStringList lines_;           // the preview's
    qint64 done_ = 0, total_ = 0;

    FileTree* tree_ = nullptr;
    QComboBox* folderBox_ = nullptr;
    QLabel* about_ = nullptr;          // the file picked
    QLineEdit* name_ = nullptr;        // Get: of the file to come
    QLabel *from_ = nullptr, *to_ = nullptr;
    QButtonGroup *channelGroup_ = nullptr, *formGroup_ = nullptr;
    QList<Channel> channels_;
    QStackedWidget* settings_ = nullptr;
    QCheckBox* flowBox_ = nullptr;
    QLabel* socket_ = nullptr;
    QVBoxLayout* forms_ = nullptr;
    QJsonArray shownForms_;
    QWidget* addresses_ = nullptr;
    QLineEdit *loadField_ = nullptr, *runField_ = nullptr;
    QLabel* addressNote_ = nullptr;
    QLabel* fixed_ = nullptr;          // who decides the computer
    Faceplates* plates_ = nullptr;
    QComboBox* computer_ = nullptr;
    QLabel *why_ = nullptr, *stepsTitle_ = nullptr;
    QVBoxLayout* rows_ = nullptr;
    QPlainTextEdit* lcd_ = nullptr;
    QWidget* tape_ = nullptr;     // what a tape being received shows
    QLabel *leadIn_ = nullptr, *header_ = nullptr, *data_ = nullptr;
    Meter* level_ = nullptr;
    QLabel* levelText_ = nullptr;
    QLabel *what_ = nullptr, *count_ = nullptr;
    Meter* bar_ = nullptr;
    ResultBox* result_ = nullptr;
    QPushButton *go_ = nullptr, *dryRun_ = nullptr, *command_ = nullptr;
    QList<QWidget*> choices_;     // disabled while a transfer runs

    QTimer typing_;
    Jobs looking_, running_;      // last: they end before the widgets
};
