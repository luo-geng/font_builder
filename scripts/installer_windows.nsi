Unicode true

; 编码铁律：UTF-8 with BOM（配 Unicode true），否则 NSIS 按本地代码页读中文路径/字符串乱码。
; 其他坑位：SetRegView 64 只能写在 Section/Function 内（放全局会直接报错），卸载段同样要写；
; File /oname=xxx 必须带等号；打包脚本经 /DBIN_FILE=绝对路径 传入二进制（下方 !ifndef 默认值仅本地单跑兜底）。
!include "MUI2.nsh"

!define APP_NAME "手写字体工坊"
!define INSTALL_DIR_NAME "HandwritingFontStudio"
!define APP_EXE "handwriting-font-studio.exe"
!ifndef REPO_ROOT
  !define REPO_ROOT "${__DIR__}\.."
!endif
!define REPO_DIR "${REPO_ROOT}"
!ifndef BIN_FILE
  !define BIN_FILE "${REPO_DIR}\target\release\${APP_EXE}"
!endif
!define REPO_URL "https://github.com/luo-geng/font_builder"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\HandwritingFontStudio"

!ifndef VERSION
  !define VERSION "0.1.0"
!endif
!ifndef OUTFILE
  !define OUTFILE "${REPO_DIR}\dist\handwriting-font-studio-windows-x86_64-setup.exe"
!endif

Name "${APP_NAME}"
OutFile "${OUTFILE}"
InstallDir "$PROGRAMFILES64\${INSTALL_DIR_NAME}"
RequestExecutionLevel admin
ShowInstDetails show

!define MUI_ICON "${REPO_DIR}\assets\icon.ico"
!define MUI_UNICON "${REPO_DIR}\assets\icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_WELCOME
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH

!insertmacro MUI_LANGUAGE "SimpChinese"

Section "主程序" SecMain
  ; 为所有用户安装：快捷方式与开始菜单写到公共位置（所有 Windows 账户可见）
  SetShellVarContext all
  SetRegView 64
  SetOutPath "$INSTDIR"
  File /oname=${APP_EXE} "${BIN_FILE}"
  File "${REPO_DIR}\LICENSE"
  File "${REPO_DIR}\README.md"
  File "${REPO_DIR}\assets\icon.ico"

  SetOutPath "$INSTDIR\LICENSES"
  File "${REPO_DIR}\LICENSES\*"

  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateDirectory "$SMPROGRAMS\手写字体工坊"
  CreateShortcut "$SMPROGRAMS\手写字体工坊\手写字体工坊.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\icon.ico" 0
  CreateShortcut "$DESKTOP\手写字体工坊.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\icon.ico" 0

  WriteRegStr HKLM "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINST_KEY}" "Publisher" "骆庚"
  WriteRegStr HKLM "${UNINST_KEY}" "URLInfoAbout" "${REPO_URL}"
  WriteRegStr HKLM "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\icon.ico"
  WriteRegStr HKLM "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  SetShellVarContext all
  SetRegView 64
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\icon.ico"
  RMDir /r "$INSTDIR\LICENSES"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$DESKTOP\手写字体工坊.lnk"
  Delete "$SMPROGRAMS\手写字体工坊\手写字体工坊.lnk"
  RMDir "$SMPROGRAMS\手写字体工坊"

  DeleteRegKey HKLM "${UNINST_KEY}"
SectionEnd
