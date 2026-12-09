; Mặc định cài cho người dùng hiện tại; cài cho mọi người dùng thì vào Program Files, khi đó app mới tạo được task admin.

#define AppName "gotiengviet"
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#define AppExe "gotiengviet.exe"

[Setup]
AppId={{B6FB87F2-B1DE-4F87-B22D-30D27A6F1C48}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=n3d06
AppPublisherURL=https://github.com/n3d06/gtv
AppSupportURL=https://github.com/n3d06/gtv/issues
DefaultDirName={autopf}\{#AppName}
DisableProgramGroupPage=yes
DisableDirPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\build\installer
OutputBaseFilename={#AppName}-{#AppVersion}-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\assets\gotiengviet.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
CloseApplications=no

[Languages]
Name: "vi"; MessagesFile: "Vietnamese.isl"

[Tasks]
; Cập nhật thì để app tự quản, không bật lại khi người dùng đã tắt trong bảng điều khiển.
Name: "autostart"; Description: "Khởi động cùng Windows"; Check: IsNewInstall

[Files]
; Phiên khác còn chạy app thì thay file khi khởi động lại, không tắt app của người khác.
Source: "..\build\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion restartreplace uninsrestartdelete

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "{#AppName}"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\{#AppName}"; ValueType: none; Flags: uninsdeletekey

[Run]
; Cài bằng tài khoản admin khác thì HKCU là của admin: ghi bằng tài khoản gốc.
Filename: "{sys}\reg.exe"; Parameters: "add ""HKCU\Software\Microsoft\Windows\CurrentVersion\Run"" /v {#AppName} /t REG_SZ /d ""\""{app}\{#AppExe}\"" --autostart"" /f"; Flags: runhidden runasoriginaluser; Tasks: autostart; Check: not HasAdminTask
; Đang chạy quyền admin thì mở lại bằng quyền admin, vẫn với tài khoản gốc.
Filename: "{app}\{#AppExe}"; Flags: nowait runasoriginaluser; Check: WasRunning and not WasElevated
Filename: "{app}\{#AppExe}"; Verb: "runas"; Flags: nowait shellexec runasoriginaluser; Check: WasRunning and WasElevated
Filename: "{app}\{#AppExe}"; Description: "Chạy {#AppName}"; Flags: nowait postinstall skipifsilent; Check: not WasRunning

[Code]
var
  Running, Elevated: Boolean;

function GetWindowThreadProcessId(Wnd: HWND; var ProcessId: Cardinal): Cardinal;
  external 'GetWindowThreadProcessId@user32.dll stdcall';

function IsNewInstall(): Boolean;
begin
  Result := WizardForm.PrevAppDir = '';
end;

function WasRunning(): Boolean;
begin
  Result := Running;
end;

function WasElevated(): Boolean;
begin
  Result := Elevated;
end;

{ Cờ có thể còn sót khi task đã bị xóa tay, nên hỏi lại Task Scheduler. }
function HasAdminTask(): Boolean;
var
  rc: Integer;
begin
  Result := RegValueExists(HKCU, 'Software\{#AppName}', 'AdminTask') and
    Exec(ExpandConstant('{sys}\schtasks.exe'), '/Query /TN {#AppName}', '', SW_HIDE, ewWaitUntilTerminated, rc) and
    (rc = 0);
end;

function IsRunning(): Boolean;
begin
  Result := FindWindowByClassName('GotiengvietTray') <> 0;
end;

{ Theo PID của cửa sổ khay: taskkill /IM chạy quyền admin tắt cả app của người dùng khác. }
procedure StopApp();
var
  pid: Cardinal;
  rc: Integer;
  taskkill, args: String;
begin
  if not IsRunning() then Exit;
  pid := 0;
  GetWindowThreadProcessId(FindWindowByClassName('GotiengvietTray'), pid);
  taskkill := ExpandConstant('{sys}\taskkill.exe');
  args := '/PID ' + IntToStr(pid) + ' /F';
  { Tài khoản gốc không tắt được thì app đang chạy quyền admin. }
  if IsUninstaller() then
    Exec(taskkill, args, '', SW_HIDE, ewWaitUntilTerminated, rc)
  else
    ExecAsOriginalUser(taskkill, args, '', SW_HIDE, ewWaitUntilTerminated, rc);
  Sleep(300);
  Elevated := IsRunning();
  if Elevated then
    ShellExec('runas', taskkill, args, '', SW_HIDE, ewWaitUntilTerminated, rc);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Running := IsRunning();
  StopApp();
  Result := '';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  rc: Integer;
  data: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    StopApp();
    if RegValueExists(HKCU, 'Software\{#AppName}', 'AdminTask') then
      ShellExec('runas', ExpandConstant('{sys}\schtasks.exe'), '/Delete /TN {#AppName} /F', '', SW_HIDE, ewWaitUntilTerminated, rc);
  end;
  data := ExpandConstant('{userappdata}\{#AppName}');
  { Gỡ im lặng thì giữ lại: danh sách do người dùng tự nhập. }
  if (CurUninstallStep = usPostUninstall) and DirExists(data) and
    (SuppressibleMsgBox('Xóa cả danh sách gõ tắt và app loại trừ?', mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES) then
    DelTree(data, True, True, True);
end;
