@echo off
rem Stop the dashboard process tree started by the scheduled task.
rem Task Scheduler only kills wscript.exe when the task is stopped, so the
rem node launcher + its scraper/server/UI children need to be terminated
rem explicitly. Also covers the legacy run-service.cmd -> npm tree.
setlocal
powershell -NoProfile -Command "Stop-ScheduledTask -TaskName 'LLM Quota Dashboard' -ErrorAction SilentlyContinue; $procs = Get-CimInstance Win32_Process | Where-Object { ($_.Name -eq 'cmd.exe' -and $_.CommandLine -match 'run-service\.cmd') -or ($_.Name -eq 'node.exe' -and $_.CommandLine -match 'service\.mjs') }; foreach ($p in $procs) { taskkill /PID $p.ProcessId /T /F | Out-Null }"
echo Stopped LLM Quota Dashboard.
