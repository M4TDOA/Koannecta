Unicode true
!include MUI2.nsh
!define UN "Software\Microsoft\Windows\CurrentVersion\Uninstall\Koannecta"
Name "Koannecta"
BrandingText "Koannecta by M4TDOA"
OutFile "..\dist\Koannecta-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Koannecta"
RequestExecutionLevel user
SetCompressor /SOLID lzma
VIProductVersion "${VER}.0"
VIFileVersion "${VER}.0"
VIAddVersionKey "ProductName" "Koannecta"
VIAddVersionKey "ProductVersion" "${VER}"
VIAddVersionKey "FileVersion" "${VER}"
VIAddVersionKey "FileDescription" "Koannecta Setup"
VIAddVersionKey "CompanyName" "M4TDOA"
VIAddVersionKey "LegalCopyright" "M4TDOA, MIT license"
VIAddVersionKey "Comments" "https://github.com/M4TDOA/Koannecta"
!define MUI_ICON "..\icons\icon.ico"
!define MUI_UNICON "..\icons\icon.ico"
!define MUI_INSTFILESPAGE_FINISHHEADER_TEXT "Koannecta is installed"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Koannecta.exe"
!define MUI_PAGE_HEADER_TEXT "Before you install"
!define MUI_PAGE_HEADER_SUBTEXT "What Koannecta does on this computer, and what it connects to"
!define MUI_LICENSEPAGE_TEXT_TOP " "
!define MUI_LICENSEPAGE_TEXT_BOTTOM "Select Next to continue."
!define MUI_LICENSEPAGE_BUTTON "&Next >"
!insertmacro MUI_PAGE_LICENSE "about.txt"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
Section
  nsExec::Exec 'taskkill /F /IM Koannecta.exe'
  Pop $0
  Sleep 300
  SetOutPath $INSTDIR
  File "..\dist\Koannecta\Koannecta.exe"
  File "..\dist\Koannecta\WebView2Loader.dll"
  File "..\dist\Koannecta\Licenses.txt"
  File "..\dist\Koannecta\LICENSE"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Koannecta.lnk" "$INSTDIR\Koannecta.exe"
  WriteRegStr HKCU "${UN}" "DisplayName" "Koannecta"
  WriteRegStr HKCU "${UN}" "Publisher" "M4TDOA"
  WriteRegStr HKCU "${UN}" "DisplayVersion" "${VER}"
  WriteRegStr HKCU "${UN}" "DisplayIcon" "$INSTDIR\Koannecta.exe"
  WriteRegStr HKCU "${UN}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UN}" "NoModify" 1
  WriteRegDWORD HKCU "${UN}" "NoRepair" 1
SectionEnd
Section Uninstall
  nsExec::Exec 'taskkill /F /IM Koannecta.exe'
  Pop $0
  Sleep 300
  Delete "$INSTDIR\Koannecta.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\Licenses.txt"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  ; The lighting engine Koannecta downloaded. Settings and profiles stay, in case of a reinstall.
  RMDir /r "$APPDATA\ca.m4tdoa.koannecta\OpenRGB"
  Delete "$SMPROGRAMS\Koannecta.lnk"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Koannecta"
  DeleteRegKey HKCU "${UN}"
SectionEnd
