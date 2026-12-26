// Which files a list shows, as typed: "DWX.*" or "*.BAS, *.BIN" (D41). No widgets.
#pragma once

#include <QList>
#include <QRegularExpression>
#include <QString>

class Filter {
public:
    Filter() = default;
    // Patterns with * and ?, separated by commas; a word without them is looked for anywhere in the
    // name. Upper and lower case are the same.
    explicit Filter(const QString& text);

    bool isEmpty() const { return patterns_.isEmpty(); }   // nothing was asked for: the usual files
    bool matches(const QString& name) const;               // a file name without its folder

private:
    QList<QRegularExpression> patterns_;
};
