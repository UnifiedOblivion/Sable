; Closing Sable, and giving folders back to whoever had them, before Setup or
; the uninstaller touches sable.exe. Part of installer.iss. The test
; `setup_gives_folders_back` in crates/host/tests/files_take.rs runs the same
; code in a Setup that installs nothing, below a registry key of its own.

; Where the program and its keys are. Only the test names others.
#ifndef Under
  #define Under ""
#endif
#ifndef SableImage
  #define SableImage "sable.exe"
#endif
#ifndef SableFolder
  #define SableFolder "{app}"
#endif
#ifndef WayBack
  #define WayBack "{localappdata}\Sable\Give folders back.reg"
#endif
; An older one does not know --give-back, and would open instead.
#ifndef GivesBackSince
  #define GivesBackSince "0, 9, 0, 0"
#endif

[Code]
function CreateEvent(Attributes: Integer; Manual, Initial: BOOL; Name: String): THandle;
  external 'CreateEventW@kernel32.dll stdcall';
function SetEvent(Event: THandle): BOOL;
  external 'SetEvent@kernel32.dll stdcall';
function ResetEvent(Event: THandle): BOOL;
  external 'ResetEvent@kernel32.dll stdcall';
function CloseHandle(Handle: THandle): BOOL;
  external 'CloseHandle@kernel32.dll stdcall';

function SableExe: String;
begin
  Result := ExpandConstant('{#SableFolder}\sable.exe');
end;

function SableKey(const At: String): String;
begin
  Result := 'Software\{#Under}' + At;
end;

// A program that runs cannot be opened for writing. One that has just ended
// may be looked at by a virus scanner for a moment.
function IsFree(const Exe: String): Boolean;
var
  Stream: TFileStream;
  Tries: Integer;
begin
  Result := not FileExists(Exe);
  for Tries := 1 to 20 do
  begin
    if Result then
      break;
    try
      Stream := TFileStream.Create(Exe, fmOpenReadWrite or fmShareDenyNone);
      Stream.Free;
      Result := True;
    except
      Sleep(100);
    end;
  end;
end;

// Ask every running Sable to close, as its own Quit does, and give it a
// moment to put the Windows taskbar back. Sable runs one copy at a time.
// taskkill only reaches a process that has a window. The event asks the
// others: see crates/host/src/files/leaving.rs. False when the program is
// still in use after that, as it is while files are being copied.
function CloseSable: Boolean;
var
  Leaving: THandle;
  Name: String;
  Code, Tries: Integer;
begin
  Name := SableKey('Sable-is-leaving');
  StringChangeEx(Name, '\', '-', True);
  Leaving := CreateEvent(0, True, True, 'Local\' + Name);
  SetEvent(Leaving);
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/IM {#SableImage}', '', SW_HIDE, ewWaitUntilTerminated, Code);
  for Tries := 1 to 40 do
  begin
    Exec(ExpandConstant('{cmd}'), '/C tasklist /FI "IMAGENAME eq {#SableImage}" /NH | find /I "{#SableImage}"', '', SW_HIDE, ewWaitUntilTerminated, Code);
    if Code <> 0 then
      break;
    Sleep(150);
  end;
  Result := IsFree(SableExe);
  ResetEvent(Leaving);
  CloseHandle(Leaving);
  if Result then
    Log('Folders: no Sable runs any more.')
  else
    Log('Folders: Sable is still running.');
end;

function KnowsFolders: Boolean;
var
  Version: Int64;
begin
  Result := GetPackedVersion(SableExe, Version) and
    (ComparePackedVersion(Version, PackVersionComponents({#GivesBackSince})) >= 0);
end;

// The verb of this number that Sable may have taken, and the class it is in.
function FolderVerb(const Number: Integer; var Shell, Verb: String): Boolean;
begin
  Result := True;
  Verb := 'open';
  case Number of
    0: Shell := 'Directory';
    1: begin Shell := 'Directory'; Verb := 'explore'; end;
    2: Shell := 'Drive';
    3: begin Shell := 'Drive'; Verb := 'explore'; end;
    4: begin Shell := 'CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}'; Verb := 'opennewwindow'; end;
    5: Shell := 'CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}';
    6: Shell := 'CLSID\{645FF040-5081-101B-9F08-00AA002F954E}';
  else
    Result := False;
  end;
  Shell := SableKey('Classes\' + Shell + '\shell');
end;

// Whether Windows would start this copy of Sable for that verb.
function StartsSable(const Shell, Verb: String): Boolean;
var
  Command: String;
begin
  Result := RegQueryStringValue(HKCU, Shell + '\' + Verb + '\command', '', Command) and
    (Pos(Lowercase('"' + SableExe + '" --open'), Lowercase(Command)) = 1);
end;

function SableOpensFolders: Boolean;
var
  Number: Integer;
  Shell, Verb: String;
begin
  Result := False;
  Number := 0;
  while FolderVerb(Number, Shell, Verb) do
  begin
    if StartsSable(Shell, Verb) then
    begin
      Log('Folders: this copy of Sable has ' + Shell + '\' + Verb);
      Result := True;
    end;
    Number := Number + 1;
  end;
end;

function IsKeptFor(const At: String): Boolean;
var
  Exe: String;
begin
  Result := RegQueryStringValue(HKCU, SableKey(At), 'Exe', Exe) and (CompareText(Exe, SableExe) = 0);
end;

// Folders are this copy's, or will be again when it starts.
function SableHasFolders: Boolean;
begin
  Result := SableOpensFolders;
  if not Result then
    Result := IsKeptFor('Sable\Before') or IsKeptFor('Sable\Resting');
end;

// Without Sable's own help, because the program is gone or does not run:
// take out what starts it. File Explorer opens folders then.
procedure TakeSableOut;
var
  Number: Integer;
  Shell, Verb, Chosen: String;
begin
  Log('Folders: taking this copy of Sable out without its help.');
  Number := 0;
  while FolderVerb(Number, Shell, Verb) do
  begin
    if StartsSable(Shell, Verb) then
    begin
      // First what a double click means, where that is the verb that goes.
      if (Verb = 'open') and RegQueryStringValue(HKCU, Shell, '', Chosen) and (CompareText(Chosen, Verb) = 0) then
        RegDeleteValue(HKCU, Shell, '');
      RegDeleteKeyIncludingSubkeys(HKCU, Shell + '\' + Verb);
    end;
    Number := Number + 1;
  end;
  if IsKeptFor('Sable\Before') or IsKeptFor('Sable\Resting') then
  begin
    RegDeleteKeyIncludingSubkeys(HKCU, SableKey('Sable\Before'));
    RegDeleteKeyIncludingSubkeys(HKCU, SableKey('Sable\Resting'));
    RegDeleteKeyIfEmpty(HKCU, SableKey('Sable'));
    DeleteFile(ExpandConstant('{#WayBack}'));
  end;
end;

const
  // What sable.exe ends with: `End` in crates/host/src/files/take.rs.
  Done = 0;
  Failed = 3;
  // It could not be asked.
  Silent = -1;

function AskSable(const Params: String): Integer;
begin
  if not FileExists(SableExe) or not KnowsFolders or
    not Exec(SableExe, Params, '', SW_HIDE, ewWaitUntilTerminated, Result) then
    Result := Silent;
  Log('Folders: sable.exe ' + Params + ' ended with ' + IntToStr(Result));
end;

// For good, before the program is removed. True when nothing starts it now.
function GiveFoldersBack: Boolean;
var
  Answer: Integer;
begin
  Answer := Done;
  if SableHasFolders then
    Answer := AskSable('--give-back');
  // Where Windows refused, what was there before is still written down, and
  // the next try gives back the rest of it.
  if (Answer <> Done) and (Answer <> Failed) then
    TakeSableOut;
  Result := (Answer <> Failed) and not SableOpensFolders;
  if Result then
    Log('Folders: nothing starts this copy of Sable.');
end;

// Until the next start, while the program is being replaced. A copy that is
// missing or too old is made good by what Setup is about to do.
function LendFoldersBack: Boolean;
begin
  Result := True;
  if FileExists(SableExe) and KnowsFolders and SableHasFolders then
    Result := (AskSable('--give-back for-now') = Done) and not SableOpensFolders;
end;
