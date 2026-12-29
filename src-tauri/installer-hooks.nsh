; Only in installers that bring VB-CABLE (tauri.cable.conf.json).
; deckstudio-desktop --vb-cable=installed ends with 0 when VB-CABLE is there, else with 1.
; deckstudio-desktop --vb-cable=install checks the package and runs its setup; 0 when it worked.

!macro NSIS_HOOK_POSTINSTALL
  ${IfNot} ${Silent}
  ${AndIf} $PassiveMode <> 1
  ${AndIf} $UpdateMode <> 1
    ; Newer versions are installed the same way, so a "no" is remembered.
    ReadRegDWORD $1 HKCU "${MANUPRODUCTKEY}" "VbCableDeclined"
    nsExec::Exec '"$INSTDIR\${MAINBINARYNAME}.exe" --vb-cable=installed'
    Pop $0
    ${If} $0 == "1"
    ${AndIf} $1 <> 1
      ; VB-Audio asks for the origin and "donationware" to be shown.
      MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Do you want to use a phone as a microphone?$\r$\n$\r$\nThat needs VB-CABLE, a virtual audio cable, which this computer does not have. VB-CABLE is a separate program by VB-Audio (www.vb-cable.com) and comes with DeckStudio unchanged. VB-CABLE is a donationware, all participations are welcome.$\r$\n$\r$\nInstall VB-CABLE now? Windows will ask for administrator rights, and the computer has to be restarted afterwards. If you hear nothing then, choose your speakers again in the sound settings of Windows.$\r$\n$\r$\nInstalling it means that you accept the license of VB-Audio, vb-cable\readme.txt in the folder of DeckStudio. Everything else in DeckStudio works without it." IDYES cable_wanted
      WriteRegDWORD HKCU "${MANUPRODUCTKEY}" "VbCableDeclined" 1
      Goto cable_done
      cable_wanted:
      DetailPrint "VB-CABLE by VB-Audio (www.vb-cable.com)"
      ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --vb-cable=install' $0
      ${If} $0 == "0"
        ; The last page then offers the restart.
        SetRebootFlag true
      ${Else}
        MessageBox MB_OK|MB_ICONINFORMATION "VB-CABLE was not installed. DeckStudio is installed and works.$\r$\n$\r$\nTo try again, install the Microphone in DeckStudio under Phones and choose Install VB-CABLE there."
      ${EndIf}
      cable_done:
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${IfNot} ${Silent}
  ${AndIf} $PassiveMode <> 1
  ${AndIf} $UpdateMode <> 1
    nsExec::Exec '"$INSTDIR\${MAINBINARYNAME}.exe" --vb-cable=installed'
    Pop $0
    ${If} $0 == "0"
      MessageBox MB_OK|MB_ICONINFORMATION "VB-CABLE by VB-Audio stays on this computer, because other programs may use it.$\r$\n$\r$\nIf you do not need it, you can uninstall it in Windows under Settings, Apps."
    ${EndIf}
  ${EndIf}
!macroend
