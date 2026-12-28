; Optional Inno Setup 6 Script for packaging Win11 Theme Studio into a standalone Setup.exe
[Setup]
AppId={{8D6B4F3A-4C9B-4A6D-9B78-5E22A9E7D411}
AppName=Win11 Theme Studio
AppVersion=1.0.0
AppPublisher=Win11 Theme Studio
DefaultDirName={localappdata}\Programs\Win11ThemeStudio
DefaultGroupName=Win11 Theme Studio
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=Win11ThemeStudio-Setup-1.0.0
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Tao bieu tuong tren man hinh Desktop"; GroupDescription: "Tuy chon bo sung:"
Name: "autostart"; Description: "Tu dong khoi chay cung Windows 11"; GroupDescription: "Tuy chon bo sung:"

[Files]
Source: "..\target\release\win11-theme-studio.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Win11 Theme Studio"; Filename: "{app}\win11-theme-studio.exe"
Name: "{autodesktop}\Win11 Theme Studio"; Filename: "{app}\win11-theme-studio.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Win11ThemeStudio"; ValueData: """{app}\win11-theme-studio.exe"" --daemon"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\win11-theme-studio.exe"; Description: "Khoi chay Win11 Theme Studio ngay"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\win11-theme-studio.exe"; Parameters: "--restore-defaults"; Flags: runhidden
