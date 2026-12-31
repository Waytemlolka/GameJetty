; GameJetty, current Windows user only. Do not accept custom installation paths.
Unicode true
RequestExecutionLevel user
ManifestDPIAware true
; Extract the wizard resources and the application independently. Avoid
; creating a temporary backing file for a solid application archive.
SetCompressor zlib
SetOverwrite off
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
!include "WinVer.nsh"
!include "WordFunc.nsh"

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
Name "GameJetty"
OutFile "${OUTPUT}"
InstallDir "${ROOT}"
BrandingText "GameJetty  ·  ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1033 "ProductName" "GameJetty"
VIAddVersionKey /LANG=1033 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "FileVersion" "${VERSION}.0"
VIAddVersionKey /LANG=1033 "FileDescription" "GameJetty Setup for Windows"
VIAddVersionKey /LANG=1033 "LegalCopyright" "Copyright (c) 2026 Waytemlolka"
VIAddVersionKey /LANG=1049 "ProductName" "GameJetty"
VIAddVersionKey /LANG=1049 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1049 "FileVersion" "${VERSION}.0"
VIAddVersionKey /LANG=1049 "FileDescription" "Установка GameJetty для Windows"
VIAddVersionKey /LANG=1049 "LegalCopyright" "Copyright (c) 2026 Waytemlolka"
!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "$(WelcomeTitle)"
!define MUI_WELCOMEPAGE_TEXT "$(WelcomeText)"
!define MUI_WELCOMEPAGE_TITLE_3LINES
!define MUI_FINISHPAGE_TITLE "$(FinishTitle)"
!define MUI_FINISHPAGE_TEXT "$(FinishText)"
!define MUI_FINISHPAGE_TEXT_LARGE
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION LaunchGameJetty
!define MUI_FINISHPAGE_RUN_TEXT "$(LaunchText)"
!define MUI_PAGE_CUSTOMFUNCTION_SHOW ReadyToInstall
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipOnUpdate
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipOnUpdate
!insertmacro MUI_PAGE_FINISH
!define MUI_UNCONFIRMPAGE_TEXT_TOP "$(UninstallText)"
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
; NSIS selects the Windows UI language and falls back to the first language.
; No language prompt or registry entry is needed, including on uninstall.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Russian"

LangString WelcomeTitle ${LANG_ENGLISH} "Install GameJetty ${VERSION}"
LangString WelcomeTitle ${LANG_RUSSIAN} "Установка GameJetty ${VERSION}"
LangString WelcomeText ${LANG_ENGLISH} "Setup will install GameJetty for your Windows account and add a shortcut to the Start menu.$\r$\n$\r$\nBefore installing, choose GameJetty → Quit or press Alt+F4 in the app. The close button may leave it running in the system tray.$\r$\n$\r$\nYour settings, game lists and collections will be preserved."
LangString WelcomeText ${LANG_RUSSIAN} "Программа будет установлена для текущего пользователя. В меню «Пуск» появится ярлык GameJetty.$\r$\n$\r$\nПеред установкой выберите «GameJetty → Выход» или нажмите Alt+F4 в приложении. Крестик может оставить его в трее.$\r$\n$\r$\nНастройки, списки игр и коллекции сохранятся."
LangString FinishTitle ${LANG_ENGLISH} "GameJetty is installed"
LangString FinishTitle ${LANG_RUSSIAN} "GameJetty установлен"
LangString FinishText ${LANG_ENGLISH} "Open GameJetty now or later from the Start menu. You can connect your Steam libraries when you first open the app."
LangString FinishText ${LANG_RUSSIAN} "Откройте GameJetty сейчас или позже из меню «Пуск». При первом запуске можно подключить библиотеки Steam."
LangString LaunchText ${LANG_ENGLISH} "Launch GameJetty"
LangString LaunchText ${LANG_RUSSIAN} "Запустить GameJetty"
LangString LaunchFailed ${LANG_ENGLISH} "GameJetty is installed, but Windows could not open it. Try opening GameJetty from the Start menu."
LangString LaunchFailed ${LANG_RUSSIAN} "GameJetty установлен, но Windows не удалось открыть приложение. Попробуйте запустить GameJetty из меню «Пуск»."
LangString UninstallText ${LANG_ENGLISH} "Choose GameJetty → Quit or press Alt+F4 to close the app. Uninstalling GameJetty will keep your games, collections and settings."
LangString UninstallText ${LANG_RUSSIAN} "Закройте GameJetty через меню «Выход» или Alt+F4. Удалится только программа. Игры, коллекции и настройки сохранятся."
LangString CloseTip ${LANG_ENGLISH} "Choose GameJetty → Quit to close the app and try again. If the error persists, check your access to the installation files."
LangString CloseTip ${LANG_RUSSIAN} "Полностью закройте GameJetty через меню «Выход» и повторите попытку. Если ошибка повторится, проверьте доступ к файлам установки."
LangString ForeignFile ${LANG_ENGLISH} "Setup found an unexpected file, link or unverified change. Check the installation folder and the Start menu shortcut."
LangString ForeignFile ${LANG_RUSSIAN} "Установка содержит посторонний файл, ссылку или неподтверждённое изменение. Проверьте папку программы и ярлык в меню «Пуск»."
LangString UnsupportedSystem ${LANG_ENGLISH} "GameJetty requires 64-bit Windows 10 or later."
LangString UnsupportedSystem ${LANG_RUSSIAN} "Для GameJetty требуется Windows 10 или новее, 64-разрядная версия."
LangString SetupBusy ${LANG_ENGLISH} "GameJetty is already being installed or uninstalled. Wait for it to finish."
LangString SetupBusy ${LANG_RUSSIAN} "Установка или удаление GameJetty уже выполняется. Дождитесь окончания операции."
LangString LocalDriveRequired ${LANG_ENGLISH} "Setup needs access to a local drive."
LangString LocalDriveRequired ${LANG_RUSSIAN} "Для установки требуется доступ к локальному диску."

Function ReadyToInstall
    GetDlgItem $0 $HWNDPARENT 1
    SendMessage $0 ${WM_SETTEXT} 0 "STR:$(^InstallBtn)"
    BringToFront
FunctionEnd

; Each target is explicitly named. The menu link is on the same volume as
; its own stage and rollback path, including redirected Start menus.
!macro Payload ACTION
    !insertmacro ${ACTION} 1 "$INSTDIR" "GameJetty.exe"
    !insertmacro ${ACTION} 2 "$INSTDIR" "README.md"
    !insertmacro ${ACTION} 3 "$INSTDIR" "PRIVACY.md"
    !insertmacro ${ACTION} 4 "$INSTDIR" "SECURITY.md"
    !insertmacro ${ACTION} 5 "$INSTDIR" "THIRD-PARTY-NOTICES.txt"
    !insertmacro ${ACTION} 6 "$INSTDIR" "Geist-OFL.txt"
    !insertmacro ${ACTION} 7 "$INSTDIR" "OFL.txt"
    !insertmacro ${ACTION} 8 "$INSTDIR" "COPYRIGHT-library.html"
    !insertmacro ${ACTION} 9 "$INSTDIR" "README.ru.md"
    !insertmacro ${ACTION} 10 "$INSTDIR" "LICENSE"
!macroend

!macro Each OP
    !insertmacro Payload ${OP}
    ; Keep the recorded uninstaller available if shortcut removal fails.
    !insertmacro ${OP} 11 "${MENU}" "GameJetty.lnk"
    !insertmacro ${OP} 12 "$INSTDIR" "Uninstall.exe"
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
Var Registering
Var InspectPath
Var FileId
Var DirectoryHandle
Var RootHandle
Var Completed
Var Staged
Var ReleaseVersion
Var OldVersion
Var LaunchHandle
Var UpdateFrom

!macro Fail message
    MessageBox MB_OK|MB_ICONSTOP "${message}" /SD IDOK
    SetErrorLevel 1
    Abort
!macroend

; A user-approved update skips the two wizard prompts, while leaving
; Windows security prompts and setup errors visible. Never terminate the app.
Function SkipOnUpdate
    StrCmp $UpdateFrom "" +2
        Abort
FunctionEnd

Function WaitForApp
    ${GetParameters} $0
    ClearErrors
    ${GetOptions} "$0" "/GJUPDATE=" $UpdateFrom
    ${If} ${Errors}
        StrCpy $UpdateFrom ""
        ClearErrors
        Return
    ${EndIf}
    ${GetOptions} "$0" "/GJPID=" $2
    IntOp $3 $2 + 0
    ${If} $UpdateFrom == ""
    ${OrIf} $3 <= 0
    ${OrIf} $3 != $2
        !insertmacro Fail "$(CloseTip)"
    ${EndIf}
    ; SYNCHRONIZE only. ERROR_INVALID_PARAMETER means the caller already exited.
    System::Call 'kernel32::OpenProcess(i 0x100000,i 0,i r2) p.r1 ?e'
    Pop $0
    ${If} $1 = 0
        ${If} $0 != 87
            !insertmacro Fail "$(CloseTip)"
        ${EndIf}
    ${Else}
        System::Call 'kernel32::WaitForSingleObject(p r1,i 30000) i.r0'
        System::Call 'kernel32::CloseHandle(p r1)'
        ${If} $0 != 0
            !insertmacro Fail "$(CloseTip)"
        ${EndIf}
    ${EndIf}
    SetAutoClose true
FunctionEnd

!macro Both Prefix
Function ${Prefix}.onInit
    SetShellVarContext current
    SetRegView 64
    ${IfNot} ${RunningX64}
    ${OrIfNot} ${AtLeastWin10}
        !insertmacro Fail "$(UnsupportedSystem)"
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
            !insertmacro Fail "$(ForeignFile)"
        ${EndIf}
    !endif
    ; Keep the mutex handle until process exit, covering every rollback path.
    System::Call 'kernel32::CreateMutexW(p 0, i 0, w "${LOCK}") p.r1 ?e'
    Pop $0
    ${If} $1 = 0
    ${OrIf} $0 = 183
        !insertmacro Fail "$(SetupBusy)"
    ${EndIf}
    StrCpy $INSTDIR "${ROOT}"
    !if "${Prefix}" == ""
        Call WaitForApp
    !endif
FunctionEnd

; Walk outward to the local volume before opening any descendant. Open each
; directory as a reparse point, reject links and deny FILE_SHARE_DELETE for
; the lifetime of the installer. The OS releases ancestor handles at exit.
Function ${Prefix}Pin
    StrLen $0 $InspectPath
    StrCpy $1 $InspectPath 2 1
    ${If} $0 > 190
    ${OrIf} $1 != ":\"
        !insertmacro Fail "$(ForeignFile)"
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
            !insertmacro Fail "$(LocalDriveRequired)"
        ${EndIf}
    ${EndIf}
    StrCpy $0 $InspectPath
    !if "${Prefix}" == ""
        System::Call 'kernel32::CreateDirectoryW(w r0, p 0) i.r1'
    !endif
    System::Call 'kernel32::CreateFileW(w r0, i 0x80, i 3, p 0, i 3, i 0x02200000, p 0) p.r1'
    ${If} $1 = -1
        !insertmacro Fail "$(CloseTip)"
    ${EndIf}
    System::Call 'kernel32::GetFileAttributesW(w r0) i.r0'
    IntOp $0 $0 & 0x410
    ${If} $0 != 16
        !insertmacro Fail "$(ForeignFile)"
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
    StrCpy $R1 $1
    Call ${Prefix}ReadIdentity
    System::Call 'kernel32::CloseHandle(p R1)'
    ${If} $FileId == ""
        SetErrors
        Return
    ${EndIf}
    ClearErrors
FunctionEnd

; Inspect an already open handle ($1). Leave lifetime control to the caller
; so a successful launch check can deny replacement through ExecShell.
Function ${Prefix}ReadIdentity
    StrCpy $FileId ""
    System::Alloc 52
    Pop $2
    StrCmp $2 0 done
    System::Call 'kernel32::GetFileInformationByHandle(p r1,p r2)i.r3'
    ${If} $3 = 0
        System::Free $2
        Return
    ${EndIf}
    System::Call '*$2(i.r0,l,l,i.r3,i.r4,i.r5,i.r6,i.r7,i.r8,i.r9,i.r1)'
    System::Free $2
    IntOp $0 $0 & 0x411
    ${If} $0 != 0
    ${OrIf} $8 != 1
        Return
    ${EndIf}
    StrCpy $FileId "$5,$9,$1,$6,$7,$4,$3"
done:
FunctionEnd
!macroend

!insertmacro Both ""
!insertmacro Both "un."

; The user may leave the Finish page open. Recheck the staged EXE's
; identity under a read-only sharing lock before handing it to Windows.
Function PinLaunch
    StrCpy $0 "$INSTDIR\GameJetty.exe"
    System::Call 'kernel32::CreateFileW(w r0, i 0x80000000, i 1, p 0, i 3, i 0x00200000, p 0) p.r1'
    StrCpy $LaunchHandle $1
    StrCmp $1 -1 done
    Call ReadIdentity
    ${If} $FileId == ""
    ${OrIf} $FileId != $PendingId1
        System::Call 'kernel32::CloseHandle(p $LaunchHandle)'
        StrCpy $LaunchHandle -1
    ${EndIf}
done:
FunctionEnd

Function LaunchGameJetty
    !ifdef TESTID
        ; Only the explicitly enabled fixture can start an isolated test copy.
        IfFileExists "${TESTROOT}\qa.launch" +2
            Return
    !endif
    Call PinLaunch
    ${If} $LaunchHandle = -1
        MessageBox MB_OK|MB_ICONSTOP "$(ForeignFile)"
        Return
    ${EndIf}
    ClearErrors
    SetOutPath "$INSTDIR"
    IfErrors failed
    !ifdef TESTID
        Exec '"$INSTDIR\GameJetty.exe" --inspect-library'
    !else
        ExecShell open "$INSTDIR\GameJetty.exe" "" SW_SHOWNORMAL
    !endif
    IfErrors failed
    Goto close
failed:
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(LaunchFailed)"
close:
    System::Call 'kernel32::CloseHandle(p $LaunchHandle)'
FunctionEnd

!macro Check i dir name
    StrCpy $InspectPath "${dir}\${name}"
    Call ${MODE}Identify
    ${If} ${Errors}
        !insertmacro Fail "$(CloseTip)"
    ${EndIf}
    ReadRegStr $0 HKCU "${KEY}" "File.${name}"
    ${If} $FileId != ""
        ${If} $Upgrading != 1
        ${OrIf} $FileId != $0
            !insertmacro Fail "$(ForeignFile)"
        ${EndIf}
    ${EndIf}
    !if "${MODE}" == ""
        StrCpy $PreviousId${i} $0
        StrCpy $InspectPath "${dir}\.gj-old-${name}"
        Call Identify
        ${If} ${Errors}
        ${OrIf} $FileId != ""
            !insertmacro Fail "$(ForeignFile)"
        ${EndIf}
        StrCpy $InspectPath "${dir}\.gj-new-${name}"
        Call Identify
        ${If} ${Errors}
        ${OrIf} $FileId != ""
            !insertmacro Fail "$(ForeignFile)"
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
                !insertmacro Fail "$(ForeignFile)"
            ${EndIf}
            ClearErrors
            EnumRegKey $3 HKCU "${KEY}" 0
            ${IfNot} ${Errors}
                !insertmacro Fail "$(ForeignFile)"
            ${EndIf}
        !else
            !insertmacro Fail "$(ForeignFile)"
        !endif
    ${EndIf}
    !insertmacro Each Check
    !undef MODE
    ClearErrors
!macroend

!macro Extract i dir name
    File "/oname=.gj-new-${name}" "${PAYLOAD}\${name}"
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
    ${If} $PendingId${i} == ""
        ; This file did not belong to the prior version being restored.
        DeleteRegValue HKCU "${KEY}" "File.${name}"
    ${Else}
        WriteRegStr HKCU "${KEY}" "File.${name}" "$PendingId${i}"
    ${EndIf}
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
    ${If} $UpdateFrom != ""
        ${VersionCompare} "${VERSION}" "$OldVersion" $0
        ${If} $Upgrading != 1
        ${OrIf} $OldVersion != $UpdateFrom
        ${OrIf} $0 != 1
        ${OrIf} $PreviousId1 == ""
        ${OrIfNot} ${FileExists} "$INSTDIR\GameJetty.exe"
            !insertmacro Fail "$(ForeignFile)"
        ${EndIf}
        ClearErrors
    ${EndIf}
    StrCpy $Staged 0
    StrCpy $Completed 0
    StrCpy $Registering 0
    SetOutPath "$INSTDIR"
    !insertmacro Payload Extract
    WriteUninstaller "$INSTDIR\.gj-new-Uninstall.exe"
    CreateShortcut "${MENU}\.gj-new-GameJetty.lnk" "$INSTDIR\GameJetty.exe" "" "$INSTDIR\GameJetty.exe" 0 SW_SHOWNORMAL "" "GameJetty"
    IfErrors rollback
    ; Validate the entire staged set before replacing a single installed file.
    !insertmacro Each Prepare
    !insertmacro Each Backup
    !insertmacro Each Commit
    StrCpy $ReleaseVersion "${VERSION}"
    StrCpy $Registering 1
    Call Register
    !ifdef TESTID
        ; Simulate a failure after registration only inside the isolated QA build.
        IfFileExists "${TESTROOT}\fail-after-register" rollback
        IfErrors rollback
        ; Validate both paths of the interactive guard in a silent fixture.
        ${If} ${FileExists} "${TESTROOT}\simulate-changed-launch-target"
            StrCpy $PendingId1 "changed"
        ${EndIf}
        Call PinLaunch
        StrCmp $LaunchHandle -1 rollback
        System::Call 'kernel32::CloseHandle(p $LaunchHandle)'
    !endif
    IfErrors rollback
    !insertmacro Each DiscardBackup
    Goto success
rollback:
    !insertmacro Each Restore
    ${If} $Registering = 1
        ${If} $Upgrading = 1
            !insertmacro Each RestoreReceipt
            StrCpy $ReleaseVersion $OldVersion
            Call Register
        ${Else}
            !insertmacro ClearRegistration
        ${EndIf}
    ${EndIf}
    !insertmacro Fail "$(CloseTip)"
success:
    ${If} $UpdateFrom != ""
        Call LaunchGameJetty
    ${EndIf}
SectionEnd

Section "Uninstall"
    !insertmacro Preflight "un."
    !insertmacro Each Remove
    !ifndef TESTID
        ; The uninstall receipt only covers this exact installation.
        ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "GameJetty"
        ${If} $0 == '"$INSTDIR\GameJetty.exe" --login'
        ${OrIf} $0 == '"$INSTDIR\GameJetty.exe" --login-tray'
            DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "GameJetty"
        ${EndIf}
    !endif
    !insertmacro ClearRegistration
    System::Call 'kernel32::CloseHandle(p $RootHandle)'
    SetOutPath "${HOME}"
    ; Never recurse. User-supplied files and GameJetty's data folder remain.
    RMDir "$INSTDIR"
    Goto removed
removal_failed:
    !insertmacro Fail "$(CloseTip)"
removed:
SectionEnd
