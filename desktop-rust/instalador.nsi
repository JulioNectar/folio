; O instalador do Windows: só para quem o usa (não pede administrador). Desinstalar não apaga o acervo.
Unicode true
Name "Folio"
OutFile "${DESTINO}"
InstallDir "$LOCALAPPDATA\Programs\Folio"
RequestExecutionLevel user
SetCompressor /SOLID lzma
Icon "..\desktop\folio.ico"
UninstallIcon "..\desktop\folio.ico"
!define CHAVE "Software\Microsoft\Windows\CurrentVersion\Uninstall\Folio"

Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Section
  ; a versão de antes sai inteira (a pasta é só do programa)
  IfFileExists "$INSTDIR\Folio.exe" 0 nova
    ClearErrors
    Delete "$INSTDIR\Folio.exe"
    IfErrors 0 +3
      MessageBox MB_OK|MB_ICONEXCLAMATION "Close Folio and try again.$\r$\nFeche o Folio e tente de novo." /SD IDOK
      Abort
    RMDir /r "$INSTDIR"
  nova:
  SetOutPath "$INSTDIR"
  File /r "${ORIGEM}\*.*"
  WriteUninstaller "$INSTDIR\Uninstall Folio.exe"
  CreateShortcut "$SMPROGRAMS\Folio.lnk" "$INSTDIR\Folio.exe"
  CreateShortcut "$DESKTOP\Folio.lnk" "$INSTDIR\Folio.exe"
  WriteRegStr HKCU "${CHAVE}" "DisplayName" "Folio"
  WriteRegStr HKCU "${CHAVE}" "DisplayVersion" "${VERSAO}"
  WriteRegStr HKCU "${CHAVE}" "DisplayIcon" "$INSTDIR\Folio.exe"
  WriteRegStr HKCU "${CHAVE}" "UninstallString" '"$INSTDIR\Uninstall Folio.exe"'
  WriteRegDWORD HKCU "${CHAVE}" "NoModify" 1
  WriteRegDWORD HKCU "${CHAVE}" "NoRepair" 1
SectionEnd

; A janela é a do próprio Windows (WebView2): já vem no 11 e no 10 atualizado. Se faltar, a Microsoft a dá de graça.
!define WEBVIEW "Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
Function .onInstSuccess
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\${WEBVIEW}" "pv"
  StrCmp $0 "" 0 tem
  ReadRegStr $0 HKLM "SOFTWARE\${WEBVIEW}" "pv"
  StrCmp $0 "" 0 tem
  ReadRegStr $0 HKCU "Software\${WEBVIEW}" "pv"
  StrCmp $0 "" 0 tem
    MessageBox MB_YESNO|MB_ICONINFORMATION "Folio needs Microsoft Edge WebView2, which this computer does not have. Download it from Microsoft now?$\r$\nO Folio precisa do Microsoft Edge WebView2, que este computador não tem. Baixar agora da Microsoft?" /SD IDNO IDNO fim
    ExecShell "open" "https://go.microsoft.com/fwlink/p/?LinkId=2124703"
    Goto fim
  tem:
  IfSilent +2
    Exec '"$INSTDIR\Folio.exe"'
  fim:
FunctionEnd

Section Uninstall
  IfFileExists "$INSTDIR\Folio.exe" 0 +2
    RMDir /r "$INSTDIR"
  Delete "$SMPROGRAMS\Folio.lnk"
  Delete "$DESKTOP\Folio.lnk"
  DeleteRegKey HKCU "${CHAVE}"
SectionEnd
