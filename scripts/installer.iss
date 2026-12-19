; Sable Setup for Windows 11 x64. Compile with scripts/package-installer.ps1,
; which passes the version and the tested executable:
;   ISCC /DAppVersion=0.4.0 /DExecutable=C:\...\sable.exe scripts\installer.iss
;
; Installs for the current user with no administrator prompt. The folder is
; the user's own, so Sable's in-app updates can replace sable.exe in place.
; Settings, history and credentials live in the Windows profile and are left
; alone on upgrade and on uninstall.

#ifndef AppVersion
  #error Pass /DAppVersion=<major.minor.patch>
#endif
#ifndef Executable
  #error Pass /DExecutable=<path to the tested sable.exe>
#endif

[Setup]
; Never change AppId: Windows matches upgrades and the uninstall entry by it.
AppId={{6F2B6C1E-5D0B-4E53-9C6A-7E7D0C8B4A21}
AppName=Sable
AppVersion={#AppVersion}
AppVerName=Sable {#AppVersion}
AppPublisher=UnifiedOblivion
AppPublisherURL=https://github.com/UnifiedOblivion/Sable
AppSupportURL=https://github.com/UnifiedOblivion/Sable/issues
AppUpdatesURL=https://github.com/UnifiedOblivion/Sable/releases
VersionInfoVersion={#AppVersion}
VersionInfoProductName=Sable
VersionInfoDescription=Sable Setup
DefaultDirName={localappdata}\Programs\Sable
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
DisableProgramGroupPage=yes
DisableDirPage=auto
DisableReadyPage=yes
WizardStyle=modern
SetupIconFile=..\assets\sable.ico
UninstallDisplayIcon={app}\sable.exe
UninstallDisplayName=Sable
Compression=lzma2/max
SolidCompression=yes
OutputBaseFilename=Sable-Setup-x64
; Sable is asked to close by this script, which it does cleanly. Restart
; Manager is left out of it: it would end the process without that.
CloseApplications=no
ChangesAssociations=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "startup"; Description: "Start Sable when I sign in to Windows"
Name: "desktopicon"; Description: "Add a desktop shortcut"; Flags: unchecked

[Files]
Source: "{#Executable}"; DestDir: "{app}"; DestName: "sable.exe"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Sable"; Filename: "{app}\sable.exe"
Name: "{autodesktop}\Sable"; Filename: "{app}\sable.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Sable"; ValueData: """{app}\sable.exe"""; Tasks: startup; Flags: uninsdeletevalue

[Run]
Filename: "{app}\sable.exe"; Description: "Open Sable"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; Take Sable's entries out of other tools' hook files while it can still
; run, so those tools are not left calling a program that is gone.
Filename: "{app}\sable.exe"; Parameters: "--remove-agent-hooks"; RunOnceId: "RemoveAgentHooks"; Flags: runhidden waituntilterminated

[UninstallDelete]
; The copy an in-app update keeps beside the new one.
Type: files; Name: "{app}\sable.previous-*.exe"

[Code]
// Ask every running Sable to close, as its own Quit does, and give it a
// moment to put the Windows taskbar back. Sable runs one copy at a time.
procedure CloseSable;
var
  Code, Tries: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/IM sable.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  if Code <> 0 then
    exit;
  for Tries := 1 to 40 do
  begin
    Exec(ExpandConstant('{cmd}'), '/C tasklist /FI "IMAGENAME eq sable.exe" /NH | find /I "sable.exe"', '', SW_HIDE, ewWaitUntilTerminated, Code);
    if Code <> 0 then
      exit;
    Sleep(150);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  CloseSable;
  Result := '';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usAppMutexCheck then
    CloseSable;
end;
