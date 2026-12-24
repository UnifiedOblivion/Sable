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

#include "folders.iss"

[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if not CloseSable then
    Result := 'Sable is still running. Let it finish if it is copying files, or end sable.exe in Task Manager. Then run Setup again.'
  // sable.exe is missing for a moment while it is replaced. Until the new
  // one has started, folders open as they did before Sable.
  else if not LendFoldersBack then
    Result := 'Windows couldn''t give your folders back for the update. Your version is unchanged. Try again.';
end;

// Nothing has been removed yet at this step, and Abort ends the uninstaller.
// [UninstallRun] would go on whatever the program says.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep <> usAppMutexCheck then
    exit;
  while not CloseSable do
    if SuppressibleMsgBox('Sable is still running. Let it finish if it is copying files, or end sable.exe in Task Manager. Then try again.', mbError, MB_RETRYCANCEL, IDCANCEL) <> IDRETRY then
      Abort;
  while not GiveFoldersBack do
    if SuppressibleMsgBox('Windows couldn''t give your folders back, so Sable was not removed. Without Sable they would not open.', mbError, MB_RETRYCANCEL, IDCANCEL) <> IDRETRY then
      Abort;
  // [UninstallRun] waits for the program, and would never go on. It only
  // makes a note of one that is not there.
  if SableHangs then
    DeleteFile(SableExe);
end;
