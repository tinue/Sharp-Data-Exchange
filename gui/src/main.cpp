#include <QApplication>
#include <QIcon>

#include "MainWindow.hpp"
#include "Theme.hpp"

int main(int argc, char** argv) {
    QApplication app(argc, argv);
    QApplication::setOrganizationName("Erzberger");
    QApplication::setOrganizationDomain("erzberger.ch");
    QApplication::setApplicationName("Sharp-Data-Exchange");
    QApplication::setApplicationVersion(SDE_VERSION);
#ifndef Q_OS_MACOS
    QGuiApplication::setDesktopFileName("sharp-data-exchange");
    QApplication::setWindowIcon(QIcon(":/sharp-data-exchange.png"));
#endif
    theme::apply(app);
    MainWindow w;
    w.restore();
    w.show();
    return QApplication::exec();
}
