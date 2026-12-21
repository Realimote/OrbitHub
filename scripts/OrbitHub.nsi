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

Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
LoadLanguageFile "${NSISDIR}\Contrib\Language files\English.nlf"
LoadLanguageFile "${NSISDIR}\Contrib\Language files\SimpChinese.nlf"
LangString busy 1033 "Exit Orbit Hub from the tray before installing or uninstalling."
LangString busy 2052 "请先从托盘退出环聚，再安装或卸载。"
LangString portable 1033 "The installation folder contains a portable copy. Move it first."
LangString portable 2052 "安装目录中有便携版，请先移走便携版。"

!macro guard
    SetShellVarContext current
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\OrbitHub"
    System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\OrbitHub.Instance.1") p.r0 ?e'
    Pop $1
    ${If} $0 = 0
    ${OrIf} $1 = 183
        MessageBox MB_ICONSTOP|MB_OK "$(busy)" /SD IDOK
        SetErrorLevel 1
        Abort
    ${EndIf}
    ${If} ${FileExists} "$INSTDIR\portable.txt"
        MessageBox MB_ICONSTOP|MB_OK "$(portable)" /SD IDOK
        SetErrorLevel 1
        Abort
    ${EndIf}
!macroend

Function .onInit
    !insertmacro guard
FunctionEnd
Function un.onInit
    !insertmacro guard
FunctionEnd

Section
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
