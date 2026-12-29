; GameJetty, current Windows user only. Do not accept custom installation paths.
Unicode true
RequestExecutionLevel user
ManifestDPIAware true
SetCompressor /SOLID zlib
SetOverwrite off
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
!include "WinVer.nsh"

!ifdef TESTID
    !ifndef TESTROOT
        !error "A test build needs its own isolated root"
    !endif
    !define HOME "${TESTROOT}\Local\Programs"
    !define MENU "${TESTROOT}\Start"
    !define LOCK "Local\GameJetty.QA.${TESTID}"
    !define KEY "Software\GameJettyQA-${TESTID}"
!else
    !define HOME "$LOCALAPPDATA\Programs"
    !define MENU "$SMPROGRAMS"
    !define LOCK "Local\GameJetty.Install.x64.v1"
    !define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\GameJetty"
!endif

!define ROOT "${HOME}\GameJetty"
!define OWNER "GameJetty.windows.x64.user.v1"
!define EXIT_TIP "Перед установкой или удалением выберите «GameJetty → Выход» или нажмите Alt+F4 в приложении. Крестик оставляет его в трее."
!define CLOSE_TIP "Полностью закройте GameJetty через меню «Выход» и повторите попытку. Если ошибка повторится, проверьте доступ к файлам установки."
!define FOREIGN "Установка содержит посторонний файл, ссылку или неподтверждённое изменение. Проверьте папку программы и ярлык в меню «Пуск»."
Name "GameJetty"
OutFile "${OUTPUT}"
InstallDir "${ROOT}"
BrandingText "GameJetty  ·  ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1049 "ProductName" "GameJetty"
VIAddVersionKey /LANG=1049 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1049 "FileVersion" "${VERSION}.0"
VIAddVersionKey /LANG=1049 "FileDescription" "Установка GameJetty для Windows"
VIAddVersionKey /LANG=1049 "LegalCopyright" "GameJetty"
!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "Установка GameJetty ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "Программа будет установлена для текущего пользователя. В меню «Пуск» появится ярлык GameJetty.$\r$\n$\r$\n${EXIT_TIP}$\r$\n$\r$\nНастройки, списки игр и коллекции сохранятся."
!define MUI_WELCOMEPAGE_TITLE_3LINES
!define MUI_FINISHPAGE_TITLE "GameJetty установлен"
!define MUI_FINISHPAGE_TEXT "Откройте GameJetty из меню «Пуск».$\r$\n$\r$\nВойти в свой аккаунт можно в приложении Steam. Для загрузки библиотеки перейдите в «Настройки → Аккаунты» в GameJetty."
!define MUI_PAGE_CUSTOMFUNCTION_SHOW ReadyToInstall
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!define MUI_UNCONFIRMPAGE_TEXT_TOP "Закройте GameJetty через меню «Выход» или Alt+F4. Удалится только программа. Игры, коллекции и настройки сохранятся."
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Russian"

Function ReadyToInstall
    GetDlgItem $0 $HWNDPARENT 1
    SendMessage $0 ${WM_SETTEXT} 0 "STR:Установить"
FunctionEnd

; Each target is explicitly named. The menu link is on the same volume as
; its own stage and rollback path, including redirected Start menus.
!macro Each ACTION
    !insertmacro ${ACTION} 1 "$INSTDIR" "GameJetty.exe"
    !insertmacro ${ACTION} 2 "$INSTDIR" "README.md"
    !insertmacro ${ACTION} 3 "$INSTDIR" "PRIVACY.md"
    !insertmacro ${ACTION} 4 "$INSTDIR" "SECURITY.md"
    !insertmacro ${ACTION} 5 "$INSTDIR" "THIRD-PARTY-NOTICES.txt"
    !insertmacro ${ACTION} 6 "$INSTDIR" "Geist-OFL.txt"
    !insertmacro ${ACTION} 7 "$INSTDIR" "OFL.txt"
    !insertmacro ${ACTION} 8 "$INSTDIR" "COPYRIGHT-library.html"
    ; Keep the recorded uninstaller available if shortcut removal fails.
    !insertmacro ${ACTION} 9 "${MENU}" "GameJetty.lnk"
    !insertmacro ${ACTION} 10 "$INSTDIR" "Uninstall.exe"
!macroend

; A same-directory rename preserves the identity recorded by Identify.
; Cache both generations so registration and rollback never have to reopen
; executables or shortcuts that may already be in use.
!macro Receipts i dir name
    Var PreviousId${i}
    Var PendingId${i}
!macroend
!insertmacro Each Receipts

Var Upgrading
Var InspectPath
Var FileId
Var DirectoryHandle
Var RootHandle
Var Completed
Var Staged
Var ReleaseVersion
Var OldVersion

!macro Fail message
    MessageBox MB_OK|MB_ICONSTOP "${message}" /SD IDOK
    SetErrorLevel 1
    Abort
!macroend

!macro Both Prefix
Function ${Prefix}.onInit
    SetShellVarContext current
    SetRegView 64
    ${IfNot} ${RunningX64}
    ${OrIfNot} ${AtLeastWin10}
        !insertmacro Fail "Для GameJetty требуется Windows 10 или новее, 64-разрядная версия."
    ${EndIf}
    !ifdef TESTID
        IfSilent +2 0
            Abort
        ${IfNot} ${FileExists} "${TESTROOT}\qa.marker"
            Abort
        ${EndIf}
    !endif
    ; Always ignore /D and _?= redirects. Uninstallation additionally checks
    ; the original directory of the uninstaller copied to the temp folder.
    !if "${Prefix}" != ""
        ${If} $INSTDIR != "${ROOT}"
            !insertmacro Fail "${FOREIGN}"
        ${EndIf}
    !endif
    ; Keep the mutex handle until process exit, covering every rollback path.
    System::Call 'kernel32::CreateMutexW(p 0, i 0, w "${LOCK}") p.r1 ?e'
    Pop $0
    ${If} $1 = 0
    ${OrIf} $0 = 183
        !insertmacro Fail "Установка или удаление GameJetty уже выполняется. Дождитесь окончания операции."
    ${EndIf}
    StrCpy $INSTDIR "${ROOT}"
FunctionEnd

; Walk outward to the local volume before opening any descendant. Open each
; directory as a reparse point, reject links and deny FILE_SHARE_DELETE for
; the lifetime of the installer. The OS releases ancestor handles at exit.
Function ${Prefix}Pin
    StrLen $0 $InspectPath
    StrCpy $1 $InspectPath 2 1
    ${If} $0 > 190
    ${OrIf} $1 != ":\"
        !insertmacro Fail "${FOREIGN}"
    ${EndIf}
    ${If} $0 > 3
        Push $InspectPath
        ${GetParent} "$InspectPath" $InspectPath
        StrLen $0 $InspectPath
        ${If} $0 = 2
            StrCpy $InspectPath "$InspectPath\"
        ${EndIf}
        Call ${Prefix}Pin
        Pop $InspectPath
    ${Else}
        StrCpy $0 $InspectPath
        System::Call 'kernel32::GetDriveTypeW(w r0) i.r1'
        ${If} $1 != 3
            !insertmacro Fail "Для установки требуется доступ к локальному диску."
        ${EndIf}
    ${EndIf}
    StrCpy $0 $InspectPath
    !if "${Prefix}" == ""
        System::Call 'kernel32::CreateDirectoryW(w r0, p 0) i.r1'
    !endif
    System::Call 'kernel32::CreateFileW(w r0, i 0x80, i 3, p 0, i 3, i 0x02200000, p 0) p.r1'
    ${If} $1 = -1
        !insertmacro Fail "${CLOSE_TIP}"
    ${EndIf}
    System::Call 'kernel32::GetFileAttributesW(w r0) i.r0'
    IntOp $0 $0 & 0x410
    ${If} $0 != 16
        !insertmacro Fail "${FOREIGN}"
    ${EndIf}
    StrCpy $DirectoryHandle $1
FunctionEnd

; Inspect only the final file, never the object behind a link. The receipt
; records volume, file index, size and last-write time. Refuse hard links,
; locked files, directories and reparse points before making any change.
Function ${Prefix}Identify
    ClearErrors
    StrCpy $FileId ""
    StrCpy $0 $InspectPath
    System::Call 'kernel32::CreateFileW(w r0, i 0x40010080, i 1, p 0, i 3, i 0x02200000, p 0) p.r1 ?e'
    Pop $0
    ${If} $1 = -1
        ${If} $0 = 2
            ClearErrors
            Return
        ${EndIf}
        SetErrors
        Return
    ${EndIf}
    System::Alloc 52
    Pop $2
    System::Call 'kernel32::GetFileInformationByHandle(p r1,p r2)i.r3'
    System::Call 'kernel32::CloseHandle(p r1)'
    ${If} $3 = 0
        System::Free $2
        SetErrors
        Return
    ${EndIf}
    System::Call '*$2(i.r0,l,l,i.r3,i.r4,i.r5,i.r6,i.r7,i.r8,i.r9,i.r1)'
    System::Free $2
    IntOp $0 $0 & 0x411
    ${If} $0 != 0
    ${OrIf} $8 != 1
        SetErrors
        Return
    ${EndIf}
    StrCpy $FileId "$5,$9,$1,$6,$7,$4,$3"
    ClearErrors
FunctionEnd
!macroend

!insertmacro Both ""
!insertmacro Both "un."

!macro Check i dir name
    StrCpy $InspectPath "${dir}\${name}"
    Call ${MODE}Identify
    ${If} ${Errors}
        !insertmacro Fail "${CLOSE_TIP}"
    ${EndIf}
    ${If} $FileId != ""
        ReadRegStr $0 HKCU "${KEY}" "File.${name}"
        ${If} $Upgrading != 1
        ${OrIf} $FileId != $0
            !insertmacro Fail "${FOREIGN}"
        ${EndIf}
    ${EndIf}
    !if "${MODE}" == ""
        StrCpy $PreviousId${i} $FileId
        StrCpy $InspectPath "${dir}\.gj-old-${name}"
        Call Identify
        ${If} ${Errors}
        ${OrIf} $FileId != ""
            !insertmacro Fail "${FOREIGN}"
        ${EndIf}
        StrCpy $InspectPath "${dir}\.gj-new-${name}"
        Call Identify
        ${If} ${Errors}
        ${OrIf} $FileId != ""
            !insertmacro Fail "${FOREIGN}"
        ${EndIf}
    !endif
!macroend

!macro Preflight prefix
    !define MODE "${prefix}"
    StrCpy $InspectPath "${MENU}"
    Call ${MODE}Pin
    StrCpy $InspectPath "$INSTDIR"
    Call ${MODE}Pin
    StrCpy $RootHandle $DirectoryHandle
    StrCpy $Upgrading 0
    ReadRegStr $1 HKCU "${KEY}" "Owner"
    ReadRegStr $2 HKCU "${KEY}" "InstallLocation"
    ReadRegStr $OldVersion HKCU "${KEY}" "DisplayVersion"
    ${If} $1 == "${OWNER}"
    ${AndIf} $2 == $INSTDIR
        StrCpy $Upgrading 1
    ${Else}
        !if "${prefix}" == ""
            ClearErrors
            EnumRegValue $3 HKCU "${KEY}" 0
            ${IfNot} ${Errors}
                !insertmacro Fail "${FOREIGN}"
            ${EndIf}
            ClearErrors
            EnumRegKey $3 HKCU "${KEY}" 0
            ${IfNot} ${Errors}
                !insertmacro Fail "${FOREIGN}"
            ${EndIf}
        !else
            !insertmacro Fail "${FOREIGN}"
        !endif
    ${EndIf}
    !insertmacro Each Check
    !undef MODE
    ClearErrors
!macroend

!macro Extract i dir name
    !if ${i} <= 8
        File "/oname=.gj-new-${name}" "${PAYLOAD}\${name}"
    !endif
!macroend

!macro Prepare i dir name
    StrCpy $InspectPath "${dir}\.gj-new-${name}"
    Call Identify
    IfErrors rollback
    StrCmp $FileId "" rollback
    StrCpy $PendingId${i} $FileId
!macroend

!macro Backup i dir name
    ${If} ${FileExists} "${dir}\${name}"
        Rename "${dir}\${name}" "${dir}\.gj-old-${name}"
        IfErrors rollback
    ${EndIf}
    StrCpy $Staged ${i}
!macroend

!macro Commit i dir name
    Rename "${dir}\.gj-new-${name}" "${dir}\${name}"
    IfErrors rollback
    StrCpy $Completed ${i}
!macroend

!macro Restore i dir name
    ${If} $Completed >= ${i}
        Delete "${dir}\${name}"
    ${EndIf}
    ${If} $Staged >= ${i}
    ${AndIf} ${FileExists} "${dir}\.gj-old-${name}"
        Rename "${dir}\.gj-old-${name}" "${dir}\${name}"
    ${EndIf}
    Delete "${dir}\.gj-new-${name}"
!macroend

!macro DiscardBackup i dir name
    Delete "${dir}\.gj-old-${name}"
!macroend

!macro Record i dir name
    WriteRegStr HKCU "${KEY}" "File.${name}" "$PendingId${i}"
!macroend

!macro RestoreReceipt i dir name
    StrCpy $PendingId${i} $PreviousId${i}
!macroend

!macro Forget i dir name
    DeleteRegValue HKCU "${KEY}" "File.${name}"
!macroend

!macro Remove i dir name
    Delete "${dir}\${name}"
    IfErrors removal_failed
!macroend

!macro ClearRegistration
    !insertmacro Each Forget
    DeleteRegValue HKCU "${KEY}" "NoRepair"
    DeleteRegValue HKCU "${KEY}" "NoModify"
    DeleteRegValue HKCU "${KEY}" "UninstallString"
    DeleteRegValue HKCU "${KEY}" "DisplayIcon"
    DeleteRegValue HKCU "${KEY}" "DisplayVersion"
    DeleteRegValue HKCU "${KEY}" "InstallLocation"
    DeleteRegValue HKCU "${KEY}" "DisplayName"
    DeleteRegValue HKCU "${KEY}" "Owner"
    DeleteRegKey /ifempty HKCU "${KEY}"
!macroend

Function Register
    ClearErrors
    WriteRegStr HKCU "${KEY}" "Owner" "${OWNER}"
    WriteRegStr HKCU "${KEY}" "DisplayName" "GameJetty"
    WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${KEY}" "DisplayVersion" "$ReleaseVersion"
    WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\GameJetty.exe,0"
    WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegDWORD HKCU "${KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
    !insertmacro Each Record
FunctionEnd

Section "GameJetty"
    !insertmacro Preflight ""
    StrCpy $Staged 0
    StrCpy $Completed 0
    SetOutPath "$INSTDIR"
    !insertmacro Each Extract
    WriteUninstaller "$INSTDIR\.gj-new-Uninstall.exe"
    CreateShortcut "${MENU}\.gj-new-GameJetty.lnk" "$INSTDIR\GameJetty.exe" "" "$INSTDIR\GameJetty.exe" 0 SW_SHOWNORMAL "" "GameJetty"
    IfErrors rollback
    ; Validate the entire staged set before replacing a single installed file.
    !insertmacro Each Prepare
    !insertmacro Each Backup
    !insertmacro Each Commit
    StrCpy $ReleaseVersion "${VERSION}"
    Call Register
    IfErrors rollback
    !insertmacro Each DiscardBackup
    Goto success
rollback:
    !insertmacro Each Restore
    ${If} $Completed = 10
        ${If} $Upgrading = 1
            !insertmacro Each RestoreReceipt
            StrCpy $ReleaseVersion $OldVersion
            Call Register
        ${Else}
            !insertmacro ClearRegistration
        ${EndIf}
    ${EndIf}
    !insertmacro Fail "${CLOSE_TIP}"
success:
SectionEnd

Section "Uninstall"
    !insertmacro Preflight "un."
    !insertmacro Each Remove
    !insertmacro ClearRegistration
    System::Call 'kernel32::CloseHandle(p $RootHandle)'
    SetOutPath "${HOME}"
    ; Never recurse. User-supplied files and GameJetty's data folder remain.
    RMDir "$INSTDIR"
    Goto removed
removal_failed:
    !insertmacro Fail "${CLOSE_TIP}"
removed:
SectionEnd
