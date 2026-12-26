// The middle of the Transfer screen: what goes where, what carries it, its settings, the form and
// the addresses. It shows what it is told and says what was clicked. Within one pair of places
// nothing moves: what doesn't apply is off, with the reason.
#pragma once

#include "Widgets.hpp"

class QButtonGroup;
class QCheckBox;
class QLineEdit;
class QScrollArea;
class QVBoxLayout;

class ChannelPanel : public Panel {
    Q_OBJECT
public:
    explicit ChannelPanel(QWidget* parent = nullptr);

    // What the pair of places has: the rest isn't there.
    struct Parts {
        QString setting = "Port";   // the row under the carriers; empty: none
        bool addresses = true;
        bool replace = false;
        QString forms = "Send as";
        bool files = true;          // the form, the addresses and replacing
        int room = 2;               // cards
        int cardLines = 2;          // of text in each
    };
    void setParts(const Parts& p);

    void showWay(const QString& from, const QString& to);

    struct Carrier {
        QString key, title, state, detail;   // `detail` in the tooltip
        bool there = true, usual = false, on = false;
        QString refused;
    };
    // Each is one line: a dot, the tag and the state.
    void showCarriers(const QList<Carrier>& carriers);
    void showSetting(const QString& name, const QList<std::pair<QString, QString>>& entries, const QString& now, bool can, const QString& tip);
    void showFlow(bool shown, bool on, bool can, const QString& tip);
    // A channel that is switched on and off (D40), the SDE Manager or drive X:. What to do before, the
    // button, and what came of it. Without a button it isn't there.
    struct Connect {
        QString button;
        bool can = false;
        bool ends = false;   // it is on, or being switched on: the button isn't the orange one
        QString other;   // a second button; empty: none
        QString intro;   // above the steps
        QString note;    // under the button
        bool alarm = false;
        QList<StepList::Step> steps;
    };
    void showConnect(const Connect& c);
    // Drive X: with one file, or the whole folder.
    void showDrive(bool shown, bool whole, bool can, const QString& tip, const QString& oneTip);

    struct Form {
        QString key, title, hint, about;
        bool on = false;
        QString refused;
        bool operator==(const Form&) const = default;
    };
    void showForms(const QList<Form>& forms, const QString& instead);

    struct Field {
        QString text, placeholder, tip;
        bool can = false;
    };
    void showAddresses(const Field& load, const Field& run, const QString& note, bool alarm);
    void offerRun(const QString& address);   // D37; empty: no offer
    void showMade(const QString& text);      // what changed by itself
    void setBusy(bool busy);
    void setSwap(bool can, const QString& tip);

    bool replacing() const;
    QString made() const;

signals:
    void swapped();
    void carrierPicked(const QString& key);
    void settingPicked(const QString& data);
    void flowPicked(bool on);
    void connectClicked();
    void otherClicked();
    void wholePicked(bool on);
    void formPicked(const QString& key);
    void addressTyped(const QString& load, const QString& run);
    void runMoved();
    void replacePicked();

protected:
    void resizeEvent(QResizeEvent* e) override;

private:
    QScrollArea* area_;
    QWidget* content_;
    QPushButton* swap_;
    QLabel *from_, *to_, *made_;
    QWidget* carrierArea_;
    QVBoxLayout* carriers_;
    QButtonGroup* carrierGroup_;
    QStringList carrierKeys_;
    QWidget* settingRow_;
    QLabel* settingName_;
    QComboBox* setting_;
    QCheckBox* flow_;
    QWidget* connectArea_;
    QPushButton *connect_, *other_;
    QLabel *connectNote_, *stepsTitle_, *intro_;
    StepList* steps_;
    QString seen_;               // the note that has been scrolled to
    QWidget* driveRow_;
    QPushButton *one_, *whole_;
    QLabel *formsTitle_, *instead_;
    int cardLines_ = 2;
    QWidget* formArea_;
    QVBoxLayout* forms_;
    QButtonGroup* formGroup_;
    QList<Form> shown_;
    QWidget* addressArea_;
    QLineEdit *load_, *run_;
    QLabel* addressNote_;
    QPushButton* moveRun_;
    QCheckBox* replace_;
};
