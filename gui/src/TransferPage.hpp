// The Transfer screen (D35): From, Channel and To, and the bottom panel under them. This class
// holds what was chosen and asks the library what follows from it; the panels only show it.
//   TransferPage.cpp   the places, the channel and the file actions
//   Converting.cpp     files to files
//   Manager.cpp        the drives of a PC-1600, through the SDE Manager
//   Sending.cpp        to and from a pocket computer or the emulator, and the disk drive X:
#pragma once

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QSettings>
#include <QTimer>
#include <QWidget>
#include <optional>

#include "BottomPanel.hpp"
#include "ChannelPanel.hpp"
#include "FileTree.hpp"
#include "Jobs.hpp"
#include "PlacePanel.hpp"
#include "Selection.hpp"

class Links;
class QSplitter;

class TransferPage : public QWidget {
    Q_OBJECT
public:
    explicit TransferPage(Links* links, QWidget* parent = nullptr);
    ~TransferPage() override;

    enum Way { Convert, Send, Load, Receive };
    Way way() const { return way_; }
    PlacePanel* from() const { return from_; }
    PlacePanel* to() const { return to_; }
    PlacePanel* panel(PlacePanel::Side s) const { return s == PlacePanel::From ? from_ : to_; }
    ChannelPanel* channel() const { return channel_; }
    BottomPanel* bottom() const { return bottom_; }

    // As clicked. A place that makes the other side impossible turns that into a folder, until
    // it is possible again.
    void pick(PlacePanel::Side side, Where w);
    void setFolder(PlacePanel::Side side, const QString& folder);
    void setImage(PlacePanel::Side side, const QString& image, int disk);
    void setFile(const QString& path);         // shows its folder at the left and selects it
    void pickLink(const QString& key);
    void setWhole(bool on);                    // the folder as drive X:, not one file
    bool whole() const { return serves_; }

    FileTree* active() const;                  // the list the file actions work on
    void settingsChanged();                    // those shared with `sde`
    void setAskDelete(bool on) { askDelete_ = on; }
    void setRecent(int keep, bool forget);
    void setLimits(int levels, int most) { from_->setLimits(levels, most); }
    QStringList recent() const { return from_->recent() + to_->recent(); }
    void restore(QSettings& s);
    void save(QSettings& s) const;

    bool busy() const { return state_ == Running; }
    bool serving() const { return stop_ && serves_; }
    bool asking() const { return stop_ && !serves_; }     // the SDE Manager
    bool connected() const { return online_; }            // to it
    bool canGo() const { return busy() ? !stopping() && !connecting() : ready_; }
    bool canDry() const;
    QString goText() const;                    // the main button
    // For the tests: nothing is being looked at, planned or transferred.
    bool idle() const { return !looking_.busy() && !planning_.busy() && !running_.busy() && !(serving_.busy() && asking()) && !typing_.isActive(); }
    void progress(const QJsonObject& event);   // an event of the transfer (library.md)

public slots:
    void go();             // or cancels, or stops the drive
    void cancel();
    void dryRun();
    void swap();
    void copyCommand();
    void chooseFrom();
    void chooseTo();
    void newImage();
    void info();
    void rename();
    void remove();
    void selectAll();
    void selectNone();

signals:
    void status(const QString& text);
    void changed();        // busy(), canGo(), goText() or way() is another

protected:
    void dragEnterEvent(QDragEnterEvent* e) override;
    void dropEvent(QDropEvent* e) override;

private:
    enum State { Idle, Running, Done, Cancelled, Failed };

    // ── TransferPage.cpp
    QJsonObject pairs(Where from, Where to) const;
    void resolve();                            // the places in effect, after one was picked
    void apply(const QJsonObject& pairs);      // shows them
    void refresh();                            // other files or links: the sides stay
    void look();                               // what follows from the choices
    void resetLink();                          // to the target's default (D36)
    void keepManager() { link_ = "manager", linkFor_ = managed_; }   // the connection stays
    void showButtons();
    void showPicked();                         // the line over the list at the left
    void orderTabs();                          // From, To, Channel, main button (D34)
    QString brief(QString text) const;         // without the folders, which are shown
    std::optional<FileRow> oneFile() const;
    void renameFile(FileTree* tree, const FileRow& file, const QString& name);
    void addressTyped(const QString& load, const QString& run);
    void moveRun();                            // D37

    // ── Converting.cpp
    struct Preview {                           // one selected file's outcome, as planned
        QJsonObject request, answer;
        QStringList log;
        QString name;                          // in the target, if not the usual one
        bool typed = false;                    // by the user, else proposed
        bool refused = false;
    };
    struct Conflict {
        QString why;
        bool exists = false;                   // it is only the file there that is in the way
    };
    void lookConvert();
    void showConvert();
    void showConvertAddresses();
    void planConvert();
    void showPreview(const QList<Preview>& previews);
    Conflict conflict(const QJsonArray& writes, const QHash<QString, QString>& claimed, bool full) const;
    void showConvertCounts();
    void convert();
    selection::Offer offer() const;            // the one in use; empty if there is none
    QString conversion() const;                // its name
    selection::Choice convertChoice() const;   // with the addresses as typed, else the source's
    QString convertAddressError() const;
    QString nameKey(const QString& input) const;
    void nameEdited(const FileRow& row, const QString& name);

    // ── Sending.cpp
    QString file() const;                      // to send
    QString fileName() const;
    // For deviceOf_: none if it isn't one file that is sent.
    QString deviceFile() const { return serves_ || besideFloppy() ? QString() : file_; }
    QJsonObject request() const;               // as chosen by the user
    struct Given {
        QString ownLoad, ownRun;               // in the file
        QString load, run;                     // as typed, else its own
    };
    Given given() const;                       // the addresses of the file to send
    bool dropMisfits();                        // choices that no longer fit; whether there were any
    void lookTransfer();
    void planned(const QJsonObject& examined, const QJsonObject& plan, const QJsonObject& run, const QStringList& log);
    void showTransfer();
    void showCarriers();
    void showForms();
    void showTransferAddresses();
    void showDevice();
    QList<PlacePanel::Step> steps() const;
    // One of the library's steps before the command that loads; none if it is that one.
    static std::optional<PlacePanel::Step> setupStep(const QJsonValue& step);
    void showArriving(const QString& name = {});
    QString deviceKey() const;                 // the computer in use, also before there is a plan
    QString deviceName() const;
    QString nameOf(const QString& computer) const;
    QJsonArray choice() const;                 // the computers to choose from
    QJsonArray carriers() const;
    QString link() const;                      // in use
    QJsonObject form() const;                  // in use
    QString transferAddressError() const;
    void start();
    void finish(State state, const QJsonObject& answer);
    void received(const QString& from);        // moves the files from there to the folder

    // ── Manager.cpp
    enum class Ask { Connect, List, Put, Get, Delete };
    // Of the middle, where the manager is started; the rest is a transfer, at the bottom.
    bool connecting() const { return asking() && (doing_ == Ask::Connect || (doing_ == Ask::List && !onDrive())); }
    PlacePanel* deviceSide() const;            // the one with a pocket computer or the emulator
    bool besideFloppy() const;                 // with a floppy image on the other
    void manage();                             // decides the four below, from the choices and the links
    bool onDrive() const { return online_ && !managed_.isEmpty() && !drive_.isEmpty(); }
    QString reached() const;
    QJsonObject reach() const;                 // for the library
    QString managerState() const;
    QList<PlacePanel::Drive> drives(const QString& computer) const;
    void pickDrive(const QString& key);
    void lookManager();
    void showManager(const QJsonObject& steps);
    void showDrives();
    void showConnect();
    void connectClicked();
    void disconnectManager();
    void watch();                              // until it ends, or something is to be done
    void wentOffline(const QString& why, bool left = false);
    QString managerGoText() const;
    void goManaged();
    void readAgain();
    void ask(Ask what, QJsonObject request, qint64 total = 0);
    void heardFrom(Ask what, const QJsonObject& event);
    void answered(Ask what, const QJsonObject& answer);
    void leaveManager(const QString& device);  // for the usual links to this one

    void showServe();
    QString servePort() const;
    QString serveProblem() const;
    void serve();
    void heard(const QJsonObject& event);
    void served(const QJsonObject& answer);
    bool stopping() const { return stop_ && stop_->cancelled(); }

    Links* links_;
    PlacePanel *from_, *to_;
    ChannelPanel* channel_;
    BottomPanel* bottom_;
    QSplitter *columns_, *rows_;

    Where want_[2] = {Where::Folder, Where::Folder};
    PlacePanel::Side last_ = PlacePanel::To;
    Way way_ = Convert;
    QList<QStringList> fits_;                  // the computers of the selected files, as far as known
    QString problem_;                          // why this pair doesn't work with what is selected now
    QString driveNote_;                        // drive X:, how it is or how it ended
    bool driveBad_ = false;
    bool serves_ = false, whole_ = false;
    State state_ = Idle;
    bool ready_ = false;                       // the main button does what is shown
    QString goTip_;                            // why not
    bool settling_ = false;
    bool report_ = false;                      // the bottom panel tells what has happened
    bool askDelete_ = false;

    // The user's choices; empty: as the library decides.
    QString link_, port_;
    std::optional<bool> flow_;
    QString linkFor_, shownLink_, shownFor_;   // the computer the link was chosen for; what was shown last
    struct Typed {
        std::optional<QString> load, run;
    };
    QHash<QString, Typed> typed_;              // addresses, per file
    QHash<QString, QString> deviceOf_;         // per file to send; "" without one
    QHash<QString, QJsonObject> formOf_;       // per file to send
    QString receiver_, writeAs_;               // to receive: the computer and the form
    QHash<QString, QString> names_;            // typed for the target, by nameKey
    QString conversion_, machine_;             // kept while they are offered

    // The SDE Manager
    QString managed_;                          // the computer whose drives are used; empty: none
    bool online_ = false;                      // it has answered, and nothing has changed since
    QString reached_;                          // where
    QJsonArray drives_;                        // as it answered
    QString drive_, lastDrive_;                // "S2:", in use and chosen last
    QString lost_;                             // how the last connection failed or ended
    bool left_ = false;                        // ended here, with the button
    bool cut_ = false;                         // that was during a transfer
    Ask doing_ = Ask::Connect;
    QString connectNote_;                      // how far it is, or why it can't be
    bool canConnect_ = false;
    QList<PlacePanel::Step> start_;            // what to do on the PC-1600 before

    // Converting
    QList<selection::File> files_;
    QList<selection::Offer> offers_;           // for files_
    selection::Computers computers_;
    selection::Addresses addresses_;
    QList<Preview> previews_;

    // Sending and receiving
    QString file_;
    QJsonObject examined_, plan_, dry_, asked_, error_;
    QStringList lines_;
    qint64 done_ = 0, total_ = 0;
    std::shared_ptr<Canceller> stop_;          // of the drive X: or the SDE Manager; not the Jobs' own, which would drop its answer

    QTimer typing_, tabs_, watch_;
    Jobs looking_, planning_, running_, serving_;   // last: they end before the widgets
};
