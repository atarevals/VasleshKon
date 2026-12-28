; Setup.exe. Built by installers.ps1.
; It only places the program. The service, hosts entries and DNS rule come from the app's own Install button.
#define Name "VasleshKon"

[Setup]
AppId={{6B0E6C0B-6A0B-4B0C-9C55-7F6C2B0E3A51}
AppName={#Name}
AppVersion={#Version}
AppVerName={#Name} {#Version}
AppPublisher=Ata Revals
AppPublisherURL=https://github.com/atarevals/VasleshKon
AppSupportURL=https://github.com/atarevals/VasleshKon/issues/new/choose
VersionInfoVersion={#Numbers}
; The folder the app's own setup uses, so there is one copy.
DefaultDirName={commonpf64}\VasleshKon\App
DisableDirPage=yes
DisableProgramGroupPage=yes
UninstallFilesDir={commonpf64}\VasleshKon\Setup files
UninstallDisplayIcon={app}\vasleshkon.exe
PrivilegesRequired=admin
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0.17763
LicenseFile={#Root}\LICENSE
SetupIconFile={#Root}\app\windows\runner\resources\app_icon.ico
OutputBaseFilename=VasleshKon-Windows-Setup-x64
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
#ifdef Signed
SignTool=vk
SignedUninstaller=yes
#endif

[Tasks]
Name: desktopicon; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#App}\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion; Check: not IsActive
; A running installation is updated by the app's own setup, which stops the service and can roll back.
Source: "{#App}\*"; DestDir: "{tmp}\package"; Flags: recursesubdirs ignoreversion; Check: IsActive

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\vasleshkon.exe"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\vasleshkon.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\vasleshkon.exe"; Description: "{cm:LaunchProgram,{#Name}}"; Flags: nowait postinstall skipifsilent runasoriginaluser

[UninstallDelete]
Type: filesandordirs; Name: "{app}"

[Code]
var
  Active, Checked: Boolean;

function IsActive: Boolean;
begin
  if not Checked then
  begin
    Active := RegKeyExists(HKLM64, 'SYSTEM\CurrentControlSet\Services\VasleshKonProxy');
    Checked := True;
  end;
  Result := Active;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: Integer;
begin
  if (CurStep <> ssPostInstall) or not IsActive then
    Exit;
  WizardForm.StatusLabel.Caption := 'Updating the service...';
  if not Exec(ExpandConstant('{tmp}\package\vasleshkon-cli.exe'), 'install -NoPrompt', '', SW_HIDE, ewWaitUntilTerminated, Code) then
    Code := 1;
  if Code <> 0 then
    RaiseException('The update failed with exit code ' + IntToStr(Code) + '. Open VasleshKon and choose Repair.');
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Cli: String;
  Code: Integer;
begin
  Cli := ExpandConstant('{app}\vasleshkon-cli.exe');
  if (CurUninstallStep <> usUninstall) or not FileExists(Cli) then
    Exit;
  if not Exec(Cli, 'uninstall -NoPrompt', '', SW_HIDE, ewWaitUntilTerminated, Code) then
    Code := 1;
  if Code <> 0 then
  begin
    SuppressibleMsgBox('VasleshKon could not undo its Windows changes (exit code ' + IntToStr(Code) + '), so nothing else was removed. Open the app and try Uninstall there.', mbError, MB_OK, IDOK);
    Abort;
  end;
end;
