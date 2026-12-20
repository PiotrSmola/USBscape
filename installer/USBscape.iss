[Setup]
AppId=USBscape
AppName=USBscape
AppVersion=0.1.0
AppPublisher=Piotr Smoła
DefaultDirName={localappdata}\Programs\USBscape
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
OutputDir=..\setup
OutputBaseFilename=USBscape-Setup-0.1.0-x64
Compression=lzma2
SolidCompression=yes
UninstallDisplayIcon={app}\USBscape.exe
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

[Icons]
Name: "{userprograms}\USBscape"; Filename: "{app}\USBscape.exe"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "USBscape"; Flags: dontcreatekey uninstalldeletevalue

[Run]
Filename: "{app}\USBscape.exe"; Description: "{cm:LaunchProgram,USBscape}"; Flags: nowait postinstall skipifsilent
