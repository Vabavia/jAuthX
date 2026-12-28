#define AppName "JAuth"
#define AppVersion "1.0.1"

[Setup]
AppId={{A8616A32-1BBF-495B-A7F8-B13679C9818F}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=JAuth
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=dist
OutputBaseFilename=JAuth-Setup-1.0.1
SetupIconFile=JAuth\logo\logo.ico
UninstallDisplayIcon={app}\JAuth.exe
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Files]
Source: "dist-native\*"; DestDir: "{app}"; Excludes: "*.md"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "docs\java-notices.md"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "jars\ZXing-LICENSE.txt"; DestDir: "{app}\jars"; Flags: ignoreversion
Source: "JAuth\fonts\Digital-7.txt"; DestDir: "{app}\JAuth\fonts"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\JAuth"; Filename: "{app}\JAuth.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\JAuth"; Filename: "{app}\JAuth.exe"; WorkingDir: "{app}"

[Run]
Filename: "{app}\JAuth.exe"; Description: "Запустить JAuth"; Flags: nowait postinstall skipifsilent
