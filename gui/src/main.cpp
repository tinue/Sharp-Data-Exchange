#include <QApplication>

#include "MainWindow.hpp"
#include "Theme.hpp"

int main(int argc, char** argv) {
    QApplication app(argc, argv);
    QApplication::setOrganizationName("Erzberger");
    QApplication::setOrganizationDomain("erzberger.ch");
    QApplication::setApplicationName("Sharp-Data-Exchange");
    QApplication::setApplicationVersion(SDE_VERSION);
    theme::apply(app);
    MainWindow w;
    w.restore();
    w.show();
    return QApplication::exec();
}
