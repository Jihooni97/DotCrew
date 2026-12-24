; The setup program for Windows, for Inno Setup 6. It installs for one person and needs no administrator:
; "Update now" in the app can then put a new version in the place of the old one by itself.
; iscc /DVersion=1.2.3 /DFrom=<folder with DotCrew.exe and its texts> /O<folder> /F<name> setup.iss

[Setup]
; src/win/install.rs looks for this name.
AppId=Jihooni97.DotCrew
AppName=DotCrew
AppVersion={#Version}
AppVerName=DotCrew {#Version}
AppPublisher=Jihooni97
AppPublisherURL=https://jihooni97.github.io/DotCrew/
AppSupportURL=https://github.com/Jihooni97/DotCrew/issues
VersionInfoVersion={#Version}
UninstallDisplayName=DotCrew
UninstallDisplayIcon={app}\DotCrew.exe
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\DotCrew
DisableDirPage=yes
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
; Closing its window only hides DotCrew, so the code below asks it to quit.
CloseApplications=no
SetupMutex=Local\DotCrew-setup
WizardStyle=modern dynamic
WizardImageFile=..\..\assets\setup.png
WizardSmallImageFile=..\..\docs\images\icon.png
SetupIconFile=..\..\assets\DotCrew.ico
Compression=lzma2
SolidCompression=yes
ShowLanguageDialog=auto

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ko"; MessagesFile: "compiler:Languages\Korean.isl"

[CustomMessages]
en.StillRuns=DotCrew is still running. Quit it with a right click on its icon next to the clock, then try again.
ko.StillRuns=DotCrew가 아직 실행 중이에요. 시계 옆 아이콘을 오른쪽 클릭해서 종료한 다음 다시 시도하세요.
en.ForgetToo=Delete your DotCrew settings too?%n%nIf you want to install DotCrew again later, choose No.
ko.ForgetToo=DotCrew 설정도 지울까요?%n%n나중에 다시 설치할 생각이면 "아니요"를 고르세요.

[Files]
Source: "{#From}\DotCrew.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#From}\README.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#From}\LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#From}\LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\DotCrew"; Filename: "{app}\DotCrew.exe"; AppUserModelID: "Jihooni97.DotCrew"

[Run]
Filename: "{app}\DotCrew.exe"; Description: "{cm:LaunchProgram,DotCrew}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\DotCrew.exe"; Parameters: "--leave"; RunOnceId: "leave"

[UninstallDelete]
; Left over if the computer went off during an update.
Type: files; Name: "{app}\DotCrew-old.exe"
Type: files; Name: "{app}\DotCrew-new.exe"

[Code]
const
  MAY_SET = 2;

function OpenEvent(Access: LongWord; Inherit: Boolean; Name: String): THandle;
  external 'OpenEventW@kernel32.dll stdcall';
function SetEvent(Event: THandle): Boolean;
  external 'SetEvent@kernel32.dll stdcall';
function CloseHandle(Any: THandle): Boolean;
  external 'CloseHandle@kernel32.dll stdcall';

{ Every DotCrew has this event while it runs, wherever its file is. }
function Runs: Boolean;
var
  Event: THandle;
begin
  Event := OpenEvent(MAY_SET, False, 'Local\DotCrew-show-window');
  Result := Event <> 0;
  if Result then
    CloseHandle(Event);
end;

function Ended(Tries: Integer): Boolean;
begin
  while Runs and (Tries > 0) do
  begin
    Sleep(200);
    Tries := Tries - 1;
  end;
  Result := not Runs;
end;

function EndDotCrew: Boolean;
var
  Quit: THandle;
  Code: Integer;
begin
  Result := not Runs;
  if Result then
    exit;
  { Versions before 0.1.4 do not know this event. }
  Quit := OpenEvent(MAY_SET, False, 'Local\DotCrew-quit');
  if Quit <> 0 then
  begin
    SetEvent(Quit);
    CloseHandle(Quit);
    Result := Ended(50);
    if Result then
      Log('DotCrew has quit by itself');
  end;
  if not Result then
  begin
    Log('DotCrew is ended');
    Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM DotCrew.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
    Result := Ended(25);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if not EndDotCrew then
    Result := CustomMessage('StillRuns');
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if Step = usUninstall then
    EndDotCrew;
  if (Step = usPostUninstall) and not UninstallSilent then
    if MsgBox(CustomMessage('ForgetToo'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      DelTree(ExpandConstant('{userappdata}\DotCrew'), True, True, True);
end;
