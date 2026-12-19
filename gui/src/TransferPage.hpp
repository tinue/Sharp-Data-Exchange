// Put and Get: the file, the channel, the pocket computer, what to do there, and the transfer
// (docs/gui-design/README.md). One page for each direction.
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QSettings>
#include <QWidget>
#include <optional>

#include "Jobs.hpp"

class Faceplates;
class LinkCard;
class Links;
class Meter;
class OfferCard;
class Panel;
class QButtonGroup;
class QCheckBox;
class QComboBox;
class QLabel;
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

    void setFile(const QString& path);       // Put: what to send
    void setFolder(const QString& folder);   // Get: where to save
    const QString& folder() const { return folder_; }
    void restore(const QSettings& s);
    void save(QSettings& s) const;

    bool running() const { return state_ == Running; }
    bool canStart() const { return ready_ && !running(); }
    QString startText() const;   // "Send", "Start listening"
    // For the tests: nothing is being looked at or transferred.
    bool idle() const { return !looking_.busy() && !running_.busy(); }
    void progress(const QJsonObject& event);   // an event of the transfer (library.md)

public slots:
    void choose();   // the file, or the folder
    void start();
    void cancel();
    void dryRun();
    void showCommand();   // in the log, and on the clipboard

signals:
    void status(const QString& text);
    void changed();   // running() or canStart() is another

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
    Panel* stepsPanel();
    Panel* transferPanel();

    bool dropMisfits();   // choices that the file doesn't allow; whether there were any
    void look();          // examines the file and plans its transfer
    void planned(const QJsonObject& examined, const QJsonObject& plan, const QJsonObject& run, const QStringList& log);
    void showFile();
    void showChannels();
    void showPorts();
    void showComputer();
    void showSteps();
    void showButtons();
    void reset();         // back to "nothing sent yet"
    void say(const QString& line);
    void finish(State state, const QJsonObject& answer);
    void received(const QString& from);   // moves the files from there to the folder

    Channel* channel(const QString& key);
    QJsonObject request() const;          // as chosen by the user
    QJsonArray fits() const;              // the computers to choose from
    bool has(const QJsonValue& computer, const QString& link) const;
    QString nameOf(const QString& computer) const;
    QString computerName() const { return nameOf(plan_["device"].toString()); }
    QString link() const;                 // the channel in use
    QString command() const;
    QString brief(const QJsonValue& message) const;   // without the folders, which are shown

    const Direction direction_;
    Links* links_;
    State state_ = Idle;
    bool ready_ = false;

    QString file_, folder_;
    QStringList recent_;
    // The user's choices; empty: as the library decides.
    QString device_, link_;
    std::optional<bool> flow_;
    QString format_;

    QJsonObject examined_, plan_, dry_, asked_;
    QStringList lines_;           // the preview's
    qint64 done_ = 0, total_ = 0;

    QLabel *fileName_ = nullptr, *fileFolder_ = nullptr;
    QLabel *holds_ = nullptr, *fits_ = nullptr, *sends_ = nullptr;
    QComboBox* recentBox_ = nullptr;
    QButtonGroup* channelGroup_ = nullptr;
    QList<Channel> channels_;
    QStackedWidget* settings_ = nullptr;
    QCheckBox* flowBox_ = nullptr;
    QLabel* socket_ = nullptr;
    Faceplates* plates_ = nullptr;
    QComboBox* computer_ = nullptr;
    QLabel* why_ = nullptr;
    Panel* steps_ = nullptr;
    QCheckBox* showSteps_ = nullptr;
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

    Jobs looking_, running_;      // last: they end before the widgets
};
