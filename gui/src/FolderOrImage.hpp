// The Mac's dialog for a folder or a floppy image, whichever is chosen. Qt's file dialog offers
// one or the other.
#pragma once

#include <QString>

// Starts in `folder`. Empty: cancelled.
QString chooseFolderOrImage(const QString& message, const QString& folder);
