; WebView2 kurulamazsa kullanıcıyı Microsoft'un sayfasına veya tam pakete yönlendirir.
; Sayfa yalnızca kullanıcı "Evet" derse açılır; sessiz kurulumda soru sorulmaz.
!define WEBVIEW2_CLIENT "Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
!define WEBVIEW2_PAGE "https://developer.microsoft.com/microsoft-edge/webview2/"

Function .onInstFailed
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\${WEBVIEW2_CLIENT}" "pv"
  StrCmp $0 "" 0 bitti
  ReadRegStr $0 HKCU "SOFTWARE\${WEBVIEW2_CLIENT}" "pv"
  StrCmp $0 "" 0 bitti
  StrCpy $1 "WebView2 could not be installed, and Apilet cannot run without it.$\r$\n$\r$\nCheck the internet connection and try again. On a computer without internet access, use the full package whose name ends with $\"offline-setup.exe$\".$\r$\n$\r$\nOpen Microsoft's WebView2 download page?"
  StrCmp $LANGUAGE 1055 0 sor
  StrCpy $1 "WebView2 kurulamadı; Apilet onsuz çalışamaz.$\r$\n$\r$\nİnternet bağlantısını denetleyip yeniden deneyin. İnternetsiz bilgisayarda adı $\"offline-setup.exe$\" ile biten tam paketi kullanın.$\r$\n$\r$\nMicrosoft'un WebView2 indirme sayfası açılsın mı?"
sor:
  MessageBox MB_YESNO|MB_ICONEXCLAMATION "$1" /SD IDNO IDNO bitti
  ExecShell "open" "${WEBVIEW2_PAGE}"
bitti:
FunctionEnd
