; Kelpline's setup, for Inno Setup 7. Build it with setup\build.ps1.
;
; It is for the person who is signed in to Windows and needs no administrator. Equalizer
; APO's installer comes along, but is only run when somebody asks for it in Kelpline.

#ifndef Version
  #error Build this with setup\build.ps1
#endif

[Setup]
#ifdef Check
AppId=KelplineCheck
AppName=KelplineCheck
#else
AppId=Kelpline
AppName=Kelpline
#endif
AppVersion={#Version}
AppVerName=Kelpline {#Version}
AppPublisher=The Kelpline authors
VersionInfoVersion={#Version}
DefaultDirName={localappdata}\Programs\Kelpline
; Kelpline looks for itself in this folder, so there is nothing to choose.
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
SetupIconFile=..\assets\kelpline.ico
UninstallDisplayIcon={app}\Kelpline.exe
UninstallDisplayName=Kelpline
WizardStyle=modern dynamic
#ifdef Check
Compression=none
#else
Compression=lzma2/max
SolidCompression=yes
#endif
; An open Kelpline is asked to close first, and puts the sound back as it does.
CloseApplications=yes
RestartApplications=no
OutputDir={#Out}
OutputBaseFilename=Kelpline-{#Version}-setup

[Tasks]
Name: desktopicon; Description: "Put Kelpline on the desktop"
Name: withwindows; Description: "Open Kelpline with Windows, minimised"; Flags: unchecked

[Files]
Source: "{#Program}"; DestDir: "{app}"; DestName: "Kelpline.exe"; Flags: ignoreversion
Source: "third-party\EqualizerAPO-x64-1.4.2.exe"; DestDir: "{app}\extras"; Flags: ignoreversion
Source: "third-party\GPL-2.0.txt"; DestDir: "{app}\extras"; DestName: "Equalizer APO - GPL 2.txt"; Flags: ignoreversion
Source: "third-party\About Equalizer APO.txt"; DestDir: "{app}\extras"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "Licence.txt"; Flags: ignoreversion

[InstallDelete]
Type: files; Name: "{app}\Kelpline.old"
Type: files; Name: "{app}\Kelpline.new"

; An update leaves everything as the user has set it since: only what is there is written again.
; The same names as in install.rs, so that Kelpline's settings can switch them later.
#ifndef Check
[Icons]
Name: "{userprograms}\Kelpline"; Filename: "{app}\Kelpline.exe"; Comment: "Music player"; Check: IsWanted('{userprograms}\Kelpline.lnk')
Name: "{userdesktop}\Kelpline"; Filename: "{app}\Kelpline.exe"; Comment: "Music player"; Tasks: desktopicon; Check: IsWanted('{userdesktop}\Kelpline.lnk')

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Kelpline"; ValueData: """{app}\Kelpline.exe"" --with-windows"; Tasks: withwindows; Check: not IsUpdate
; A Kelpline that put itself here before had its own line in Windows' list of apps.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Uninstall\Kelpline"; Flags: deletekey dontcreatekey

[Run]
Filename: "{app}\Kelpline.exe"; Description: "Open Kelpline"; Flags: postinstall nowait skipifsilent
#endif

; After an update that Kelpline has begun by itself, it opens again.
[Run]
Filename: "{app}\Kelpline.exe"; Flags: nowait skipifnotsilent; Check: IsUpdate

[Code]
// Whether Kelpline itself has started this setup, to get a newer version.
function IsUpdate: Boolean;
begin
  Result := ExpandConstant('{param:UPDATE|0}') = '1';
end;

function IsWanted(Link: String): Boolean;
begin
  Result := not IsUpdate or FileExists(ExpandConstant(Link));
end;

// Kelpline knows best what it has kept, so it takes that away itself.
procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Options: String;
  Code: Integer;
begin
  if Step = usUninstall then
  begin
    Options := '--uninstall';
    if UninstallSilent then
      Options := Options + ' --quiet';
    Exec(ExpandConstant('{app}\Kelpline.exe'), Options, '', SW_SHOW, ewWaitUntilTerminated, Code);
  end;
end;
