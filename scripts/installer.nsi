!include "MUI2.nsh"

Name "VitelGlobal Desktop"
OutFile "..\dist\VitelGlobal-1.0.0-setup-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\VitelGlobal"
InstallDirRegKey HKCU "Software\VitelGlobal" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ICON "..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\src-tauri\icons\icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\VitelGlobal.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Launch VitelGlobal Desktop"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

!macro KillRunningApp
  nsExec::ExecToStack 'taskkill /F /IM VitelGlobal.exe /T'
  Pop $0
  Pop $1
  nsExec::ExecToStack 'taskkill /F /IM VitelGlobal-portable-x64.exe /T'
  Pop $0
  Pop $1
  Sleep 800
!macroend

Function .onInit
  !insertmacro KillRunningApp
FunctionEnd

Function un.onInit
  !insertmacro KillRunningApp
FunctionEnd

Section "VitelGlobal Desktop" SecMain
  !insertmacro KillRunningApp

  SetOutPath "$INSTDIR"

  File "/oname=VitelGlobal.exe" "..\dist\VitelGlobal-portable-x64.exe"
  File "..\dist\WebView2Loader.dll"

  WriteRegStr HKCU "Software\VitelGlobal" "InstallDir" "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Start Menu & Desktop shortcuts
  CreateShortcut "$SMPROGRAMS\VitelGlobal.lnk" "$INSTDIR\VitelGlobal.exe"
  CreateShortcut "$DESKTOP\VitelGlobal.lnk" "$INSTDIR\VitelGlobal.exe"

  ; Register AppUserModelId for Windows 10/11 Toast Notifications
  WriteRegStr HKCU "Software\Classes\AppUserModelId\com.vitelglobal.desktop" "DisplayName" "VitelGlobal Desktop"
  WriteRegStr HKCU "Software\Classes\AppUserModelId\com.vitelglobal.desktop" "IconUri" "$INSTDIR\VitelGlobal.exe"

  ; vitelglobal:// deep-link protocol registration
  WriteRegStr HKCU "Software\Classes\vitelglobal" "" "URL:VitelGlobal Protocol"
  WriteRegStr HKCU "Software\Classes\vitelglobal" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\vitelglobal\DefaultIcon" "" "$INSTDIR\VitelGlobal.exe,0"
  WriteRegStr HKCU "Software\Classes\vitelglobal\shell\open\command" "" '"$INSTDIR\VitelGlobal.exe" "%1"'

  ; Add/Remove Programs entry
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VitelGlobal" "DisplayName" "VitelGlobal Desktop"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VitelGlobal" "DisplayVersion" "1.0.0"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VitelGlobal" "Publisher" "VitelGlobal"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VitelGlobal" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VitelGlobal" "DisplayIcon" "$INSTDIR\VitelGlobal.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VitelGlobal" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VitelGlobal" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VitelGlobal" "NoRepair" 1
SectionEnd

Section "Uninstall"
  !insertmacro KillRunningApp

  Delete "$SMPROGRAMS\VitelGlobal.lnk"
  Delete "$SMPROGRAMS\VitelGlobal Desktop.lnk"
  Delete "$DESKTOP\VitelGlobal.lnk"
  Delete "$DESKTOP\VitelGlobal Desktop.lnk"

  Delete "$INSTDIR\VitelGlobal.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir /r "$INSTDIR"

  ; Remove autostart entries if enabled
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "VitelGlobal"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "VitelGlobal Desktop"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "com.vitelglobal.desktop"

  ; Remove protocol, AUMID, and uninstall registry keys
  DeleteRegKey HKCU "Software\Classes\vitelglobal"
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\com.vitelglobal.desktop"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VitelGlobal"
  DeleteRegKey HKCU "Software\VitelGlobal"

  ; Remove WebView2 user data, cache, and logs for a completely clean uninstall
  RMDir /r "$LOCALAPPDATA\com.vitelglobal.desktop"
  RMDir /r "$APPDATA\com.vitelglobal.desktop"
SectionEnd
