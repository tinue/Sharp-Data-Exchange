#include "FolderOrImage.hpp"

#import <AppKit/AppKit.h>

// Of the files, only floppy images can be chosen.
@interface FolderOrImageFilter : NSObject <NSOpenSavePanelDelegate>
@end

@implementation FolderOrImageFilter
- (BOOL)panel:(id)sender shouldEnableURL:(NSURL*)url {
    (void)sender;
    NSNumber* folder = nil;
    [url getResourceValue:&folder forKey:NSURLIsDirectoryKey error:nil];
    return folder.boolValue || [url.lastPathComponent.lowercaseString hasSuffix:@".floppy.yaml"];
}
@end

QString chooseFolderOrImage(const QString& message, const QString& folder) {
    @autoreleasepool {
        NSOpenPanel* panel = [NSOpenPanel openPanel];
        FolderOrImageFilter* filter = [FolderOrImageFilter new];   // the panel doesn't keep it
        panel.delegate = filter;
        panel.canChooseDirectories = YES;
        panel.canChooseFiles = YES;
        panel.canCreateDirectories = YES;
        panel.message = message.toNSString();
        panel.directoryURL = [NSURL fileURLWithPath:folder.toNSString() isDirectory:YES];
        const bool chosen = [panel runModal] == NSModalResponseOK;
        panel.delegate = nil;
        return chosen ? QString::fromNSString(panel.URL.path) : QString();
    }
}
