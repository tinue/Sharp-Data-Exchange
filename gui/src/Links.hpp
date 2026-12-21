// What is connected right now: asked again every few seconds while the application is in front.
#pragma once

#include <QJsonObject>
#include <QTimer>

#include "Jobs.hpp"

class Links : public QObject {
    Q_OBJECT
public:
    explicit Links(QObject* parent = nullptr);
    const QJsonObject& now() const { return now_; }   // the answer of library::links; empty at first
    QJsonObject computer(const QString& key) const;
    static QString nameOf(const QString& link);   // for the user: "Serial cable"
    void refresh();
    void pause(bool on);   // during a transfer

signals:
    void changed();

private:
    QJsonObject now_;
    QTimer timer_;
    Jobs asking_;
};
