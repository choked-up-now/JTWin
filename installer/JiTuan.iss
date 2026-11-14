#define MyAppName "汲湍 (JiTuan)"
#define MyAppVersion "0.13.0"
#define MyAppPublisher "choked-up-now"
#define MyAppURL "https://atomgit.com/choked-up-now/JTWin"

[Setup]
AppId={{D3C9F88A-7F1B-4C1A-9B2A-8A2C5F6D7E8B}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
DefaultDirName={autopf}\JiTuan
DefaultGroupName={#MyAppName}
AllowNoIcons=yes
OutputDir=Output
OutputBaseFilename=JiTuan_v{#MyAppVersion}_Setup
Compression=lzma
SolidCompression=yes
WizardStyle=polar
PrivilegesRequired=admin
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "chinesesimplified"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"

[Tasks]
Name: "desktopicon"; Description: "创建桌面快捷方式"; GroupDescription: "附加图标:"
Name: "internal_editor"; Description: "使用汲湍内置的 JSON 编辑器 (推荐)"; GroupDescription: "镜像规则编辑器偏好:"; Flags: checkedonce

[Components]
; 核心是必须安装的（因为无论是 GUI 还是 CLI 都需要主程序调度）
Name: "core"; Description: "汲湍 Headless 核心 (必需)"; Types: full; Flags: fixed
Name: "gui"; Description: "图形界面 (GUI 插件, 极度轻量)"; Types: full
Name: "cli"; Description: "命令行版本 (CLI, 将自动加入系统 PATH)"; Types: full
Name: "p2p"; Description: "P2P 种子/磁力链下载插件 (体积小且强悍)"; Types: full

[Files]
Source: "JiTuan_Release\jituan.exe"; DestDir: "{app}"; Components: core
Source: "JiTuan_Release\jituan-gui.exe"; DestDir: "{app}"; Components: gui
Source: "JiTuan_Release\jituan-cli.exe"; DestDir: "{app}"; Components: cli
Source: "JiTuan_Release\jituan-p2p.exe"; DestDir: "{app}"; Components: p2p
Source: "JiTuan_Release\LICENSE"; DestDir: "{app}"; Components: core or gui or cli or p2p
Source: "JiTuan_Release\NOTICE"; DestDir: "{app}"; Components: core or gui or cli or p2p

[Icons]
; 只有同时安装了核心和 GUI 时，才创建快捷方式
Name: "{group}\汲湍"; Filename: "{app}\jituan.exe"; Components: core and gui
Name: "{group}\卸载 汲湍"; Filename: "{uninstallexe}"
Name: "{autodesktop}\汲湍"; Filename: "{app}\jituan.exe"; Tasks: desktopicon; Components: core and gui

[Run]
; 只有同时安装了核心和 GUI 时，才在安装完成后自动运行
Filename: "{app}\jituan.exe"; Description: "立即运行 汲湍"; Flags: nowait postinstall skipifsilent; Components: core and gui

[Code]
function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if CurPageID = wpSelectComponents then
  begin
    // 检查是否一个组件都没选（虽然 core 是 fixed 必选，但以防万一）
    if (not WizardIsComponentSelected('core')) and (not WizardIsComponentSelected('gui')) and (not WizardIsComponentSelected('cli')) and (not WizardIsComponentSelected('p2p')) then
    begin
      MsgBox('必须至少安装一个组件（核心、界面、CLI 或 P2P）！', mbError, MB_OK);
      Result := False;
    end;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  OldPath: string;
  NewPath: string;
  AppDataDir: string;
  FlagFile: string;
begin
  if CurStep = ssPostInstall then
  begin
    if WizardIsComponentSelected('cli') then
    begin
      if RegQueryStringValue(HKLM, 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment', 'Path', OldPath) then
      begin
        if Pos(ExpandConstant('{app}'), OldPath) = 0 then
        begin
          NewPath := OldPath + ';' + ExpandConstant('{app}');
          RegWriteExpandStringValue(HKLM, 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment', 'Path', NewPath);
        end;
      end;
    end;

    AppDataDir := ExpandConstant('{userappdata}\JiTuan');
    if not DirExists(AppDataDir) then
      ForceDirectories(AppDataDir);
      
    FlagFile := AppDataDir + '\use_internal_editor.flag';
    
    if WizardIsTaskSelected('internal_editor') then
    begin
      SaveStringToFile(FlagFile, '1', False);
    end
    else
    begin
      if FileExists(FlagFile) then
        DeleteFile(FlagFile);
    end;
  end;
end;