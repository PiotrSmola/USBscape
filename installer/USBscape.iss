; One installer for everything: a first installation, an update and a repair.
; ISCC "/DVersion=0.2.0" installer/USBscape.iss, the version is in Cargo.toml.
#ifndef Version
  #error Pass the version from Cargo.toml: /DVersion=x.y.z
#endif

[Setup]
; Never change the AppId. It is how an update finds the installed version.
AppId=USBscape
AppName=USBscape
AppVersion={#Version}
AppVerName=USBscape {#Version}
AppPublisher=Piotr Smoła
VersionInfoVersion={#Version}
DefaultDirName={localappdata}\Programs\USBscape
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
MinVersion=10.0
OutputDir=..\setup
OutputBaseFilename=USBscape-Setup-{#Version}-x64
Compression=lzma2
SolidCompression=yes
UninstallDisplayName=USBscape
UninstallDisplayIcon={app}\USBscape.exe
SetupIconFile=..\app\assets\usbscape.ico
WizardStyle=modern
; Take the language of Windows, ask only when it is neither of the two.
ShowLanguageDialog=auto
; The folder has the name of the program, there is nothing to warn about.
DirExistsWarning=no
; The code below closes the program, which also works while it sits in the tray.
CloseApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"; LicenseFile: "..\dist\LICENSE"; InfoAfterFile: "..\dist\README.txt"
Name: "pl"; MessagesFile: "compiler:Languages\Polish.isl"; LicenseFile: "..\dist\LICENSE"; InfoAfterFile: "..\dist\CZYTAJ.txt"

[CustomMessages]
en.Update=Update
pl.Update=Aktualizuj
en.UpdateNow=Click Update to continue.
pl.UpdateNow=Kliknij Aktualizuj, aby kontynuować.
en.UpdateMemo=USBscape %1 is installed and will be updated to %2.
pl.UpdateMemo=USBscape %1 jest już zainstalowany i zostanie zaktualizowany do %2.
en.RepairMemo=USBscape %1 is already installed. Its files will be replaced.
pl.RepairMemo=USBscape %1 jest już zainstalowany. Jego pliki zostaną zastąpione.
en.KeepMemo=Settings, port names and history stay.
pl.KeepMemo=Ustawienia, nazwy portów i historia zostaną.
en.Older=A newer USBscape %1 is installed. Replace it with the older %2?
pl.Older=Zainstalowany jest nowszy USBscape %1. Zastąpić go starszym %2?
en.Running=USBscape is still running. Quit it from its icon in the taskbar and try again.
pl.Running=USBscape nadal działa. Zakończ go z menu ikony na pasku zadań i spróbuj ponownie.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[InstallDelete]
; Up to 0.3.3 the pages for programmers came along.
Type: files; Name: "{app}\README.md"
Type: filesandordirs; Name: "{app}\docs"

[Files]
Source: "..\dist\USBscape.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\OFL.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\THIRD-PARTY.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\README.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\CZYTAJ.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\CHANGELOG.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\USBscape"; Filename: "{app}\USBscape.exe"
Name: "{userdesktop}\USBscape"; Filename: "{app}\USBscape.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\USBscape.exe"; Description: "{cm:LaunchProgram,USBscape}"; Flags: nowait postinstall skipifsilent
; A silent update brings back the program that it closed.
Filename: "{app}\USBscape.exe"; Parameters: "--background"; Flags: nowait skipifnotsilent; Check: WasRunning

[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\USBscape_is1';
  WM_CLOSE = $0010;

var
  Installed: String;
  Closed: Boolean;

{ -1: the installed version is older, 0: the same or unreadable, 1: newer. }
function Compared: Integer;
var
  Old, New: Int64;
begin
  Result := 0;
  if StrToVersion(Installed, Old) and StrToVersion('{#Version}', New) then
    Result := ComparePackedVersion(Old, New);
end;

function InitializeSetup: Boolean;
begin
  Result := True;
  if not RegQueryStringValue(HKCU, UninstallKey, 'DisplayVersion', Installed) then
    Installed := '';
  if (Installed <> '') and (Compared > 0) then
    Result := SuppressibleMsgBox(FmtMessage(CustomMessage('Older'), [Installed, '{#Version}']),
      mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES;
end;

function UpdateReadyMemo(Space, NewLine, MemoUserInfoInfo, MemoDirInfo, MemoTypeInfo,
  MemoComponentsInfo, MemoGroupInfo, MemoTasksInfo: String): String;
begin
  Result := MemoDirInfo;
  if MemoTasksInfo <> '' then
    Result := Result + NewLine + NewLine + MemoTasksInfo;
  if Installed = '' then
    exit;
  if Compared = 0 then
    Result := FmtMessage(CustomMessage('RepairMemo'), [Installed])
  else
    Result := FmtMessage(CustomMessage('UpdateMemo'), [Installed, '{#Version}']);
  Result := Result + NewLine + CustomMessage('KeepMemo');
end;

{ Shortcuts, licence and readme belong to the first installation. }
function ShouldSkipPage(Page: Integer): Boolean;
begin
  Result := (Installed <> '') and
    ((Page = wpSelectTasks) or (Page = wpLicense) or (Page = wpInfoAfter));
end;

procedure CurPageChanged(Page: Integer);
begin
  if (Page = wpReady) and (Installed <> '') and (Compared < 0) then begin
    WizardForm.NextButton.Caption := CustomMessage('Update');
    WizardForm.ReadyLabel.Caption := CustomMessage('UpdateNow');
  end;
end;

function WasRunning: Boolean;
begin
  Result := Closed;
end;

{ Ask the running program to quit, also a copy started from another folder. A
  speed test is stopped first and removes its file, which can take a while. }
function Quit: Boolean;
var
  Window: HWND;
  Tries: Integer;
begin
  Result := True;
  if not CheckForMutexes('USBscape.Instance.1') then
    exit;
  Window := FindWindowByClassName('USBscape.Tray.1');
  if Window <> 0 then
    PostMessage(Window, WM_CLOSE, 0, 0);
  for Tries := 1 to 75 do begin
    if not CheckForMutexes('USBscape.Instance.1') then begin
      { The file stays locked for a moment after that. }
      Sleep(300);
      Closed := True;
      exit;
    end;
    Sleep(200);
  end;
  Result := False;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if not Quit then
    Result := CustomMessage('Running');
end;

procedure CurStepChanged(Step: TSetupStep);
var
  Command: String;
begin
  { Someone who used the portable program would keep starting the old copy. }
  if Step = ssPostInstall then
    if RegQueryStringValue(HKCU, RunKey, 'USBscape', Command) then
      RegWriteStringValue(HKCU, RunKey, 'USBscape',
        ExpandConstant('"{app}\USBscape.exe" --background'));
end;

function InitializeUninstall: Boolean;
begin
  Result := Quit;
  if not Result then
    SuppressibleMsgBox(CustomMessage('Running'), mbError, MB_OK, IDOK);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Command: String;
begin
  if CurUninstallStep = usUninstall then
    if RegQueryStringValue(HKCU, RunKey, 'USBscape', Command) then
      if CompareText(Command, ExpandConstant('"{app}\USBscape.exe" --background')) = 0 then
        RegDeleteValue(HKCU, RunKey, 'USBscape');
end;
