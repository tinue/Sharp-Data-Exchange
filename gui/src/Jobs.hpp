// Work on a thread of its own, for one purpose at a time: starting the next piece stops the
// one before and drops what it still reports.
#pragma once

#include <QObject>
#include <QThreadPool>
#include <functional>
#include <memory>

struct sde_io_canceller;

class Canceller {
public:
    Canceller();
    ~Canceller();
    Canceller(const Canceller&) = delete;
    Canceller& operator=(const Canceller&) = delete;
    void cancel();
    bool cancelled() const { return stopped_; }
    const sde_io_canceller* get() const { return c_; }

private:
    sde_io_canceller* c_;
    std::atomic<bool> stopped_{false};
};

class Jobs : public QObject {
    Q_OBJECT
public:
    // What the work gets, on its thread.
    class Task {
    public:
        bool cancelled() const { return cancel_->cancelled(); }
        const sde_io_canceller* canceller() const { return cancel_->get(); }
        // Runs `f` on the GUI's thread, unless the work has been stopped by then.
        void post(std::function<void()> f) const;

    private:
        friend class Jobs;
        Jobs* jobs_ = nullptr;
        std::shared_ptr<Canceller> cancel_;
    };

    explicit Jobs(QObject* parent = nullptr);
    ~Jobs() override;   // stops the work and waits for it

    void start(std::function<void(const Task&)> work);
    void cancel();
    bool busy() const { return busy_; }

signals:
    void finished();   // the last piece of work started is done

private:
    QThreadPool pool_;
    std::shared_ptr<Canceller> current_;
    bool busy_ = false;
};
