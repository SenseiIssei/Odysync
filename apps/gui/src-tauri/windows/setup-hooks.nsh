; What the setup does beyond Tauri's own steps.
;
; - It waits for a run that is installing updates. Such a run takes minutes,
;   and replacing its program in the middle would leave half an update.
; - Uninstalling removes the scheduled tasks that start this installation.
;   Updating keeps them.
; - It tells Windows how to uninstall without questions.
;
; English has to stay first: a language NSIS meets first is the one it falls
; back to. The numbers are Windows' own for the languages in tauri.conf.json,
; whose names are not defined yet where this file is read.

!include LogicLib.nsh

!macro ODYSYNC_TEXTS LANG WAITING BUSY
  LangString odysyncWaiting ${LANG} "${WAITING}"
  LangString odysyncBusy ${LANG} "${BUSY}"
!macroend
; English
!insertmacro ODYSYNC_TEXTS 1033 \
  "Odysync is working right now. Waiting for it to finish ..." \
  "Odysync is installing updates or is open in a terminal. Wait a moment, then try again."
; German
!insertmacro ODYSYNC_TEXTS 1031 \
  "Odysync arbeitet gerade. Warte, bis es fertig ist ..." \
  "Odysync installiert gerade Updates oder ist in einem Terminal geöffnet. Warte einen Moment und versuche es dann erneut."
; French
!insertmacro ODYSYNC_TEXTS 1036 \
  "Odysync est en train de travailler. Attente de la fin ..." \
  "Odysync installe des mises à jour ou est ouvert dans un terminal. Patientez un instant, puis réessayez."
; Spanish
!insertmacro ODYSYNC_TEXTS 1034 \
  "Odysync está trabajando. Esperando a que termine ..." \
  "Odysync está instalando actualizaciones o está abierto en un terminal. Espere un momento y vuelva a intentarlo."
; Italian
!insertmacro ODYSYNC_TEXTS 1040 \
  "Odysync è al lavoro. In attesa che finisca ..." \
  "Odysync sta installando aggiornamenti o è aperto in un terminale. Attendi un momento, poi riprova."
; PortugueseBR
!insertmacro ODYSYNC_TEXTS 1046 \
  "O Odysync está trabalhando. Aguardando a conclusão ..." \
  "O Odysync está instalando atualizações ou está aberto em um terminal. Aguarde um momento e tente novamente."
; Portuguese
!insertmacro ODYSYNC_TEXTS 2070 \
  "O Odysync está a trabalhar. A aguardar que termine ..." \
  "O Odysync está a instalar atualizações ou está aberto num terminal. Aguarde um momento e tente novamente."
; Dutch
!insertmacro ODYSYNC_TEXTS 1043 \
  "Odysync is bezig. Wachten tot het klaar is ..." \
  "Odysync installeert updates of is geopend in een terminal. Wacht even en probeer het dan opnieuw."
; Danish
!insertmacro ODYSYNC_TEXTS 1030 \
  "Odysync arbejder lige nu. Venter på, at det bliver færdigt ..." \
  "Odysync installerer opdateringer eller er åbent i en terminal. Vent et øjeblik, og prøv igen."
; Swedish
!insertmacro ODYSYNC_TEXTS 1053 \
  "Odysync arbetar just nu. Väntar tills det är klart ..." \
  "Odysync installerar uppdateringar eller är öppet i en terminal. Vänta en stund och försök igen."
; Norwegian
!insertmacro ODYSYNC_TEXTS 1044 \
  "Odysync arbeider akkurat nå. Venter til det er ferdig ..." \
  "Odysync installerer oppdateringer eller er åpent i en terminal. Vent litt, og prøv igjen."
; Finnish
!insertmacro ODYSYNC_TEXTS 1035 \
  "Odysync työskentelee parhaillaan. Odotetaan, että se on valmis ..." \
  "Odysync asentaa päivityksiä tai on auki päätteessä. Odota hetki ja yritä sitten uudelleen."
; Polish
!insertmacro ODYSYNC_TEXTS 1045 \
  "Odysync właśnie pracuje. Czekanie na zakończenie ..." \
  "Odysync instaluje aktualizacje lub jest otwarty w terminalu. Poczekaj chwilę i spróbuj ponownie."
; Czech
!insertmacro ODYSYNC_TEXTS 1029 \
  "Odysync právě pracuje. Čeká se na dokončení ..." \
  "Odysync instaluje aktualizace nebo je otevřený v terminálu. Chvíli počkejte a zkuste to znovu."
; Hungarian
!insertmacro ODYSYNC_TEXTS 1038 \
  "Az Odysync éppen dolgozik. Várakozás a befejezésre ..." \
  "Az Odysync frissítéseket telepít, vagy meg van nyitva egy terminálban. Várjon egy kicsit, majd próbálja újra."
; Romanian
!insertmacro ODYSYNC_TEXTS 1048 \
  "Odysync lucrează acum. Se așteaptă finalizarea ..." \
  "Odysync instalează actualizări sau este deschis într-un terminal. Așteptați puțin, apoi încercați din nou."
; Greek
!insertmacro ODYSYNC_TEXTS 1032 \
  "Το Odysync εργάζεται αυτή τη στιγμή. Αναμονή για ολοκλήρωση ..." \
  "Το Odysync εγκαθιστά ενημερώσεις ή είναι ανοιχτό σε τερματικό. Περιμένετε λίγο και δοκιμάστε ξανά."
; Turkish
!insertmacro ODYSYNC_TEXTS 1055 \
  "Odysync şu anda çalışıyor. Bitmesi bekleniyor ..." \
  "Odysync güncellemeleri yüklüyor veya bir terminalde açık. Biraz bekleyin, sonra yeniden deneyin."
; Russian
!insertmacro ODYSYNC_TEXTS 1049 \
  "Odysync сейчас работает. Ожидание завершения ..." \
  "Odysync устанавливает обновления или открыт в терминале. Подождите немного и повторите попытку."
; Ukrainian
!insertmacro ODYSYNC_TEXTS 1058 \
  "Odysync зараз працює. Очікування завершення ..." \
  "Odysync встановлює оновлення або відкритий у терміналі. Зачекайте трохи та спробуйте ще раз."
; Arabic
!insertmacro ODYSYNC_TEXTS 1025 \
  "يعمل Odysync الآن. جارٍ الانتظار حتى ينتهي ..." \
  "يثبّت Odysync تحديثات أو أنه مفتوح في نافذة طرفية. انتظر لحظة ثم حاول مرة أخرى."
; Hebrew
!insertmacro ODYSYNC_TEXTS 1037 \
  "Odysync עובד כרגע. ממתין לסיום ..." \
  "Odysync מתקין עדכונים או פתוח במסוף. יש להמתין רגע ולנסות שוב."
; Hindi
!insertmacro ODYSYNC_TEXTS 1081 \
  "Odysync अभी काम कर रहा है। पूरा होने की प्रतीक्षा है ..." \
  "Odysync अपडेट इंस्टॉल कर रहा है या किसी टर्मिनल में खुला है। थोड़ा इंतज़ार करें, फिर दोबारा कोशिश करें।"
; Thai
!insertmacro ODYSYNC_TEXTS 1054 \
  "Odysync กำลังทำงานอยู่ กำลังรอให้เสร็จ ..." \
  "Odysync กำลังติดตั้งการอัปเดตหรือเปิดอยู่ในเทอร์มินัล โปรดรอสักครู่ แล้วลองอีกครั้ง"
; Vietnamese
!insertmacro ODYSYNC_TEXTS 1066 \
  "Odysync đang làm việc. Đang chờ hoàn tất ..." \
  "Odysync đang cài đặt bản cập nhật hoặc đang mở trong một cửa sổ dòng lệnh. Vui lòng đợi một lát rồi thử lại."
; Indonesian
!insertmacro ODYSYNC_TEXTS 1057 \
  "Odysync sedang bekerja. Menunggu sampai selesai ..." \
  "Odysync sedang menginstal pembaruan atau terbuka di terminal. Tunggu sebentar, lalu coba lagi."
; Japanese
!insertmacro ODYSYNC_TEXTS 1041 \
  "Odysync が作業中です。完了を待っています ..." \
  "Odysync が更新プログラムをインストール中か、ターミナルで開かれています。しばらく待ってから、もう一度お試しください。"
; Korean
!insertmacro ODYSYNC_TEXTS 1042 \
  "Odysync가 작업 중입니다. 완료될 때까지 기다리는 중 ..." \
  "Odysync가 업데이트를 설치하고 있거나 터미널에서 열려 있습니다. 잠시 기다린 후 다시 시도하세요."
; SimpChinese
!insertmacro ODYSYNC_TEXTS 2052 \
  "Odysync 正在工作，正在等待其完成 ..." \
  "Odysync 正在安装更新或已在终端中打开。请稍候，然后重试。"
; TradChinese
!insertmacro ODYSYNC_TEXTS 1028 \
  "Odysync 正在執行工作，正在等待完成 ..." \
  "Odysync 正在安裝更新，或已在終端機中開啟。請稍候，然後再試一次。"
; Bulgarian
!insertmacro ODYSYNC_TEXTS 1026 \
  "Odysync работи в момента. Изчаква се да приключи ..." \
  "Odysync инсталира актуализации или е отворен в терминал. Изчакайте малко и опитайте отново."
; Croatian
!insertmacro ODYSYNC_TEXTS 1050 \
  "Odysync upravo radi. Čeka se da završi ..." \
  "Odysync instalira ažuriranja ili je otvoren u terminalu. Pričekajte trenutak i pokušajte ponovno."
; Slovak
!insertmacro ODYSYNC_TEXTS 1051 \
  "Odysync práve pracuje. Čaká sa na dokončenie ..." \
  "Odysync inštaluje aktualizácie alebo je otvorený v termináli. Chvíľu počkajte a skúste to znova."
; Slovenian
!insertmacro ODYSYNC_TEXTS 1060 \
  "Odysync trenutno dela. Čakanje, da konča ..." \
  "Odysync namešča posodobitve ali je odprt v terminalu. Počakajte trenutek in poskusite znova."
; Serbian
!insertmacro ODYSYNC_TEXTS 3098 \
  "Odysync управо ради. Чека се да заврши ..." \
  "Odysync инсталира ажурирања или је отворен у терминалу. Сачекајте тренутак и покушајте поново."
; SerbianLatin
!insertmacro ODYSYNC_TEXTS 2074 \
  "Odysync upravo radi. Čeka se da završi ..." \
  "Odysync instalira ažuriranja ili je otvoren u terminalu. Sačekajte trenutak i pokušajte ponovo."
; Lithuanian
!insertmacro ODYSYNC_TEXTS 1063 \
  "„Odysync“ šiuo metu dirba. Laukiama, kol baigs ..." \
  "„Odysync“ diegia naujinimus arba yra atidaryta terminale. Šiek tiek palaukite ir bandykite dar kartą."
; Latvian
!insertmacro ODYSYNC_TEXTS 1062 \
  "Odysync pašlaik strādā. Gaida, līdz tas pabeigs ..." \
  "Odysync instalē atjauninājumus vai ir atvērts terminālī. Mirkli uzgaidiet un mēģiniet vēlreiz."
; Estonian
!insertmacro ODYSYNC_TEXTS 1061 \
  "Odysync töötab praegu. Oodatakse, kuni see lõpetab ..." \
  "Odysync installib värskendusi või on terminalis avatud. Oodake hetk ja proovige uuesti."
; Catalan
!insertmacro ODYSYNC_TEXTS 1027 \
  "L'Odysync està treballant. S'està esperant que acabi ..." \
  "L'Odysync està instal·lant actualitzacions o és obert en un terminal. Espereu un moment i torneu-ho a provar."
; Farsi
!insertmacro ODYSYNC_TEXTS 1065 \
  "Odysync در حال کار است. منتظر پایان کار آن ..." \
  "Odysync در حال نصب به‌روزرسانی است یا در پایانه باز است. کمی صبر کنید و دوباره امتحان کنید."
; Malay
!insertmacro ODYSYNC_TEXTS 1086 \
  "Odysync sedang bekerja. Menunggu sehingga selesai ..." \
  "Odysync sedang memasang kemas kini atau terbuka dalam terminal. Tunggu sebentar dan cuba lagi."

; Seconds. A person is asked after a minute, a silent setup gives up later. Not
; much later: up to 3.8.0 Odysync could start this setup itself, through winget,
; and wait for it.
!ifndef ODYSYNC_WAIT_ASKED
  !define ODYSYNC_WAIT_ASKED 60
!endif
!ifndef ODYSYNC_WAIT_SILENT
  !define ODYSYNC_WAIT_SILENT 120
!endif

; $R9 becomes 1 when FILE is there and cannot be opened. A program that runs
; cannot be opened for writing, and the lock of a run not at all.
!macro ODYSYNC_IN_USE FILE MODE
  ${If} ${FileExists} "${FILE}"
    ClearErrors
    FileOpen $R8 "${FILE}" ${MODE}
    ${If} ${Errors}
      StrCpy $R9 1
    ${Else}
      FileClose $R8
    ${EndIf}
  ${EndIf}
!macroend

!macro ODYSYNC_WAIT_FOR_RUN
  Push $R6
  Push $R7
  Push $R8
  Push $R9
  StrCpy $R6 0
  ReadEnvStr $R7 "ProgramData"
  ${Do}
    StrCpy $R9 0
    !insertmacro ODYSYNC_IN_USE "$INSTDIR\odysync.exe" a
    !insertmacro ODYSYNC_IN_USE "$INSTDIR\odysync-background.exe" a
    !insertmacro ODYSYNC_IN_USE "$R7\Odysync\apply.lock" r
    ${If} $R9 = 0
      ${ExitDo}
    ${EndIf}

    ${If} $R6 = 0
      DetailPrint "$(odysyncWaiting)"
    ${EndIf}

    ${If} ${Silent}
    ${OrIf} $PassiveMode = 1
      ${If} $R6 >= ${ODYSYNC_WAIT_SILENT}
        ; What Windows Installer says when another installation is running.
        SetErrorLevel 1618
        Quit
      ${EndIf}
    ${ElseIf} $R6 >= ${ODYSYNC_WAIT_ASKED}
      ${If} ${Cmd} `MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(odysyncBusy)" IDCANCEL`
        SetErrorLevel 1618
        Quit
      ${EndIf}
      StrCpy $R6 0
    ${EndIf}

    Sleep 1000
    IntOp $R6 $R6 + 1
  ${Loop}
  Pop $R9
  Pop $R8
  Pop $R7
  Pop $R6
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro ODYSYNC_WAIT_FOR_RUN
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Without this, winget starts the uninstaller with its window even when it
  ; was asked to be silent, and says that it is done while the window waits.
  WriteRegStr SHCTX "${UNINSTKEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro ODYSYNC_WAIT_FOR_RUN
  ; A setup that removes the old version first runs this uninstaller where it
  ; lies, without telling it that this is an update. Somebody who uninstalls
  ; runs it from a copy in the temporary directory.
  ${If} $UpdateMode <> 1
  ${AndIf} $EXEDIR != $INSTDIR
  ${AndIf} ${FileExists} "$INSTDIR\odysync-background.exe"
    ExecWait '"$INSTDIR\odysync-background.exe" --remove-tasks'
  ${EndIf}
!macroend
