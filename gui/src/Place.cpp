#include "Place.hpp"

#include <QDir>
#include <QFileInfo>

Place Place::on(const QString& image, int side) { return {QFileInfo(image).absolutePath(), image, side, false}; }

QString Place::address() const {
    if (floppy()) return QString("%1:%2:").arg(image).arg(side);
    return host ? "host:" + folder + ':' : QString();
}

QString Place::path(const QString& name) const { return floppy() ? address() + name : QDir(folder).filePath(name); }

QString Place::shown() const {
    if (!floppy()) return shownPath(folder);
    QString n = QFileInfo(image).fileName();
    n.remove(kImageSuffix, Qt::CaseInsensitive);
    return QString("%1, side %2").arg(n).arg(side);
}

QString shownPath(const QString& path) {
    const QString home = QDir::homePath();
    if (path == home) return "~";
    return path.startsWith(home + '/') ? "~" + path.mid(home.size()) : QDir::toNativeSeparators(path);
}

void remember(QStringList& recent, const QString& path, int keep) {
    recent.removeAll(path);
    recent.prepend(path);
    while (recent.size() > keep) recent.removeLast();
}
