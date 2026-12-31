; raptaboard's Windows installer (Inno Setup 6). It installs for this user
; only, with no administrator rights needed: into
; %LOCALAPPDATA%\Programs\raptaboard, with a Start menu shortcut, an optional
; desktop shortcut, and an uninstaller in Settings > Apps. Its folder can go
; on this user's PATH (a task, ticked by default), so raptaboard-cli works in
; any terminal; uninstalling takes it off again.
;
; scripts/package.py runs it; by hand:
;   iscc /DAppVersion=0.1.0 /DSourceDir=<folder with raptaboard.exe and docs>
;        /DOutputDir=dist packaging\windows\raptaboard.iss

#ifndef AppVersion
  #error Pass /DAppVersion=x.y.z
#endif
#ifndef SourceDir
  #error Pass /DSourceDir=<staged files>
#endif
#ifndef OutputDir
  #define OutputDir "dist"
#endif

[Setup]
; Keep AppId the same in every version: it's how an update finds the
; installed copy.
AppId={{F04C8F36-E297-4280-BC29-22CEFD768D61}
AppName=raptaboard
AppVersion={#AppVersion}
AppVerName=raptaboard {#AppVersion}
AppPublisher=FRC Team 3200 (Raptacon)
AppPublisherURL=https://github.com/tuffinmuffin/raptaboard
AppSupportURL=https://github.com/tuffinmuffin/raptaboard/issues
PrivilegesRequired=lowest
DefaultDirName={autopf}\raptaboard
DisableProgramGroupPage=yes
DisableDirPage=auto
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=raptaboard-{#AppVersion}-windows-x64-setup
SetupIconFile=..\..\media\icon\raptaboard.ico
UninstallDisplayIcon={app}\raptaboard.exe
UninstallDisplayName=raptaboard
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; An update closes a running raptaboard first (its layout is saved by the
; user, not by the installer). Windows can't always do it (on ARM, its own
; XtaCache service has the program open too): see WaitUntilClosed.
CloseApplications=yes
; Terminals opened after installing see the PATH change.
ChangesEnvironment=yes

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "addtopath"; Description: "Add raptaboard-cli to the PATH, for terminals (content packs: raptaboard-cli packs list)"

[Files]
; Everything scripts/package.py staged (the program, README, changelog and
; licenses), so a file added there is installed too. The portable zip's
; .raptaboard settings folder isn't staged until after this runs.
Source: "{#SourceDir}\*"; DestDir: "{app}"; Excludes: "README.txt,.raptaboard"; Flags: ignoreversion
Source: "{#SourceDir}\README.txt"; DestDir: "{app}"; Flags: ignoreversion isreadme

[Icons]
Name: "{autoprograms}\raptaboard"; Filename: "{app}\raptaboard.exe"
Name: "{autodesktop}\raptaboard"; Filename: "{app}\raptaboard.exe"; Tasks: desktopicon

[Code]
{ Whether `Dir` is one of the entries of this user's PATH. }
function OnPath(Dir: string): Boolean;
var
  Path: string;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Path) then
    Path := '';
  Result := Pos(';' + Uppercase(Dir) + ';', ';' + Uppercase(Path) + ';') > 0;
end;

{ Whether the installed program `Name` is running (or otherwise in use):
  Windows doesn't let a running program's file be written. Tried for a few
  seconds, as closing takes a moment. }
function InUse(Name: string): Boolean;
var
  Path: string;
  Tries: Integer;
  Opened: TFileStream;
begin
  Path := ExpandConstant('{app}\') + Name;
  Result := FileExists(Path);
  Tries := 0;
  while Result and (Tries < 10) do
  begin
    try
      Opened := TFileStream.Create(Path, fmOpenReadWrite or fmShareDenyNone);
      Opened.Free;
      Result := False;
    except
      Tries := Tries + 1;
      Sleep(300);
    end;
  end;
end;

{ Before any file is replaced: ask for raptaboard to be closed if it's
  still running, so an update never stops halfway, with one program new and
  the other old. A silent install gives up here instead, changing nothing. }
procedure WaitUntilClosed;
begin
  while InUse('raptaboard.exe') or InUse('raptaboard-cli.exe') do
  begin
    Log('raptaboard is still running');
    if SuppressibleMsgBox('raptaboard is still open. Close it, then click Retry.',
      mbError, MB_RETRYCANCEL, IDCANCEL) <> IDRETRY then
      Abort;
  end;
end;

{ Installed with the addtopath task: put the install folder on this user's
  PATH (no administrator rights needed), unless it's there, with a ; before
  it only if the PATH doesn't end in one already. }
procedure CurStepChanged(CurStep: TSetupStep);
var
  Path, Dir: string;
begin
  if CurStep = ssInstall then
    WaitUntilClosed;
  if (CurStep <> ssPostInstall) or not WizardIsTaskSelected('addtopath') then
    exit;
  Dir := ExpandConstant('{app}');
  if OnPath(Dir) then
    exit;
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Path) then
    Path := '';
  if (Length(Path) > 0) and (Path[Length(Path)] <> ';') then
    Path := Path + ';';
  RegWriteExpandStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Path + Dir);
end;

{ Uninstalling: take the install folder off this user's PATH (every copy of
  it), leaving the other entries as they were. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Path, Dir: string;
begin
  if CurUninstallStep <> usPostUninstall then
    exit;
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Path) then
    exit;
  Dir := ExpandConstant('{app}');
  Path := ';' + Path + ';';
  while Pos(';' + Uppercase(Dir) + ';', Uppercase(Path)) > 0 do
    Delete(Path, Pos(';' + Uppercase(Dir) + ';', Uppercase(Path)), Length(Dir) + 1);
  { Drop the ; added at each end. }
  if (Length(Path) > 0) and (Path[1] = ';') then
    Delete(Path, 1, 1);
  if (Length(Path) > 0) and (Path[Length(Path)] = ';') then
    Delete(Path, Length(Path), 1);
  RegWriteExpandStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Path);
end;

[Run]
Filename: "{app}\raptaboard.exe"; Description: "{cm:LaunchProgram,raptaboard}"; Flags: nowait postinstall skipifsilent
