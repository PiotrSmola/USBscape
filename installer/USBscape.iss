#ifndef Version
  #define Version "0.1.0"
#endif

[Setup]
AppId=USBscape
AppName=USBscape
AppVersion={#Version}
AppPublisher=Piotr Smoła
DefaultDirName={localappdata}\Programs\USBscape
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
OutputDir=..\setup
OutputBaseFilename=USBscape-Setup-{#Version}-x64
Compression=lzma2
SolidCompression=yes
UninstallDisplayIcon={app}\USBscape.exe
SetupIconFile=..\app\assets\usbscape.ico
WizardStyle=modern
CloseApplications=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "pl"; MessagesFile: "compiler:Languages\Polish.isl"

[Files]
Source: "..\dist\USBscape.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\OFL.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\docs\usbscape-map-pl.png"; DestDir: "{app}\docs"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\USBscape"; Filename: "{app}\USBscape.exe"

[Run]
Filename: "{app}\USBscape.exe"; Description: "{cm:LaunchProgram,USBscape}"; Flags: nowait postinstall skipifsilent

[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Command: String;
begin
  if CurUninstallStep = usUninstall then
    if RegQueryStringValue(HKCU, RunKey, 'USBscape', Command) then
      if CompareText(Command, ExpandConstant('"{app}\USBscape.exe" --background')) = 0 then
        RegDeleteValue(HKCU, RunKey, 'USBscape');
end;
