#include "Place.hpp"

#include <QFileInfo>

Place Place::on(const QString& image, int side) { return {QFileInfo(image).absolutePath(), image, side, false}; }

QString Place::address() const {
    if (!pocket.isEmpty()) return pocket;
    if (floppy()) return QString("%1:%2:").arg(image).arg(side);
    return host ? "host:" + folder + ':' : QString();
}

QString Place::path(const QString& name) const { return floppy() || !pocket.isEmpty() ? address() + name : QDir(folder).filePath(name); }

QString Place::shown() const {
    if (!pocket.isEmpty()) return pocket;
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

QString withoutPlace(QString text, const Place& at, QChar separator) {
    const auto native = [&](QString path) { return path.replace('/', separator); };
    if (at.floppy()) text.remove(at.address()).remove(native(at.address()));
    if (at.folder.size() > 1)
        for (const QString& folder : {at.folder, native(at.folder)}) text.remove(folder + '/').remove(folder + separator);
    return text;
}

void remember(QStringList& recent, const QString& path, int keep) {
    recent.removeAll(path);
    recent.prepend(path);
    while (recent.size() > keep) recent.removeLast();
}
