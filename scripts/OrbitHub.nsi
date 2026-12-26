Unicode true
RequestExecutionLevel user
ManifestDPIAware true
Name "Orbit Hub"
OutFile "${PACKAGE}"
InstallDir "$LOCALAPPDATA\Programs\OrbitHub"
Icon "..\docs\assets\orbit-hub.ico"
UninstallIcon "..\docs\assets\orbit-hub.ico"
SetCompressor /SOLID lzma
!include LogicLib.nsh
!define ARP "Software\Microsoft\Windows\CurrentVersion\Uninstall\OrbitHub"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"

InstallDirRegKey HKCU "${ARP}" "InstallLocation"
Page directory "" "" CheckDirectory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
LoadLanguageFile "${NSISDIR}\Contrib\Language files\English.nlf"
LoadLanguageFile "${NSISDIR}\Contrib\Language files\SimpChinese.nlf"
LangString busy 1033 "Exit Orbit Hub from the tray before installing or uninstalling."
LangString busy 2052 "请先从托盘退出环聚，再安装或卸载。"
LangString portable 1033 "The installation folder contains a portable copy. Move it first."
LangString portable 2052 "安装目录中有便携版，请先移走便携版。"
LangString taken 1033 "Choose another folder to avoid overwriting existing files."
LangString taken 2052 "该目录存在同名文件，请选择其他目录以免覆盖。"
LangString move 1033 "Upgrade in the existing folder or uninstall first to change folders. Your settings will be kept."
LangString move 2052 "请在原目录升级。更换目录请先卸载旧版，卸载会保留设置。"
LangString denied 1033 "Cannot write to this folder. Choose a writable folder for your account."
LangString denied 2052 "无法写入此目录，请选择当前用户可写的文件夹。"
LangString wrong 1033 "Run the uninstaller from the registered Orbit Hub folder."
LangString wrong 2052 "请从已登记的环聚安装目录运行卸载程序。"

!macro guard
    SetShellVarContext current
    System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\OrbitHub.Instance.1") p.r0 ?e'
    Pop $1
    ${If} $0 = 0
    ${OrIf} $1 = 183
        MessageBox MB_ICONSTOP|MB_OK "$(busy)" /SD IDOK
        SetErrorLevel 1
        Abort
    ${EndIf}
!macroend

!macro guardPortable
    ${If} ${FileExists} "$INSTDIR\portable.txt"
        MessageBox MB_ICONSTOP|MB_OK "$(portable)" /SD IDOK
        Abort
    ${EndIf}
!macroend

Function .onInit
    !insertmacro guard
FunctionEnd
Function un.onInit
    !insertmacro guard
    ReadRegStr $2 HKCU "${ARP}" "InstallLocation"
    ${If} $2 != $INSTDIR
        MessageBox MB_ICONSTOP|MB_OK "$(wrong)" /SD IDOK
        Abort
    ${EndIf}
    !insertmacro guardPortable
FunctionEnd

Function CheckDirectory
    !insertmacro guardPortable
    ReadRegStr $2 HKCU "${ARP}" "InstallLocation"
    ${If} $2 != ""
    ${AndIf} ${FileExists} "$2\OrbitHub.exe"
        ${If} $2 != $INSTDIR
            MessageBox MB_ICONSTOP|MB_OK "$(move)" /SD IDOK
            Abort
        ${EndIf}
    ${ElseIf} ${FileExists} "$INSTDIR\OrbitHub.exe"
    ${OrIf} ${FileExists} "$INSTDIR\Uninstall.exe"
    ${OrIf} ${FileExists} "$INSTDIR\LICENSE"
        MessageBox MB_ICONSTOP|MB_OK "$(taken)" /SD IDOK
        Abort
    ${EndIf}
    ClearErrors
    CreateDirectory "$INSTDIR"
    GetTempFileName $3 "$INSTDIR"
    ${If} ${Errors}
        MessageBox MB_ICONSTOP|MB_OK "$(denied)" /SD IDOK
        Abort
    ${EndIf}
    Delete "$3"
FunctionEnd

Section
    ; Silent installs skip the directory page. Recheck before extracting.
    Call CheckDirectory
    SetOutPath "$INSTDIR"
    File "..\target\x86_64-pc-windows-msvc\release\OrbitHub.exe"
    File "..\LICENSE"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    CreateShortcut "$SMPROGRAMS\Orbit Hub.lnk" "$INSTDIR\OrbitHub.exe" "" "$INSTDIR\OrbitHub.exe" 0
    WriteRegStr HKCU "${ARP}" "DisplayName" "Orbit Hub"
    WriteRegStr HKCU "${ARP}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${ARP}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${ARP}" "DisplayIcon" "$INSTDIR\OrbitHub.exe"
    WriteRegStr HKCU "${ARP}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegDWORD HKCU "${ARP}" "NoModify" 1
    WriteRegDWORD HKCU "${ARP}" "NoRepair" 1
SectionEnd

Section "Uninstall"
    ReadRegStr $2 HKCU "${RUN}" "OrbitHub"
    ${If} $2 == '"$INSTDIR\OrbitHub.exe"'
        DeleteRegValue HKCU "${RUN}" "OrbitHub"
    ${EndIf}
    DeleteRegKey HKCU "${ARP}"
    Delete "$SMPROGRAMS\Orbit Hub.lnk"
    Delete "$INSTDIR\OrbitHub.exe"
    Delete "$INSTDIR\LICENSE"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"
SectionEnd
