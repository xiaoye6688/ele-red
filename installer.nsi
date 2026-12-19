Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"
!searchparse /file "Cargo.toml" 'version = "' APP_VERSION '"'
VIProductVersion "${APP_VERSION}.0"
VIAddVersionKey "ProductName" "ele-red (Rust)"
VIAddVersionKey "FileDescription" "红点准星安装程序"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"
VIAddVersionKey "FileVersion" "${APP_VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2023 小夜"
Name "红点准星"
OutFile "dist\ele-red-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\ele-red-rust"
RequestExecutionLevel user
AllowSkipFiles off
!define MUI_ICON "icon\app.ico"
!define MUI_UNICON "icon\app.ico"
!define REGKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\EleRedRust"
Var PreviousDir
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE CheckDirectory
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

Function .onInit
  ReadRegStr $PreviousDir HKCU "${REGKEY}" "InstallLocation"
  ; 2.0.0 仅在 DisplayIcon 中记录了主程序路径。
  ${If} $PreviousDir == ""
    ReadRegStr $0 HKCU "${REGKEY}" "DisplayIcon"
    ${If} $0 != ""
      ${GetParent} "$0" $PreviousDir
    ${EndIf}
  ${EndIf}
  ${If} $PreviousDir != ""
    StrCpy $INSTDIR $PreviousDir
  ${EndIf}
FunctionEnd

Function CheckDirectory
  ${If} ${FileExists} "$INSTDIR\Uninstall ele-red.exe"
  ${OrIf} ${FileExists} "$INSTDIR\resources\app.asar"
  ${OrIf} ${FileExists} "$INSTDIR\chrome_100_percent.pak"
    MessageBox MB_OK|MB_ICONSTOP "该目录包含 Electron 程序，请选择独立的安装目录。" /SD IDOK
    Abort
  ${EndIf}
  ${If} $PreviousDir != ""
    ${If} $INSTDIR != $PreviousDir
      MessageBox MB_OK|MB_ICONSTOP "请在原目录升级。若要更换目录，请先卸载原来的 Rust 版。" /SD IDOK
      Abort
    ${EndIf}
  ${ElseIf} ${FileExists} "$INSTDIR\ele-red.exe"
  ${OrIf} ${FileExists} "$INSTDIR\Uninstall.exe"
    MessageBox MB_OK|MB_ICONSTOP "该目录存在同名文件，请选择其他目录。" /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

Section
  Call CheckDirectory
  SetOutPath "$INSTDIR"
  File "target\release\ele-red.exe"
  ClearErrors
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  IfErrors 0 +2
    Abort "无法写入卸载程序。"
  CreateShortcut "$SMPROGRAMS\红点准星.lnk" "$INSTDIR\ele-red.exe"
  WriteRegStr HKCU "${REGKEY}" "DisplayName" "红点准星 (Rust)"
  WriteRegStr HKCU "${REGKEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${REGKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${REGKEY}" "DisplayIcon" "$INSTDIR\ele-red.exe"
  WriteRegStr HKCU "${REGKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd

Section "Uninstall"
  ReadRegStr $0 HKCU "${REGKEY}" "InstallLocation"
  ${If} $0 != $INSTDIR
    MessageBox MB_OK|MB_ICONSTOP "此卸载程序与当前安装位置不匹配，请从 Windows 已安装的应用中卸载。" /SD IDOK
    Abort
  ${EndIf}
  ClearErrors
  Delete "$INSTDIR\ele-red.exe"
  ${If} ${Errors}
    MessageBox MB_OK|MB_ICONSTOP "无法删除主程序。请先从托盘退出红点准星，确认目录可写后重试。" /SD IDOK
    Abort
  ${EndIf}
  Delete "$INSTDIR\Uninstall.exe"
  IfErrors 0 +2
    Abort "无法删除卸载程序，请确认目录可写后重试。"
  Delete "$SMPROGRAMS\红点准星.lnk"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${REGKEY}"
SectionEnd
