// One side of the Transfer screen (D35): where the files come from, or where they go. A place is a
// folder, one side of a floppy image, a pocket computer or the emulator. It shows what it is told;
// what is possible is decided by the library.
#pragma once

#include <QJsonObject>
#include <QStringList>
#include <QTimer>

#include "Place.hpp"
#include "Widgets.hpp"

class FileTree;
class QCheckBox;
class QLineEdit;
class QStackedWidget;
class QVBoxLayout;

enum class Where { Folder, Floppy, Pocket, Emulator };
QString keyOf(Where w);   // as the library names it
inline bool isDevice(Where w) { return w == Where::Pocket || w == Where::Emulator; }

class PlacePanel : public Panel {
    Q_OBJECT
public:
    enum Side { From, To };
    explicit PlacePanel(Side side, QWidget* parent = nullptr);

    Where where() const { return where_; }
    // `reasons`: for each place null, or the library's message why it doesn't go with the other side.
    void show(Where w, const QJsonObject& reasons);
    void setBusy(bool busy);   // nothing can be changed; the steps stay readable

    // ── Folder and floppy image
    FileTree* tree() const { return tree_; }
    void setFolder(const QString& folder);
    void setImage(const QString& image, int disk);
    QString folder() const { return folders_.value(0); }
    Place place(Where w) const;                  // as it would be with this kind of place
    bool hasImage() const { return !images_.isEmpty(); }
    bool chooseFolder();
    bool chooseImage();                          // false: nothing was chosen
    void chooseEither(bool images);
    void setHost(bool on, bool can, const QString& why);   // the checkbox, or drive rules for a served folder
    bool hostWanted() const { return host_; }
    void setLimits(int levels, int most);        // as FileTree
    void setServed(bool on);                     // the pocket computer sees only names in 8.3
    void setNote(const QString& text);           // beside "Files"
    void setFoot(const QString& text, bool alarm);
    // The name of a file that arrives.
    QString fileName() const;
    void setNaming(bool on);
    void exchange(PlacePanel* other);            // the folders and images of the two

    // ── Pocket computer and emulator
    // Its drive whose files are shown in place of the steps, and what is on it; empty: none.
    void setPocket(const QString& drive, const QJsonObject& listing);
    bool listed() const { return !isDevice(where_) || !pocket_.isEmpty(); }   // there is a list of files
    struct Drive {
        QString key;     // "S2:"
        bool can = false;
        QString tip;
    };
    using Step = StepList::Step;
    struct Device {
        QString key, name;                              // the faceplate
        QList<std::pair<QString, QString>> choice;      // key and name of those it could be
        QString chip, state, why, title;
        QList<Step> steps;
        QList<Drive> drives;     // none on most computers: then there is no row for them
        QString drive;           // the one chosen; empty: none, or its memory
        bool managed = false;    // the drives can be chosen, not the memory
    };
    void showDevice(const Device& d);

    // ── What is kept for the next time
    QStringList recent() const { return folders_ + images_; }
    void setRecent(int keep, bool forget);
    void restore(class QSettings& s, const QString& key);
    void save(QSettings& s, const QString& key) const;

signals:
    void picked(Where w);
    void placed();                               // another folder, image, side or rules
    void machinePicked(const QString& key);
    void nameTyped();
    void drivePicked(const QString& key);
    void readAgain();

protected:
    void resizeEvent(QResizeEvent* e) override;
    bool eventFilter(QObject* o, QEvent* e) override;

private:
    QWidget* files();
    QWidget* device();
    void showPlace(bool again = false);          // again: read it even if it is the one shown
    void showFilter();
    void setFilter(const QString& text, bool done);
    void chooseFilter();
    void showDrives();
    void enableDrives();
    void sizePlate();

    Side side_;
    Where where_ = Where::Folder;
    bool busy_ = false, naming_ = false, served_ = false, hostCan_ = true;
    QJsonObject reasons_;
    QList<QPushButton*> places_;
    QStackedWidget* pages_ = nullptr;
    QVBoxLayout *filesPage_ = nullptr, *devicePage_ = nullptr;
    QWidget* list_ = nullptr;                    // the files, on the one page or the other
    QWidget* named_ = nullptr;
    QPushButton* again_ = nullptr;
    QString pocket_;
    QWidget* drives_ = nullptr;
    QList<QPushButton*> driveButtons_;           // the memory first
    Device device_;
    QWidget* area_ = nullptr;

    QWidget* location_ = nullptr;
    PlaceBox* box_ = nullptr;
    QPushButton* browse_ = nullptr;
    FileTree* tree_ = nullptr;
    QCheckBox *hostBox_ = nullptr;
    QWidget* filterRow_ = nullptr;               // From: which files are listed (D41)
    QLineEdit *filter_ = nullptr, *name_ = nullptr;
    QPushButton* filters_ = nullptr;
    QTimer typing_;
    QLabel *note_ = nullptr, *foot_ = nullptr;
    QStringList folders_, images_;               // recent ones, the last one first
    int disk_ = 0;                               // the image's side
    bool host_ = false;
    QString shown_;                              // the filter; the field is empty where it doesn't count
    QStringList recentFilters_;
    int keep_ = 10;

    Faceplate* plate_ = nullptr;
    QComboBox* machine_ = nullptr;
    QLabel *what_ = nullptr, *chip_ = nullptr, *state_ = nullptr, *why_ = nullptr, *title_ = nullptr;
    StepList* steps_ = nullptr;
};
