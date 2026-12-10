; Inno Setup: инсталлятор Theraplan для Windows.
; Сборка: iscc /DAPPVER=<версия> packaging\theraplan.iss
; Установка в пользовательский профиль, без прав администратора.

#ifndef APPVER
  #define APPVER "0"
#endif

[Setup]
AppId={{7A3E1C58-9B4F-4D62-AF31-C65E8B0D4A29}
AppName=Theraplan
AppVersion={#APPVER}
AppPublisher=SergeyTverye
DefaultDirName={localappdata}\Programs\Theraplan
DefaultGroupName=Theraplan
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
OutputDir=Output
OutputBaseFilename=theraplan-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayName=Theraplan
UninstallDisplayIcon={app}\theraplan.exe
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\theraplan.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Theraplan"; Filename: "{app}\theraplan.exe"
Name: "{autodesktop}\Theraplan"; Filename: "{app}\theraplan.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\theraplan.exe"; Description: "{cm:LaunchProgram,Theraplan}"; Flags: nowait postinstall skipifsilent

; При удалении убираем запись автозапуска, которую приложение могло создать в настройках.
; Записи в %LOCALAPPDATA%\theraplan (sessions.json, settings.json) при удалении не трогаем.
[UninstallRun]
Filename: "reg.exe"; Parameters: "delete ""HKCU\Software\Microsoft\Windows\CurrentVersion\Run"" /v Theraplan /f"; Flags: runhidden; RunOnceId: "DelAutostart"
