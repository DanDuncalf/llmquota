' Launch the LLM quota dashboard hidden and wait for it to exit.
'
' Used as the scheduled-task action. Waiting keeps the task in the Running
' state so its restart policy can revive the service, while window style 0
' keeps the console invisible. Runs scripts/service.mjs directly (no cmd/npm
' wrapper chain); the launcher writes data\service.log itself.
Option Explicit

Dim fso, sh, root, rc, nodeExe
Set fso = CreateObject("Scripting.FileSystemObject")
Set sh = CreateObject("WScript.Shell")

root = fso.GetParentFolderName(fso.GetParentFolderName(WScript.ScriptFullName))
nodeExe = sh.ExpandEnvironmentStrings("%ProgramFiles%") & "\nodejs\node.exe"
If Not fso.FileExists(nodeExe) Then nodeExe = "node.exe"
sh.CurrentDirectory = root
rc = sh.Run("""" & nodeExe & """ """ & root & "\scripts\service.mjs""", 0, True)
WScript.Quit rc
