// Convert: source, converter, target, and what will happen (docs/gui-design/README.md).
#pragma once

#include <QSettings>
#include <QTimer>
#include <QWidget>

#include "FileTree.hpp"
#include "Jobs.hpp"
#include "Selection.hpp"

class Faceplates;
class Links;
class Panel;
class QButtonGroup;
class QCheckBox;
class QComboBox;
class QLabel;
class QLineEdit;
class QPlainTextEdit;
class QPushButton;
class QSplitter;
class QStackedWidget;
class QVBoxLayout;

class ConvertPage : public QWidget {
    Q_OBJECT
public:
    explicit ConvertPage(Links* links, QWidget* parent = nullptr);
    ~ConvertPage() override;

    void setSource(const QString& folder);
    void setTarget(const QString& folder);
    void setSourceImage(const QString& image, int side);
    void setTargetImage(const QString& image, int side);
    void settingsChanged() { look(); }         // those shared with `sde`
    void setActive(bool on);                   // whether the page is in front
    void setAskDelete(bool on) { askDelete_ = on; }   // also before a single file
    void setRecent(int keep, bool forget);     // how many places the lists keep
    QStringList recent() const;
    void restore(const QSettings& s);
    void save(QSettings& s) const;

    FileTree* source() const { return source_; }
    FileTree* target() const { return target_; }
    FileTree* active() const;   // the list the file actions work on

    // For the tests: nothing is being looked at, planned or written.
    bool idle() const { return !looking_.busy() && !planning_.busy() && !running_.busy() && !typing_.isActive(); }

    // The other method: the source is the pocket computer's drive X:, as it is, until it is stopped (D29).
    void setDriving(bool on);
    bool driving() const { return driving_; }
    bool serving() const { return stop_ != nullptr; }
    void stopServing();        // it goes on until the open files are written
    QString goText() const;    // what convert() does now

public slots:
    void convert();            // or starts and stops the drive
    void swap();
    void copyCommand();
    void chooseSource();
    void chooseTarget();
    void newImage();
    void info();
    void rename();
    void remove();
    void selectAll();
    void selectNone();
    void showPlan(bool on);

signals:
    void status(const QString& text);
    void canConvert(bool yes);
    void servingChanged(bool on);

protected:
    void resizeEvent(QResizeEvent* e) override;

private:
    // One selected file's outcome, as planned.
    struct Preview {
        QJsonObject request, answer;
        QStringList log;
        QString name;             // in the target, if not the usual one
        bool typed = false;       // by the user, else proposed
        bool refused = false;
    };
    struct Side {
        FileTree* tree = nullptr;
        QPushButton *folder = nullptr, *floppy = nullptr, *browse = nullptr;
        QComboBox* recent = nullptr;
        QLabel* count = nullptr;
        QStringList folders, images;   // recent ones, the last one first
        bool onFloppy = false;         // what was chosen; a target may have to fall back
        int disk = 0;                  // the image's side
        bool host = false;
    };

    Panel* sourcePanel();
    Panel* converterPanel();
    Panel* targetPanel();
    Panel* planPanel();
    Panel* paperPanel();
    QWidget* drivePage();
    QWidget* driveTarget();
    QWidget* location(Side& side, const QString& what);
    void setFolder(Side& side, const QString& folder);
    void setImage(Side& side, const QString& image, int disk);
    void choose(Side& side, const QString& what, bool floppy);
    void chooseEither(Side& side, const QString& what);
    Place wanted(const Side& side) const;
    void showPlace(Side& side);        // after the choice, or what the files allow, has changed
    void showRules();                  // of the target

    void look();       // examines the selected files
    void showChoices();
    void showMachine();
    void showAddresses();
    void plan();       // plans the chosen conversion for each of them
    void showPreview(const QList<Preview>& previews);
    struct Conflict {
        QString why;
        bool exists = false;   // it is only the file there that is in the way
    };
    Conflict conflict(const QJsonArray& writes, const QHash<QString, QString>& claimed, bool full) const;
    void showButton();
    void showCounts();
    bool stopping() const { return stop_ && stop_->cancelled(); }
    QString driveProblem() const;      // why there is nothing to serve
    void showDrive();
    void showPorts();
    void serve();
    void heard(const QJsonObject& event);
    void served(const QJsonObject& answer);
    selection::Choice choice() const;
    std::optional<FileRow> oneFile() const;
    QString nameKey(const QString& input) const;
    void nameEdited(const FileRow& row, const QString& name);
    void renameFile(FileTree* tree, const FileRow& file, const QString& name);
    QString addressError() const;
    QString brief(QString text) const;

    Side from_, to_;
    FileTree* source_ = nullptr;
    FileTree* target_ = nullptr;
    QSplitter* columns_ = nullptr;
    QSplitter* rows_ = nullptr;
    QSplitter* below_ = nullptr;
    Panel *plan_ = nullptr, *paperPanel_ = nullptr;   // the printer only beside the drive's log
    QPlainTextEdit* paper_ = nullptr;
    QCheckBox* host_ = nullptr;
    QLabel *rules_ = nullptr, *warning_ = nullptr;
    QString driveless_;                  // the files' computer, if it has no disk drive

    QLabel *formatFrom_ = nullptr, *formatTo_ = nullptr, *note_ = nullptr;
    QVBoxLayout* cards_ = nullptr;
    QButtonGroup* cardGroup_ = nullptr;
    QLabel *machineState_ = nullptr, *machineWhy_ = nullptr;
    Faceplates* plates_ = nullptr;
    QComboBox* machine_ = nullptr;
    QLineEdit *load_ = nullptr, *run_ = nullptr;
    QLabel* addressNote_ = nullptr;
    QCheckBox* replace_ = nullptr;
    QPushButton* go_ = nullptr;
    QPlainTextEdit* lcd_ = nullptr;
    QLineEdit* command_ = nullptr;
    QPushButton* copy_ = nullptr;

    Links* links_;
    bool driving_ = false;
    bool report_ = false;                // the text is about a drive that is or was served
    QByteArray fileRows_;                // the splitter as the other method has it
    QWidget* fromPlace_ = nullptr;
    QLabel *fromRule_ = nullptr, *fromWarning_ = nullptr;
    QPushButton *swap_ = nullptr, *byFiles_ = nullptr, *byDrive_ = nullptr, *serve_ = nullptr;
    QStackedWidget *converters_ = nullptr, *targets_ = nullptr;
    QLabel *driveState_ = nullptr, *driveNote_ = nullptr, *driveTyped_ = nullptr;
    QComboBox* drivePort_ = nullptr;
    std::shared_ptr<Canceller> stop_;    // of the drive; not the Jobs' own, which would drop its answer

    QList<selection::File> files_;       // the selected files, examined
    selection::Computers computers_;
    selection::Addresses addresses_;
    QList<Preview> previews_;
    QHash<QString, QString> names_;      // typed for the target, by nameKey
    QString conversion_;                 // the user's last choice, kept while it is offered
    QString chosenMachine_;
    QString addressesOf_;                // the file the address fields were filled for
    QString typedLoad_, typedRun_;   // kept while another conversion shows the file's own
    int keep_ = 10;
    bool askDelete_ = false;
    bool settling_ = false;              // the target changes with files already examined for it
    bool ready_ = false;                 // the preview is that of the choices shown

    QTimer typing_;
    Jobs looking_, planning_, running_, serving_;
};
