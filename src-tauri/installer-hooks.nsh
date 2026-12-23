; What Vesper wrote elsewhere in Windows leaves with it, not when another version takes its place.
; Windows may ask to confirm: never without someone in front of the screen.
; A real uninstall runs from a copy in the temporary folder. Another version's installer, which
; removes this one first, runs it from here (`_?=`): what the games were allowed must stay.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
  ${AndIf} $PassiveMode <> 1
  ${AndIfNot} ${Silent}
  ${AndIf} $EXEDIR != $INSTDIR
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --uninstall'
  ${EndIf}
!macroend
