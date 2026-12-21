; NooXBT kurulum betiği (NSIS 3)
; Derleme: makensis /DVERSION=1.0.0 installer\NooXBT.nsi   (build_setup.bat bunu otomatik yapar)
; Geliştiren: NooXRii · NIGHTCREW

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma

!ifndef VERSION
  !define VERSION "1.1.2"
!endif
!ifndef EXE
  !define EXE "..\target\release\NooXBT.exe"
!endif
!define APP "NooXBT"
!define PUBLISHER "NooXRii · NIGHTCREW"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\NooXBT"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"

Name "${APP}"
Caption "${APP} ${VERSION}"
BrandingText "NooXBT · NooXRii · NIGHTCREW"
OutFile "..\dist\NooXBT-Setup-${VERSION}.exe"
; Kullanıcıya özel kurulum: yönetici izni / UAC gerekmez
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\NooXBT"
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "CompanyName" "NIGHTCREW"
VIAddVersionKey "FileDescription" "NooXBT kurulum"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "© 2026 NooXRii · NIGHTCREW"

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

; /UPDATE: NooXBT'nin otomatik güncelleyicisi tarafından /S ile çağrılır.
Var IsUpdate

!define MUI_ICON "..\res\nooxbt.ico"
!define MUI_UNICON "..\res\nooxbt.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "wizard.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "wizard.bmp"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_RIGHT
!define MUI_HEADERIMAGE_BITMAP "header.bmp"
!define MUI_HEADERIMAGE_UNBITMAP "header.bmp"
!define MUI_ABORTWARNING

!define MUI_WELCOMEPAGE_TITLE "NooXBT ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "$(TxtWelcome)"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\NooXBT.exe"
!define MUI_FINISHPAGE_RUN_TEXT "$(TxtRun)"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; Dil: Windows arayüz dili Türkçe ise Türkçe, değilse İngilizce
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Turkish"

LangString TxtWelcome ${LANG_TURKISH} "Windows 10 ve 11 için sistem tepsisinde çalışan hafif Bluetooth yöneticisi.$\r$\n$\r$\nTarama, eşleşmiş aygıtlar, pil göstergesi ve Bluetooth aç/kapat tek bir küçük panelde.$\r$\n$\r$\nGeliştiren: NooXRii · NIGHTCREW"
LangString TxtWelcome ${LANG_ENGLISH} "A lightweight Bluetooth manager that lives in the Windows 10 and 11 system tray.$\r$\n$\r$\nScanning, paired devices, battery levels and Bluetooth on/off in one small panel.$\r$\n$\r$\nDeveloped by NooXRii · NIGHTCREW"
LangString TxtRun ${LANG_TURKISH} "NooXBT'yi şimdi başlat"
LangString TxtRun ${LANG_ENGLISH} "Start NooXBT now"
LangString TxtRunning ${LANG_TURKISH} "NooXBT şu an çalışıyor. Kuruluma devam etmek için kapatılacak."
LangString TxtRunning ${LANG_ENGLISH} "NooXBT is running. It will be closed to continue the setup."
LangString SecAppName ${LANG_TURKISH} "NooXBT (gerekli)"
LangString SecAppName ${LANG_ENGLISH} "NooXBT (required)"
LangString SecAutoName ${LANG_TURKISH} "Windows ile başlat"
LangString SecAutoName ${LANG_ENGLISH} "Start with Windows"
LangString SecDeskName ${LANG_TURKISH} "Masaüstü kısayolu"
LangString SecDeskName ${LANG_ENGLISH} "Desktop shortcut"
LangString DescApp ${LANG_TURKISH} "NooXBT uygulaması ve Başlat menüsü kısayolu."
LangString DescApp ${LANG_ENGLISH} "The NooXBT app and a Start menu shortcut."
LangString DescAuto ${LANG_TURKISH} "Oturum açılınca NooXBT tepside sessizce başlar. Sonra Ayarlar'dan da değiştirilebilir."
LangString DescAuto ${LANG_ENGLISH} "NooXBT starts quietly in the tray when you sign in. You can change this later in Settings."
LangString DescDesk ${LANG_TURKISH} "Masaüstüne NooXBT kısayolu ekler."
LangString DescDesk ${LANG_ENGLISH} "Adds a NooXBT shortcut to the desktop."

; Çalışan NooXBT varsa kapat (dosya kilitli kalmasın)
!macro CloseApp
  FindWindow $0 "NooXBT.Tepsi"
  ${If} $0 <> 0
    nsExec::Exec 'taskkill /F /IM NooXBT.exe'
    Pop $1
    Sleep 600
  ${EndIf}
!macroend

Function .onInit
  StrCpy $IsUpdate 0
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/UPDATE" $R1
  ${IfNot} ${Errors}
    StrCpy $IsUpdate 1
  ${EndIf}
  ; Sessiz (güncelleme) kurulumda soru sorma
  IfSilent 0 +2
    Return
  FindWindow $0 "NooXBT.Tepsi"
  ${If} $0 <> 0
    MessageBox MB_OKCANCEL|MB_ICONINFORMATION "$(TxtRunning)" IDOK +2
    Abort
  ${EndIf}
FunctionEnd

Section "$(SecAppName)" SecApp
  SectionIn RO
  !insertmacro CloseApp
  SetOutPath "$INSTDIR"
  File "/oname=NooXBT.exe" "${EXE}"
  File "..\res\nooxbt.ico"
  File "..\README.md"
  WriteUninstaller "$INSTDIR\Kaldir.exe"

  CreateShortCut "$SMPROGRAMS\NooXBT.lnk" "$INSTDIR\NooXBT.exe" "" "$INSTDIR\nooxbt.ico" 0

  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\nooxbt.ico"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Kaldir.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Kaldir.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" 900
SectionEnd

Section "$(SecAutoName)" SecAuto
  ; Güncellemede kullanıcının mevcut başlangıç tercihine dokunma
  ${If} $IsUpdate == 1
    Return
  ${EndIf}
  WriteRegStr HKCU "${RUN_KEY}" "NooXBT" '"$INSTDIR\NooXBT.exe" --tray'
SectionEnd

Section /o "$(SecDeskName)" SecDesk
  ${If} $IsUpdate == 1
    Return
  ${EndIf}
  CreateShortCut "$DESKTOP\NooXBT.lnk" "$INSTDIR\NooXBT.exe" "" "$INSTDIR\nooxbt.ico" 0
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecApp} "$(DescApp)"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecAuto} "$(DescAuto)"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesk} "$(DescDesk)"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; Güncelleme bittiğinde NooXBT'yi tepside yeniden aç
Function .onInstSuccess
  ${If} $IsUpdate == 1
    Exec '"$INSTDIR\NooXBT.exe" --updated'
  ${EndIf}
FunctionEnd

Section "Uninstall"
  !insertmacro CloseApp
  ; Yönetici modunda oluşturulan başlangıç görevi (yetki yoksa sessizce atlanır)
  nsExec::Exec 'schtasks /Delete /F /TN NooXBT'
  Pop $1
  DeleteRegValue HKCU "${RUN_KEY}" "NooXBT"
  Delete "$INSTDIR\NooXBT.exe"
  Delete "$INSTDIR\nooxbt.ico"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\Kaldir.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\NooXBT.lnk"
  Delete "$DESKTOP\NooXBT.lnk"
  RMDir /r "$APPDATA\NooXBT"
  DeleteRegKey HKCU "${UNINST_KEY}"
SectionEnd
