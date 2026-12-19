#pragma once

#include <QMainWindow>

class ConvertPage;
class QHBoxLayout;
class QLabel;

class MainWindow : public QMainWindow {
    Q_OBJECT
public:
    MainWindow();
    ConvertPage* convertPage() const { return convert_; }
    void restore();   // the window and folders of the last time

protected:
    void closeEvent(QCloseEvent* e) override;

private:
    void buildActions();
    void buildKeyBar();
    void setCommanderKeys(bool on);

    struct Key {
        QAction* action;
        QList<QKeySequence> platform;
        QKeySequence commander;   // the Norton Commander key
        QString cap, text;        // as the key bar shows them
        const char* colour;
    };
    QList<Key> keys_;
    ConvertPage* convert_;
    QWidget* keyBar_;
    QLabel* status_;
    QAction* commander_ = nullptr;
    QAction* plan_ = nullptr;
};
