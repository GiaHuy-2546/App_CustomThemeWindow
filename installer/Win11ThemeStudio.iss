; Inno Setup 6 Installer Script for Win11 Theme Studio (Lively-Wallpaper-style Windows Setup Wizard)
#ifndef MyAppVersion
  #define MyAppVersion "1.7.0"
#endif

[Setup]
AppId={{8D6B4F3A-4C9B-4A6D-9B78-5E22A9E7D411}
AppName=Win11 Theme Studio
AppVersion={#MyAppVersion}
AppVerName=Win11 Theme Studio {#MyAppVersion}
AppPublisher=Win11 Theme Studio
AppPublisherURL=https://github.com/GiaHuy-2546/App_CustomThemeWindow
AppSupportURL=https://github.com/GiaHuy-2546/App_CustomThemeWindow/issues
DefaultDirName={localappdata}\Programs\Win11ThemeStudio
DefaultGroupName=Win11 Theme Studio
AllowNoIcons=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\dist
OutputBaseFilename=Win11ThemeStudio-Setup-v{#MyAppVersion}
SetupIconFile=..\assets\app_icon.ico
UninstallDisplayIcon={app}\Win11ThemeStudio.exe
UninstallDisplayName=Win11 Theme Studio
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a Desktop shortcut (Tao bieu tuong ngoai Desktop)"; GroupDescription: "Additional options:"
Name: "autostart"; Description: "Start lightweight background wallpaper with Windows 11 (Tu dong chay nen cung Windows 11)"; GroupDescription: "Additional options:"

[Files]
Source: "..\target\release\Win11ThemeStudio.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\app_icon.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Win11 Theme Studio"; Filename: "{app}\Win11ThemeStudio.exe"; IconFilename: "{app}\app_icon.ico"
Name: "{group}\Uninstall Win11 Theme Studio"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Win11 Theme Studio"; Filename: "{app}\Win11ThemeStudio.exe"; IconFilename: "{app}\app_icon.ico"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Win11ThemeStudio"; ValueData: """{app}\Win11ThemeStudio.exe"" --daemon"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\Win11ThemeStudio.exe"; Description: "Launch Win11 Theme Studio now (Mo Win11 Theme Studio ngay)"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\Win11ThemeStudio.exe"; Parameters: "--restore-defaults"; Flags: runhidden waituntilterminated; RunOnceId: "RestoreWin11Defaults"

[Code]
procedure StopRunningApp();
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM Win11ThemeStudio.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

function InitializeSetup(): Boolean;
begin
  StopRunningApp();
  Result := True;
end;

function InitializeUninstall(): Boolean;
begin
  Result := True;
end;
