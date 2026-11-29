; Copyright (C) 2026 choked-up-now
; SPDX-License-Identifier: AGPL-3.0-only

Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "nsProcess.nsh"
!include "EnvVarUpdate.nsh"
!include "Sections.nsh"

!define APP_NAME "汲湍 (JiTuan)"
!define APP_VERSION "0.20.5"
!define PUBLISHER "choked-up-now"
!define APP_URL "https://atomgit.com/choked-up-now/JTWin"
!define APP_EXE "jituan.exe"

Name "${APP_NAME}"
OutFile "Output\JiTuan_v${APP_VERSION}_Setup.exe"
InstallDir "$PROGRAMFILES\JiTuan"
InstallDirRegKey HKLM "Software\JiTuan" "InstallDir"
RequestExecutionLevel admin
SetCompressor /SOLID lzma
SetCompressorDictSize 8

!define MUI_ICON "${NSISDIR}\Contrib\Graphics\Icons\modern-install.ico"
!define MUI_UNICON "${NSISDIR}\Contrib\Graphics\Icons\modern-uninstall.ico"
!define MUI_ABORTWARNING

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "JiTuan_Release\LICENSE"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

LangString DESC_SecCore ${LANG_SIMPCHINESE} "汲湍的调度核心，所有功能都依赖它。"
LangString DESC_SecCore ${LANG_ENGLISH} "Headless core of JiTuan. All features depend on it."

LangString DESC_SecGUI ${LANG_SIMPCHINESE} "轻量级图形界面，通过 IPC 与核心通信。"
LangString DESC_SecGUI ${LANG_ENGLISH} "Lightweight GUI plugin communicating with the core via IPC."

LangString DESC_SecCLI ${LANG_SIMPCHINESE} "命令行版本，会自动加入系统 PATH。"
LangString DESC_SecCLI ${LANG_ENGLISH} "Command-line version. Automatically added to system PATH."

LangString DESC_SecHTTP ${LANG_SIMPCHINESE} "独立进程的 HTTP 引擎，用于高速分片下载与断点续传。"
LangString DESC_SecHTTP ${LANG_ENGLISH} "Standalone HTTP engine for high-speed segmented downloading."

LangString DESC_SecP2P ${LANG_SIMPCHINESE} "独立进程的 P2P 引擎，用于下载磁力链和种子。"
LangString DESC_SecP2P ${LANG_ENGLISH} "Standalone P2P engine for downloading magnet links and torrents."

LangString DESC_SecFTP ${LANG_SIMPCHINESE} "独立进程的 FTP 引擎，用于下载 FTP/FTPS 资源。"
LangString DESC_SecFTP ${LANG_ENGLISH} "Standalone FTP engine for downloading FTP/FTPS files."

LangString DESC_SecHash ${LANG_SIMPCHINESE} "文件哈希校验引擎（调用系统原生 certutil）。"
LangString DESC_SecHash ${LANG_ENGLISH} "Hash verification engine (uses native certutil)."

LangString DESC_SecShortcuts ${LANG_SIMPCHINESE} "创建桌面和开始菜单快捷方式。"
LangString DESC_SecShortcuts ${LANG_ENGLISH} "Create desktop and start menu shortcuts."

LangString MSG_Running ${LANG_SIMPCHINESE} "汲湍 正在运行。$\r$\n点击确定关闭它并继续。"
LangString MSG_Running ${LANG_ENGLISH} "JiTuan is currently running.$\r$\nClick OK to close it and continue."

LangString MSG_RunApp ${LANG_SIMPCHINESE} "立即运行 汲湍"
LangString MSG_RunApp ${LANG_ENGLISH} "Launch JiTuan"

!macro CheckAppRunning
  ${nsProcess::FindProcess} "${APP_EXE}" $R0
  ${If} $R0 == 0
    ${If} ${Silent}
      DetailPrint "Silent mode: Force closing running JiTuan..."
      ${nsProcess::KillProcess} "${APP_EXE}" $R0
      ${nsProcess::KillProcess} "jituan-gui.exe" $R0
      ${nsProcess::KillProcess} "jituan-http.exe" $R0
      ${nsProcess::KillProcess} "jituan-p2p.exe" $R0
      ${nsProcess::KillProcess} "jituan-ftp.exe" $R0
      ${nsProcess::KillProcess} "jituan-hash.exe" $R0
      Sleep 2000
    ${Else}
      MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "$(MSG_Running)" /SD IDCANCEL IDOK doStopProcess
      Abort
      doStopProcess:
      ${nsProcess::KillProcess} "${APP_EXE}" $R0
      ${nsProcess::KillProcess} "jituan-gui.exe" $R0
      ${nsProcess::KillProcess} "jituan-http.exe" $R0
      ${nsProcess::KillProcess} "jituan-p2p.exe" $R0
      ${nsProcess::KillProcess} "jituan-ftp.exe" $R0
      ${nsProcess::KillProcess} "jituan-hash.exe" $R0
      Sleep 2000
    ${EndIf}
  ${EndIf}
  ${nsProcess::Unload}
!macroend

Function .onInit
  !insertmacro MUI_LANGDLL_DISPLAY
  !insertmacro CheckAppRunning
FunctionEnd

Function un.onInit
  !insertmacro MUI_UNGETLANGUAGE
  !insertmacro CheckAppRunning
FunctionEnd

Section "JiTuan Core (Required) / 汲湍 Headless 核心 (必需)" SecCore
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "JiTuan_Release\jituan.exe"
  File "JiTuan_Release\LICENSE"
  File "JiTuan_Release\NOTICE"
  WriteRegStr HKLM "Software\JiTuan" "InstallDir" "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninst.exe"
SectionEnd

Section "GUI Plugin / 图形界面插件" SecGUI
  SetOutPath "$INSTDIR"
  File "JiTuan_Release\jituan-gui.exe"
SectionEnd

Section "CLI Tool / 命令行版本" SecCLI
  SetOutPath "$INSTDIR"
  File "JiTuan_Release\jituan-cli.exe"
  ${EnvVarUpdate} $0 "PATH" "A" "HKLM" "$INSTDIR"
SectionEnd

Section "HTTP Engine / HTTP 下载引擎" SecHTTP
  SetOutPath "$INSTDIR"
  File "JiTuan_Release\jituan-http.exe"
SectionEnd

Section "P2P Engine / P2P 下载引擎" SecP2P
  SetOutPath "$INSTDIR"
  File "JiTuan_Release\jituan-p2p.exe"
SectionEnd

Section "FTP Engine / FTP 下载引擎" SecFTP
  SetOutPath "$INSTDIR"
  File "JiTuan_Release\jituan-ftp.exe"
SectionEnd

Section "Hash Engine / 哈希校验引擎" SecHash
  SetOutPath "$INSTDIR"
  File "JiTuan_Release\jituan-hash.exe"
SectionEnd

Section "Shortcuts / 快捷方式" SecShortcuts
  ${If} ${SectionIsSelected} ${SecGUI}
    CreateDirectory "$SMPROGRAMS\JiTuan"
    CreateShortCut "$SMPROGRAMS\JiTuan\JiTuan.lnk" "$INSTDIR\${APP_EXE}"
    CreateShortCut "$DESKTOP\JiTuan.lnk" "$INSTDIR\${APP_EXE}"
  ${EndIf}
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} $(DESC_SecCore)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecGUI} $(DESC_SecGUI)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCLI} $(DESC_SecCLI)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecHTTP} $(DESC_SecHTTP)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecP2P} $(DESC_SecP2P)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecFTP} $(DESC_SecFTP)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecHash} $(DESC_SecHash)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecShortcuts} $(DESC_SecShortcuts)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  ${nsProcess::KillProcess} "${APP_EXE}" $R0
  ${nsProcess::KillProcess} "jituan-gui.exe" $R0
  ${nsProcess::KillProcess} "jituan-http.exe" $R0
  ${nsProcess::KillProcess} "jituan-p2p.exe" $R0
  ${nsProcess::KillProcess} "jituan-ftp.exe" $R0
  ${nsProcess::KillProcess} "jituan-hash.exe" $R0
  Sleep 1500
  ${nsProcess::Unload}

  Delete "$INSTDIR\jituan.exe"
  Delete "$INSTDIR\jituan-gui.exe"
  Delete "$INSTDIR\jituan-cli.exe"
  Delete "$INSTDIR\jituan-http.exe"
  Delete "$INSTDIR\jituan-p2p.exe"
  Delete "$INSTDIR\jituan-ftp.exe"
  Delete "$INSTDIR\jituan-hash.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\NOTICE"
  Delete "$INSTDIR\uninst.exe"
  RMDir "$INSTDIR"

  Delete "$SMPROGRAMS\JiTuan\JiTuan.lnk"
  RMDir "$SMPROGRAMS\JiTuan"
  Delete "$DESKTOP\JiTuan.lnk"

  ${un.EnvVarUpdate} $0 "PATH" "R" "HKLM" "$INSTDIR"
  DeleteRegKey HKLM "Software\JiTuan"
SectionEnd