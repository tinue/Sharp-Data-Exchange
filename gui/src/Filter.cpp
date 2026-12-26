#include "Filter.hpp"

#include <QStringList>
#include <algorithm>

// macOS spells an umlaut in two ways.
static QString plain(const QString& s) { return s.normalized(QString::NormalizationForm_C); }

Filter::Filter(const QString& text) {
    for (const QString& part : plain(text).split(',')) {
        QString p = part.trimmed();
        if (p.isEmpty()) continue;
        if (!p.contains('*') && !p.contains('?')) p = '*' + p + '*';
        // As in DOS and in sde: "DWX.*" is also a DWX without an ending.
        const bool ending = p.endsWith(".*");
        if (ending) p.chop(2);
        QString e;
        for (const QChar c : std::as_const(p)) e += c == '*' ? QString(".*") : c == '?' ? QString(".") : QRegularExpression::escape(QString(c));
        if (ending) e += "(\\..*)?";
        patterns_.append(QRegularExpression(QRegularExpression::anchoredPattern(e),
                                            QRegularExpression::CaseInsensitiveOption | QRegularExpression::DotMatchesEverythingOption));
    }
}

bool Filter::matches(const QString& name) const {
    const QString n = plain(name);
    return std::any_of(patterns_.begin(), patterns_.end(), [&](const QRegularExpression& p) { return p.match(n).hasMatch(); });
}
