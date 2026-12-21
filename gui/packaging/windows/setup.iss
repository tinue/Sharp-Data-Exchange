; The Windows setup of the GUI, for Inno Setup. It packages what
;   cmake --install build/gui --prefix build/gui/install
; lays out (the program, sharpdx.dll, Qt's DLLs, the licences) and writes the setup into build\gui:
;   ISCC.exe /DAPP_ARCH=<x64|arm64> /DAPP_VERSION=<version> gui\packaging\windows\setup.iss
; Not signed.

#ifndef APP_ARCH
  #define APP_ARCH "x64"
#endif
#ifndef APP_VERSION
  #error APP_VERSION is missing
#endif
#define AppName "Sharp-Data-Exchange"
#define Build "..\..\..\build\gui"

[Setup]
; Never to change: an update finds the installed version by it.
AppId=ch.erzberger.sharp-data-exchange
AppName={#AppName}
AppVersion={#APP_VERSION}
AppPublisher=Martin Erzberger
AppPublisherURL=https://github.com/tinue/Sharp-Data-Exchange
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
UninstallDisplayIcon={app}\{#AppName}.exe
LicenseFile=..\..\..\LICENSE
SetupIconFile=sharp-data-exchange.ico
#if APP_ARCH == "arm64"
  OutputBaseFilename={#AppName}-windows-arm64
  ArchitecturesInstallIn64BitMode=arm64
  ArchitecturesAllowed=arm64
#else
  OutputBaseFilename={#AppName}-windows-x86_64
  ArchitecturesInstallIn64BitMode=x64compatible
  ArchitecturesAllowed=x64compatible
#endif
OutputDir={#Build}
Compression=lzma2
SolidCompression=yes

[Files]
Source: "{#Build}\install\{#AppName}\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop icon"; GroupDescription: "Additional icons:"; Flags: unchecked

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppName}.exe"
Name: "{group}\Uninstall {#AppName}"; Filename: "{uninstallexe}"
; {commondesktop}: the setup runs elevated, and {userdesktop} would be the administrator's.
Name: "{commondesktop}\{#AppName}"; Filename: "{app}\{#AppName}.exe"; Tasks: desktopicon

; windeployqt --compiler-runtime brings the installer of Microsoft's C++ runtime, without which the application does
; not start on a fresh Windows. Where the same or a newer one is installed it ends with an error code, which Setup
; ignores.
[Run]
Filename: "{app}\vc_redist.x64.exe"; Parameters: "/install /quiet /norestart"; StatusMsg: "Installing the Visual C++ runtime..."; Check: FileExists(ExpandConstant('{app}\vc_redist.x64.exe')); Flags: waituntilterminated
Filename: "{app}\vc_redist.arm64.exe"; Parameters: "/install /quiet /norestart"; StatusMsg: "Installing the Visual C++ runtime..."; Check: FileExists(ExpandConstant('{app}\vc_redist.arm64.exe')); Flags: waituntilterminated
Filename: "{app}\{#AppName}.exe"; Description: "Start {#AppName}"; Flags: nowait postinstall skipifsilent
