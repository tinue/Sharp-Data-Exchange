#pragma once

#include <QMainWindow>

#include "Settings.hpp"

class Links;
class TransferPage;
class QLabel;

class MainWindow : public QMainWindow {
    Q_OBJECT
public:
    MainWindow();
    TransferPage* page() const { return page_; }
    Links* links() const { return links_; }
    void openSettings();
    void restore();   // the window and folders of the last time

protected:
    void closeEvent(QCloseEvent* e) override;

private:
    void buildActions();
    void buildKeyBar();
    void setCommanderKeys(bool on);
    void apply(const OwnSettings& own, bool forgetRecent);
    void showActions();
    void showLinks();

    struct Key {
        QAction* action;
        QList<QKeySequence> platform;
        QKeySequence commander;   // the Norton Commander key
        QString cap, text;        // as the key bar shows them
        const char* colour;
    };
    QList<Key> keys_;
    OwnSettings own_;
    Links* links_;
    TransferPage* page_;
    QList<QAction*> places_;   // choose another folder or image: not while a transfer runs
    QAction *go_ = nullptr, *swap_ = nullptr, *dry_ = nullptr, *command_ = nullptr;
    QLabel* goCap_ = nullptr;
    QLabel *serial_, *emulator_, *interface_, *audio_;
    QWidget* keyBar_;
    QLabel* status_;
    QAction* commander_ = nullptr;
    QAction* settings_ = nullptr;
};
