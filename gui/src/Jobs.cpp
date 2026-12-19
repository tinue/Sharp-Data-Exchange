#include "Jobs.hpp"

#include <sharpdx.h>

Canceller::Canceller() : c_(sde_io_canceller_new()) {}
Canceller::~Canceller() { sde_io_canceller_free(c_); }

void Canceller::cancel() {
    stopped_ = true;
    sde_io_cancel(c_);
}

Jobs::Jobs(QObject* parent) : QObject(parent) { pool_.setMaxThreadCount(1); }

Jobs::~Jobs() {
    cancel();
    pool_.waitForDone();
}

void Jobs::cancel() {
    if (current_) current_->cancel();
    current_.reset();
    busy_ = false;
}

void Jobs::Task::post(std::function<void()> f) const {
    QMetaObject::invokeMethod(
        jobs_, [f = std::move(f), c = cancel_] { if (!c->cancelled()) f(); }, Qt::QueuedConnection);
}

void Jobs::start(std::function<void(const Task&)> work) {
    cancel();
    current_ = std::make_shared<Canceller>();
    busy_ = true;
    Task task;
    task.jobs_ = this;
    task.cancel_ = current_;
    pool_.start([this, task, work = std::move(work)] {
        if (!task.cancelled()) work(task);
        task.post([this] {
            busy_ = false;
            emit finished();
        });
    });
}
