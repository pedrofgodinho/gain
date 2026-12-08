; Inno Setup script for GainMixer (`gain.exe`)
; Build locally with:
;   $env:GAIN_ICO_OUT="$PWD\target\gain.ico"; cargo build --release -p gain-ui
;   iscc /DMyAppVersion=1.1.0 installer\gain.iss

#ifndef MyAppVersion
  #define MyAppVersion "1.1.0"
#endif

#ifndef MyAppIco
  #define MyAppIco "..\target\gain.ico"
#endif

#define MyAppName "GainMixer"
#define MyAppExeName "gain.exe"
#define MyAppURL "https://github.com/pedrofgodinho/gain"

[Setup]
AppId={{8C9E5A14-4F2B-4D7E-A18F-7B3C9E2D4A61}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher=Pedro Godinho
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}/issues
AppUpdatesURL={#MyAppURL}/releases
DefaultDirName={localappdata}\Programs\gain
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\target\installer
OutputBaseFilename=GainMixer-Setup-{#MyAppVersion}
SetupIconFile={#MyAppIco}
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "autostart"; Description: "Start {#MyAppName} automatically when Windows starts"; GroupDescription: "Startup:"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#MyAppName}"; ValueData: """{app}\{#MyAppExeName}"" --tray"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[Code]
const
  EVENT_MODIFY_STATE = $0002;

function OpenEvent(dwDesiredAccess: DWORD; bInheritHandle: BOOL; lpName: string): THandle;
  external 'OpenEventW@kernel32.dll stdcall';
function SetEvent(hEvent: THandle): BOOL;
  external 'SetEvent@kernel32.dll stdcall';
function CloseHandle(hObject: THandle): BOOL;
  external 'CloseHandle@kernel32.dll stdcall';

procedure CloseRunningGainMixer();
var
  QuitEvent: THandle;
  I: Integer;
  ResultCode: Integer;
begin
  { First try graceful shutdown via Local\GainMixer_Quit (flushes config and removes tray icon). }
  QuitEvent := OpenEvent(EVENT_MODIFY_STATE, False, 'Local\GainMixer_Quit');
  if QuitEvent <> 0 then
  begin
    SetEvent(QuitEvent);
    CloseHandle(QuitEvent);

    for I := 1 to 30 do
    begin
      if not CheckForMutexes('Local\GainMixer_SingleInstance') then
        break;
      Sleep(50);
    end;
  end;

  { Fallback for older GainMixer versions (e.g. v1.0.0 / v1.1.0) without the quit event,
    or if the process is still releasing its handle. }
  if CheckForMutexes('Local\GainMixer_SingleInstance') or (QuitEvent = 0) then
  begin
    Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM {#MyAppExeName}', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    Sleep(300);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  CloseRunningGainMixer();
  Result := '';
end;

function InitializeUninstall(): Boolean;
begin
  CloseRunningGainMixer();
  Result := True;
end;
