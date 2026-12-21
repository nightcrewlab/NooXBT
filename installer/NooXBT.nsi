; NooXBT kurulum betiği (NSIS 3)
; Derleme: makensis /DVERSION=1.0.0 installer\NooXBT.nsi   (build_setup.bat bunu otomatik yapar)
; Geliştiren: NooXRii · NIGHTCREW

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma

!ifndef VERSION
  !define VERSION "1.0.0"
!endif
!ifndef EXE
  !define EXE "..\target\release\NooXBT.exe"
!endif
!define APP "NooXBT"
!define PUBLISHER "NooXRii · NIGHTCREW"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\NooXBT"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"

Name "${APP}"
Caption "${APP} ${VERSION} Kurulumu"
BrandingText "NooXBT · NooXRii · NIGHTCREW"
OutFile "..\dist\NooXBT-Setup-${VERSION}.exe"
; Kullanıcıya özel kurulum: yönetici izni / UAC gerekmez
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\NooXBT"
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1055 "ProductName" "${APP}"
VIAddVersionKey /LANG=1055 "CompanyName" "NIGHTCREW"
VIAddVersionKey /LANG=1055 "FileDescription" "NooXBT kurulum"
VIAddVersionKey /LANG=1055 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1055 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1055 "LegalCopyright" "© 2026 NooXRii · NIGHTCREW"

!include "MUI2.nsh"
!include "LogicLib.nsh"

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
!define MUI_WELCOMEPAGE_TEXT "Windows 10 ve 11 için sistem tepsisinde çalışan hafif Bluetooth yöneticisi.$\r$\n$\r$\nTarama, eşleşmiş aygıtlar, pil göstergesi ve Bluetooth aç/kapat tek bir küçük panelde.$\r$\n$\r$\nGeliştiren: NooXRii · NIGHTCREW"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\NooXBT.exe"
!define MUI_FINISHPAGE_RUN_TEXT "NooXBT'yi şimdi başlat"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "Turkish"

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
  FindWindow $0 "NooXBT.Tepsi"
  ${If} $0 <> 0
    MessageBox MB_OKCANCEL|MB_ICONINFORMATION "NooXBT şu an çalışıyor. Kuruluma devam etmek için kapatılacak." IDOK +2
    Abort
  ${EndIf}
FunctionEnd

Section "NooXBT (gerekli)" SecApp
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

Section "Windows ile başlat" SecAuto
  WriteRegStr HKCU "${RUN_KEY}" "NooXBT" '"$INSTDIR\NooXBT.exe" --tray'
SectionEnd

Section /o "Masaüstü kısayolu" SecDesk
  CreateShortCut "$DESKTOP\NooXBT.lnk" "$INSTDIR\NooXBT.exe" "" "$INSTDIR\nooxbt.ico" 0
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecApp} "NooXBT uygulaması ve Başlat menüsü kısayolu."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecAuto} "Oturum açılınca NooXBT tepside sessizce başlar. Sonra Ayarlar'dan da değiştirilebilir."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesk} "Masaüstüne NooXBT kısayolu ekler."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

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
