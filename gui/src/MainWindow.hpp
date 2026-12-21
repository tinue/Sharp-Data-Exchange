#pragma once

#include <QMainWindow>

#include "Settings.hpp"

class ConvertPage;
class Links;
class TransferPage;
class QStackedWidget;
class QHBoxLayout;
class QLabel;

class MainWindow : public QMainWindow {
    Q_OBJECT
public:
    MainWindow();
    enum Mode { Convert, Put, Get };
    ConvertPage* convertPage() const { return convert_; }
    TransferPage* putPage() const { return put_; }
    TransferPage* getPage() const { return get_; }
    Links* links() const { return links_; }
    void setMode(Mode mode);
    void openSettings();
    void restore();   // the window and folders of the last time

protected:
    void closeEvent(QCloseEvent* e) override;

private:
    void buildActions();
    void buildKeyBar();
    void setCommanderKeys(bool on);
    void apply(const OwnSettings& own, bool forgetRecent);
    void showActions();   // those of the mode, and whether a transfer runs
    void showLinks();
    bool busy() const;   // a transfer runs, or the drive is served
    TransferPage* transfer() const;   // the page in front, unless it is Convert

    struct Key {
        QAction* action;
        QList<QKeySequence> platform;
        QKeySequence commander;   // the Norton Commander key
        QString cap, text;        // as the key bar shows them
        const char* colour;
    };
    QList<Key> keys_;
    OwnSettings own_;
    Mode mode_ = Convert;
    Links* links_;
    QStackedWidget* pages_;
    ConvertPage* convert_;
    TransferPage *put_, *get_;
    QList<QAction*> modes_, convertOnly_;
    QAction *open_ = nullptr, *go_ = nullptr, *swap_ = nullptr, *target_ = nullptr;
    QString said_[3];
    bool canConvert_ = false;
    QLabel* goCap_ = nullptr;
    QLabel *serial_, *emulator_, *audio_;
    QWidget* keyBar_;
    QLabel* status_;
    QAction* commander_ = nullptr;
    QAction* settings_ = nullptr;
    QAction* plan_ = nullptr;
};
