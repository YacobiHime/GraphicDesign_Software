; インストーラー。管理者の許可なしで、使う人のフォルダに入れる。
;   makensis -INPUTCHARSET UTF8 -DVERSION=0.11.0 -DEXE=…/gd-app.exe -DOUT=…/setup.exe installer/setup.nsi

Unicode true
; Wineで試す時だけ、64ビット版で作る
!ifdef TARGET
  Target ${TARGET}
!endif
SetCompressor /SOLID lzma
ManifestDPIAware true
ManifestSupportedOS all
RequestExecutionLevel user

!include MUI2.nsh
!include FileFunc.nsh
!include LogicLib.nsh

!define NAME "グラフィックソフト（仮）"
!define FILE "GraphicSoft.exe"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\GraphicSoft"
!define CLASSES "Software\Classes"
; 作品ファイルと、開くだけの絵の、登録上の名前
!define WORK "GraphicSoft.Work"
!define PICTURE "GraphicSoft.Picture"

Name "${NAME}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\GraphicSoft"
InstallDirRegKey HKCU "${UNKEY}" "InstallLocation"
BrandingText "${NAME} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1041 "ProductName" "${NAME}"
VIAddVersionKey /LANG=1041 "FileDescription" "${NAME}のインストール"
VIAddVersionKey /LANG=1041 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1041 "LegalCopyright" ""

!define MUI_ICON "..\crates\gd-app\icon\app.ico"
!define MUI_UNICON "..\crates\gd-app\icon\app.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "side.bmp"
!define MUI_WELCOMEPAGE_TITLE "${NAME}を入れます"
!define MUI_WELCOMEPAGE_TEXT "「インストール」を押すと、このPCの今の使用者のために入れます。管理者の許可は要りません。$\r$\n$\r$\n・作品ファイル（.gda）を、ダブルクリックで開けるようになります。$\r$\n・PSDやPNGの絵は、右クリックの「プログラムから開く」に加わります。いつものソフトは変わりません。$\r$\n$\r$\n前の版が入っている時は、新しい版に置き換えます。設定と作品はそのまま残ります。"
!define MUI_FINISHPAGE_TITLE "入れ終わりました"
!define MUI_FINISHPAGE_TEXT "スタートメニューの「${NAME}」から、いつでも始められます。"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${FILE}"
!define MUI_FINISHPAGE_RUN_TEXT "今すぐ始める"
; 「説明を読む」の欄を、デスクトップのアイコンに使う
!define MUI_FINISHPAGE_SHOWREADME ""
!define MUI_FINISHPAGE_SHOWREADME_TEXT "デスクトップにアイコンを置く"
!define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION Desktop
!define MUI_UNCONFIRMPAGE_TEXT_TOP "${NAME}を取り除きます。作品と書き出した絵、設定と自動の控えは消しません。"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Japanese"
SetFont /LANG=${LANG_JAPANESE} "Meiryo UI" 9

; 使っている最中のソフトは置き換えられないので、閉じるのを待つ
!macro WaitClosed un
Function ${un}WaitClosed
  ${Do}
    ${IfNot} ${FileExists} "$INSTDIR\${FILE}"
      Return
    ${EndIf}
    ClearErrors
    FileOpen $0 "$INSTDIR\${FILE}" a
    ${IfNot} ${Errors}
      FileClose $0
      Return
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${NAME}が動いています。作品を保存して閉じてから、「再試行」を押してください。" /SD IDCANCEL IDRETRY retry
    SetErrorLevel 2
    Quit
    retry:
  ${Loop}
FunctionEnd
!macroend
!insertmacro WaitClosed ""
!insertmacro WaitClosed "un."

; アイコンや関連付けが変わったことを、エクスプローラーに知らせる
!macro Tell
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro OpenWith EXT
  WriteRegStr HKCU "${CLASSES}\.${EXT}\OpenWithProgids" "${PICTURE}" ""
  WriteRegStr HKCU "${CLASSES}\Applications\${FILE}\SupportedTypes" ".${EXT}" ""
!macroend
!macro ForgetOpenWith EXT
  DeleteRegValue HKCU "${CLASSES}\.${EXT}\OpenWithProgids" "${PICTURE}"
  DeleteRegKey /ifempty HKCU "${CLASSES}\.${EXT}\OpenWithProgids"
  DeleteRegKey /ifempty HKCU "${CLASSES}\.${EXT}"
!macroend

Function Desktop
  CreateShortcut "$DESKTOP\${NAME}.lnk" "$INSTDIR\${FILE}"
FunctionEnd

Section
  Call WaitClosed
  SetOutPath "$INSTDIR"
  ClearErrors
  File "/oname=${FILE}" "${EXE}"
  ${If} ${Errors}
    MessageBox MB_OK|MB_ICONSTOP "「$INSTDIR」に書き込めませんでした。" /SD IDOK
    SetErrorLevel 2
    Quit
  ${EndIf}
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${FILE}"

  WriteRegStr HKCU "${CLASSES}\.gda" "" "${WORK}"
  WriteRegStr HKCU "${CLASSES}\.gda\OpenWithProgids" "${WORK}" ""
  WriteRegStr HKCU "${CLASSES}\${WORK}" "" "${NAME}の作品"
  WriteRegStr HKCU "${CLASSES}\${WORK}\DefaultIcon" "" '"$INSTDIR\${FILE}",-2'
  WriteRegStr HKCU "${CLASSES}\${WORK}\shell\open\command" "" '"$INSTDIR\${FILE}" "%1"'
  WriteRegStr HKCU "${CLASSES}\${PICTURE}" "" "画像"
  WriteRegStr HKCU "${CLASSES}\${PICTURE}\shell\open" "FriendlyAppName" "${NAME}"
  WriteRegStr HKCU "${CLASSES}\${PICTURE}\shell\open\command" "" '"$INSTDIR\${FILE}" "%1"'
  WriteRegStr HKCU "${CLASSES}\Applications\${FILE}" "FriendlyAppName" "${NAME}"
  WriteRegStr HKCU "${CLASSES}\Applications\${FILE}\shell\open\command" "" '"$INSTDIR\${FILE}" "%1"'
  WriteRegStr HKCU "${CLASSES}\Applications\${FILE}\SupportedTypes" ".gda" ""
  !insertmacro OpenWith psd
  !insertmacro OpenWith png
  !insertmacro OpenWith jpg
  !insertmacro OpenWith jpeg
  !insertmacro OpenWith webp
  !insertmacro OpenWith bmp

  WriteRegStr HKCU "${UNKEY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" '"$INSTDIR\${FILE}",0'
  WriteRegStr HKCU "${UNKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNKEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${UNKEY}" "EstimatedSize" $0
  !insertmacro Tell
SectionEnd

Section "Uninstall"
  Call un.WaitClosed
  Delete "$INSTDIR\${FILE}"
  Delete "$INSTDIR\uninstall.exe"
  ; 自分で入れた物だけを消す。ほかの物が入っていれば、フォルダは残る
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  Delete "$DESKTOP\${NAME}.lnk"

  ReadRegStr $0 HKCU "${CLASSES}\.gda" ""
  ${If} $0 == "${WORK}"
    DeleteRegValue HKCU "${CLASSES}\.gda" ""
  ${EndIf}
  DeleteRegValue HKCU "${CLASSES}\.gda\OpenWithProgids" "${WORK}"
  DeleteRegKey /ifempty HKCU "${CLASSES}\.gda\OpenWithProgids"
  DeleteRegKey /ifempty HKCU "${CLASSES}\.gda"
  DeleteRegKey HKCU "${CLASSES}\${WORK}"
  DeleteRegKey HKCU "${CLASSES}\${PICTURE}"
  DeleteRegKey HKCU "${CLASSES}\Applications\${FILE}"
  !insertmacro ForgetOpenWith psd
  !insertmacro ForgetOpenWith png
  !insertmacro ForgetOpenWith jpg
  !insertmacro ForgetOpenWith jpeg
  !insertmacro ForgetOpenWith webp
  !insertmacro ForgetOpenWith bmp
  DeleteRegKey HKCU "${UNKEY}"
  !insertmacro Tell
SectionEnd
