; Uninstall hook: restore default audio routing before files are removed.
!macro NSIS_HOOK_PREUNINSTALL
  DetailPrint "Restoring default audio routing..."
  IfFileExists "$INSTDIR\audinium.exe" 0 skip_restore
  ExecWait '"$INSTDIR\audinium.exe" panic --json' $0
  DetailPrint "Panic restore exit code: $0"
skip_restore:
!macroend
