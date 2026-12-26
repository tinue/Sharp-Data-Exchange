// The bottom of the Transfer screen, always the same: at the left what will happen or has happened,
// line by line, and the command of sde that does the same; at the right how far it is, how it
// ended and the main button.
#pragma once

#include "Widgets.hpp"

class QLineEdit;
class QListWidget;
class QPlainTextEdit;
class QStackedWidget;

class BottomPanel : public Panel {
    Q_OBJECT
public:
    explicit BottomPanel(QWidget* parent = nullptr);

    void setLines(const QStringList& lines);
    void add(const QString& line);
    QStringList lines() const;
    // Without a command, why there is none.
    void showCommand(const QString& command, const QString& whyNot);
    QString command() const { return shown_; }

    void showPaper(bool on);   // what the pocket computer prints while its drive is served
    void print(const QString& line);

    void showProgress(const QString& what, const QString& count, int permille, Meter::Look look = Meter::Busy);
    void showOutcome(const QString& text, bool alarm = false);
    QString outcome() const;
    // A tape as it arrives: the phases, each with what is known of it, and the input level.
    struct Tape {
        QString header, data;
        bool found = false;
        std::optional<double> level;
    };
    void showTape(const Tape& t);

    void showButtons(bool on);   // off where nothing is sent from here: drive X:
    void showGo(const QString& text, bool can, const QString& tip);
    void showDry(bool can, const QString& tip);
    QList<QWidget*> tabs() const;   // the main button first

signals:
    void go();
    void dryRun();
    void copy();

private:
    QListWidget* lcd_;
    QPlainTextEdit* paper_;
    QWidget* paperBox_;
    QLineEdit* command_;
    QString shown_;
    QPushButton *copy_, *go_, *dry_;
    QWidget* buttons_;
    QLabel *what_, *count_, *outcome_, *phases_[3], *levelText_;
    Meter *bar_, *level_;
    QStackedWidget* end_;
};
