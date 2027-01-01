; SPDX-License-Identifier: Apache-2.0
; The Windows installer of an app, for the current user and without administrator
; rights. windows.ps1 gives it what app.json says, Root, the repository of the app,
; and Folder, that of the app in it, whose own setup.iss has its files and what it opens.

[Setup]
AppId={#Id}
; The name that Windows shows. The app calls itself Name.
AppName={#FullName}
UninstallDisplayName={#FullName}
AppVersion={#Version}
AppPublisher=Synergy Inc.
AppPublisherURL={#Site}
VersionInfoVersion={#Version}.0
DefaultDirName={localappdata}\Programs\{#FullName}
DisableProgramGroupPage=yes
OutputDir={#Output}
OutputBaseFilename={#Installer}
UninstallDisplayIcon={app}\{#App}.exe
SetupIconFile={#Folder}\icon\{#Name}.ico
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes
; PrepareToInstall asks the app to save and close, or stops. This ends only
; another program that holds the files.
CloseApplications=force
RestartApplications=no
#ifdef Signed
SignTool=Artifact
SignedUninstaller=yes
#endif

[Files]
Source: "{#Input}\{#App}.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Input}\Third-Party Notices.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\LICENSE"; DestDir: "{app}"; DestName: "Licence.txt"; Flags: ignoreversion
Source: "{#Root}\NOTICE"; DestDir: "{app}"; DestName: "Notice.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#FullName}"; Filename: "{app}\{#App}.exe"

#include Folder + "\setup.iss"

[Registry]
Root: HKCU; Subkey: "Software\{#Id}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\{#Id}\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#FullName}"
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "{#FullName}"; ValueData: "Software\{#Id}\Capabilities"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\{#App}.exe"; Description: "Open {#Name}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#App}.exe"; Flags: nowait skipifnotsilent; Check: RelaunchAfterUpdate

[UninstallDelete]
; Downloaded updates. Settings and unsaved drafts stay.
Type: filesandordirs; Name: "{localappdata}\{#Name}\updates"
Type: dirifempty; Name: "{localappdata}\{#Name}"

[Code]
const
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{#Id}_is1';

var
  ClosingPage: TOutputMarqueeProgressWizardPage;

function RelaunchAfterUpdate(): Boolean;
begin
  Result := ExpandConstant('{param:RELAUNCH|0}') = '1';
end;

function InitializeSetup(): Boolean;
var
  Installed: String;
  InstalledVersion, NextVersion: Int64;
begin
  Result := not (RegQueryStringValue(HKCU, UninstallKey, 'DisplayVersion', Installed)
    and StrToVersion(Installed + '.0', InstalledVersion)
    and StrToVersion('{#Version}.0', NextVersion)
    and (ComparePackedVersion(NextVersion, InstalledVersion) < 0));
  if not Result then
    SuppressibleMsgBox('A newer version of {#Name} is already installed.', mbError, MB_OK, IDOK);
end;

{ The app asks about unsaved work as it does whenever it quits. }
procedure AskAppToClose();
var
  ExitCode: Integer;
begin
  Exec(ExpandConstant('{app}\{#App}.exe'), '--close', '', SW_SHOW, ewWaitUntilTerminated, ExitCode);
end;

{ Whether the app closes within this many seconds. }
function AppCloses(Seconds: Integer): Boolean;
var
  Tenths: Integer;
begin
  Tenths := Seconds * 10;
  while CheckForMutexes('{#Name}') and (Tenths > 0) do
  begin
    { Animate also keeps this window responding. }
    if not IsUninstaller() then
      ClosingPage.Animate;
    Sleep(100);
    Tenths := Tenths - 1;
  end;
  Result := not CheckForMutexes('{#Name}');
end;

function InitializeUninstall(): Boolean;
begin
  if CheckForMutexes('{#Name}') then
    AskAppToClose();
  Result := AppCloses(60);
  if not Result then
    SuppressibleMsgBox('Close {#Name} before uninstalling it.', mbError, MB_OK, IDOK);
end;

procedure InitializeWizard();
begin
  ClosingPage := CreateOutputMarqueeProgressPage('Updating {#Name}', 'Waiting for {#Name} to close.');
end;

{ An update starts as the app quits, and gives it time to finish. When a person
  starts the installer, the app is still open and is asked to close. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if not CheckForMutexes('{#Name}') then
    Exit;
  ClosingPage.Show;
  try
    if not WizardSilent() then
      AskAppToClose();
    if not AppCloses(120) then
      Result := 'Close {#Name}, then try again. Nothing has been changed.';
  finally
    ClosingPage.Hide;
  end;
end;
