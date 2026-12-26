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
; How long sable.exe may take for one answer, in milliseconds. It takes a
; tenth of a second, and up to ten where another Sable is writing.
#ifndef Patience
  #define Patience "20000"
#endif

[Code]
type
  // As Windows has them for a 32-bit program, which Setup is.
  TStartupInfo = record
    Size, Reserved, Desktop, Title: DWORD;
    Left, Top, Width, Height, Columns, Rows, Colors, Flags: DWORD;
    Show, More: Word;
    Rest, Input, Output, Errors: DWORD;
  end;
  TProcessInformation = record
    Process, Thread: THandle;
    ProcessId, ThreadId: DWORD;
  end;

function CreateEvent(Attributes: Integer; Manual, Initial: BOOL; Name: String): THandle;
  external 'CreateEventW@kernel32.dll stdcall';
function CreateFile(Name: String; Access, Share: DWORD; Attributes: Integer; How, Flags: DWORD; Like: THandle): THandle;
  external 'CreateFileW@kernel32.dll stdcall';
function GetFinalPathNameByHandle(Handle: THandle; Name: String; Size, Flags: DWORD): DWORD;
  external 'GetFinalPathNameByHandleW@kernel32.dll stdcall';
function DeviceIoControl(Handle: THandle; What: DWORD; Input, InputSize: DWORD; Output: String; OutputSize: DWORD; var Size: DWORD; Later: DWORD): BOOL;
  external 'DeviceIoControl@kernel32.dll stdcall';
function SetEvent(Event: THandle): BOOL;
  external 'SetEvent@kernel32.dll stdcall';
function ResetEvent(Event: THandle): BOOL;
  external 'ResetEvent@kernel32.dll stdcall';
function CloseHandle(Handle: THandle): BOOL;
  external 'CloseHandle@kernel32.dll stdcall';
function CreateProcess(Exe, Line: String; Rights, ThreadRights: DWORD; Inherit: BOOL; Flags, Around: DWORD; Folder: String; var Start: TStartupInfo; var Made: TProcessInformation): BOOL;
  external 'CreateProcessW@kernel32.dll stdcall';
function OpenProcess(Access: DWORD; Inherit: BOOL; Id: DWORD): THandle;
  external 'OpenProcess@kernel32.dll stdcall';
function QueryFullProcessImageName(Process: THandle; Flags: DWORD; Name: String; var Size: DWORD): BOOL;
  external 'QueryFullProcessImageNameW@kernel32.dll stdcall';
function WaitForSingleObject(Handle: THandle; Milliseconds: DWORD): DWORD;
  external 'WaitForSingleObject@kernel32.dll stdcall';
function GetExitCodeProcess(Process: THandle; var Code: DWORD): BOOL;
  external 'GetExitCodeProcess@kernel32.dll stdcall';
function TerminateProcess(Process: THandle; Code: DWORD): BOOL;
  external 'TerminateProcess@kernel32.dll stdcall';
function FindWindowEx(Above, After: HWND; ClassName, Title: DWORD): HWND;
  external 'FindWindowExW@user32.dll stdcall';
function GetClassName(Window: HWND; Name: String; Size: Integer): Integer;
  external 'GetClassNameW@user32.dll stdcall';
function GetWindowThreadProcessId(Window: HWND; var Process: DWORD): DWORD;
  external 'GetWindowThreadProcessId@user32.dll stdcall';
function SendMessageTimeout(Window: HWND; Msg: DWORD; W, L: Longint; Flags, Timeout, Answer: DWORD): Longint;
  external 'SendMessageTimeoutW@user32.dll stdcall';

function SableExe: String;
begin
  Result := ExpandConstant('{#SableFolder}\sable.exe');
end;

function SableKey(const At: String): String;
begin
  Result := 'Software\{#Under}' + At;
end;

// The folder itself, and not where it leads. Shared with everyone,
// OPEN_EXISTING, and FILE_FLAG_BACKUP_SEMANTICS, which a folder needs.
function OpenFolder(const Folder: String; const Flags: DWORD): THandle;
begin
  Result := CreateFile(Folder, 0, 7, 0, 3, $02000000 or Flags, 0);
end;

// Where a junction, or a link to a folder, leads: by what is written in it.
// Empty for every other folder. Inno Setup has Windows forbid it to go through
// one that a person has made (RedirectionGuard), and that stays so. To read
// one is allowed.
function LeadsTo(const Folder: String): String;
var
  Handle: THandle;
  Size: DWORD;
  Data: String;
  Text: Integer;
begin
  Result := '';
  // FILE_FLAG_OPEN_REPARSE_POINT
  Handle := OpenFolder(Folder, $00200000);
  if Handle = THandle(-1) then
    exit;
  // As much as there can be. Two bytes are one letter here.
  SetLength(Data, 8192);
  // FSCTL_GET_REPARSE_POINT
  if DeviceIoControl(Handle, $900A8, 0, 0, Data, 16384, Size, 0) then
    if (Size > 20) and (Ord(Data[2]) = $A000) then
    begin
      Text := 0;
      // IO_REPARSE_TAG_MOUNT_POINT and IO_REPARSE_TAG_SYMLINK
      case Ord(Data[1]) of
        $3: Text := 9;
        $C: Text := 11;
      end;
      if Text > 0 then
        Result := Copy(Data, Text + Ord(Data[5]) div 2, Ord(Data[6]) div 2);
      // Another one leads to a drive without a letter, or from where it is.
      if (Copy(Result, 1, 4) = '\??\') and (Copy(Result, 6, 2) = ':\') then
        Result := RemoveBackslash(Copy(Result, 5, Length(Result)))
      else
        Result := '';
    end;
  CloseHandle(Handle);
end;

// A path past every junction, every letter made with "subst" and every short
// name. It goes by the folders, which are there for a while after the program
// is gone. Where Windows does not answer, the path stays as it is.
function Resolved(const Exe: String): String;
var
  Folder: THandle;
  Size: DWORD;
  Name, Target: String;
  Stop, Links: Integer;
begin
  Result := Exe;
  Links := 0;
  // One folder after the other, from the one behind "C:\" on.
  Stop := 4;
  while Stop <= Length(Result) do
  begin
    if Result[Stop] = '\' then
    begin
      Target := LeadsTo(Copy(Result, 1, Stop - 1));
      // Two that lead to each other would never end.
      if (Target <> '') and (Links < 32) then
      begin
        Result := Target + Copy(Result, Stop, Length(Result));
        Links := Links + 1;
        Stop := 3;
      end;
    end;
    Stop := Stop + 1;
  end;
  Folder := OpenFolder(ExtractFileDir(Result), 0);
  if Folder = THandle(-1) then
    exit;
  SetLength(Name, 2048);
  Size := GetFinalPathNameByHandle(Folder, Name, 2048, 0);
  if (Size > 0) and (Size < 2048) then
    Result := AddBackslash(Copy(Name, 1, Size)) + ExtractFileName(Result);
  CloseHandle(Folder);
end;

// Whether a path leads to this copy of Sable, however it is written.
function IsThisSable(const Exe: String): Boolean;
begin
  Result := CompareText(Exe, SableExe) = 0;
  // Sable takes folders only on a drive of this PC, so no server is asked.
  if not Result and (Copy(Exe, 2, 2) = ':\') and (CompareText(ExtractFileName(Exe), 'sable.exe') = 0) then
    Result := CompareText(Resolved(Exe), Resolved(SableExe)) = 0;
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

// The process of a window, where that is this copy of Sable. 0 for others.
function SableOf(Window: HWND): THandle;
var
  Id, Size: DWORD;
  Name: String;
begin
  GetWindowThreadProcessId(Window, Id);
  // To end it, to ask for its name, and to wait for its end.
  Result := OpenProcess($101001, False, Id);
  if Result = 0 then
    exit;
  Size := 1024;
  SetLength(Name, Size);
  if QueryFullProcessImageName(Result, 0, Name, Size) then
    if CompareText(Copy(Name, 1, Size), SableExe) = 0 then
      exit;
  CloseHandle(Result);
  Result := 0;
end;

// A Sable with a window that does not answer for three seconds. The windows
// that are Sable's own have a class like "Sable.Native". One that copies
// files has none of those, and is not meant.
function HungSable: THandle;
var
  Window: HWND;
  Name: String;
  Number, Size: Integer;
begin
  Result := 0;
  Window := 0;
  // Windows that come and go could make this start over again and again.
  for Number := 1 to 10000 do
  begin
    Window := FindWindowEx(0, Window, 0, 0);
    if Window = 0 then
      exit;
    SetLength(Name, 256);
    Size := GetClassName(Window, Name, 256);
    if Pos('Sable.', Copy(Name, 1, Size)) = 1 then
      // WM_NULL, and SMTO_ABORTIFHUNG.
      if SendMessageTimeout(Window, 0, 0, 0, 2, 3000, 0) = 0 then
      begin
        Result := SableOf(Window);
        if Result <> 0 then
          exit;
      end;
  end;
end;

// End a Sable that hangs, where the person agrees. A Setup that shows nothing
// does it, for it could never go on. The Windows taskbar, where Sable has put
// it away, is given back by the next Sable or by --remove-agent-hooks.
function EndHungSable: Boolean;
var
  Sable: THandle;
begin
  Result := False;
  Sable := HungSable;
  if Sable = 0 then
    exit;
  Log('Folders: Sable does not answer.');
  if SuppressibleMsgBox('Sable isn''t responding. End it now?', mbConfirmation, MB_YESNO, IDYES) = IDYES then
  begin
    TerminateProcess(Sable, 1);
    Result := WaitForSingleObject(Sable, 5000) = 0;
    if Result then
      Log('Folders: it was ended.');
  end;
  CloseHandle(Sable);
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
  // Settings is a process of its own, and may hang beside the other.
  while not Result do
  begin
    if not EndHungSable then
      break;
    Result := IsFree(SableExe);
  end;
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
  Exe: Integer;
begin
  Result := False;
  if not RegQueryStringValue(HKCU, Shell + '\' + Verb + '\command', '', Command) then
    exit;
  Exe := Pos('" --open', Lowercase(Command));
  if (Exe > 2) and (Command[1] = '"') then
    Result := IsThisSable(Copy(Command, 2, Exe - 2));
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
  Result := RegQueryStringValue(HKCU, SableKey(At), 'Exe', Exe) and IsThisSable(Exe);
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
      RegDeleteKeyIfEmpty(HKCU, Shell);
      RegDeleteKeyIfEmpty(HKCU, RemoveBackslash(ExtractFilePath(Shell)));
    end;
    Number := Number + 1;
  end;
  RegDeleteKeyIfEmpty(HKCU, SableKey('Classes\CLSID'));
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
  // It could not be asked, or did not answer.
  Silent = -1;

var
  // It did not end by itself, so nothing should wait for it again.
  SableHangs: Boolean;

function AskSable(const Params: String): Integer;
var
  Start: TStartupInfo;
  Made: TProcessInformation;
  Code: DWORD;
  Runs: Boolean;
begin
  Result := Silent;
  Start.Size := 68;
  // STARTF_USESHOWWINDOW
  Start.Flags := 1;
  Start.Show := SW_HIDE;
  Runs := FileExists(SableExe) and KnowsFolders;
  if Runs then
    Runs := CreateProcess(SableExe, '"' + SableExe + '" ' + Params, 0, 0, False, 0, 0, ExtractFilePath(SableExe), Start, Made);
  if Runs then
  begin
    if WaitForSingleObject(Made.Process, {#Patience}) <> 0 then
    begin
      Log('Folders: sable.exe does not answer, and is ended.');
      SableHangs := True;
      TerminateProcess(Made.Process, 1);
      WaitForSingleObject(Made.Process, 5000);
    end
    else if GetExitCodeProcess(Made.Process, Code) then
      Result := Code;
    CloseHandle(Made.Thread);
    CloseHandle(Made.Process);
  end;
  Log('Folders: sable.exe ' + Params + ' ended with ' + IntToStr(Result));
end;

// For good, before the program is removed. True when nothing starts it now.
function GiveFoldersBack: Boolean;
var
  Answer: Integer;
begin
  Answer := Done;
  // Sable itself is asked, whatever the registry says here. It knows its own
  // file by any path that leads there.
  if SableHasFolders or (FileExists(SableExe) and KnowsFolders) then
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
// missing, too old or broken is made good by what Setup is about to do, and
// that is all that helps a person whose folders ask for such a one. So only
// one that runs, and says that Windows refused, stops Setup.
function LendFoldersBack: Boolean;
begin
  Result := True;
  if FileExists(SableExe) and KnowsFolders and SableHasFolders then
    Result := AskSable('--give-back for-now') <> Failed;
end;
