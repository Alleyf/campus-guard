' Start CampusGuard in tray-only mode (minimal memory, no console)
Dim sh, fso, exe
Set sh = CreateObject("WScript.Shell")
Set fso = CreateObject("Scripting.FileSystemObject")
exe = fso.GetParentFolderName(WScript.ScriptFullName) & "\campus_guard.exe"
sh.Run """" & exe & """ --minimized", 0, False
