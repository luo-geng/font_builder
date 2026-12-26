Unicode true

!include "MUI2.nsh"

!define APP_NAME "手写字体工坊"
!define APP_EXE "handwriting-font-studio.exe"
!define REPO_DIR "${__DIR__}\.."
!define REPO_URL "https://github.com/luo-geng/font_builder"

!ifndef VERSION
  !define VERSION "0.1.0"
!endif
!ifndef OUTFILE
  !define OUTFILE "${REPO_DIR}\dist\handwriting-font-studio-windows-x86_64-setup.exe"
!endif

Name "${APP_NAME}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\Handwriting Font Studio"
RequestExecutionLevel user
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
  SetOutPath "$INSTDIR"
  File "${REPO_DIR}\target\release\${APP_EXE}"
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

  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\HandwritingFontStudio" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\HandwritingFontStudio" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\HandwritingFontStudio" "Publisher" "骆庚"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\HandwritingFontStudio" "URLInfoAbout" "${REPO_URL}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\HandwritingFontStudio" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\HandwritingFontStudio" "DisplayIcon" "$INSTDIR\icon.ico"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\HandwritingFontStudio" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\HandwritingFontStudio" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\HandwritingFontStudio" "NoRepair" 1
SectionEnd

Section "Uninstall"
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

  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\HandwritingFontStudio"
SectionEnd
