@echo off
chcp 65001 >nul
cd /d "%~dp0"
set "PIDF=harness\service.pid"
if exist "%PIDF%" set /p SPID=<"%PIDF%"
rem stale-PID guard: kill only while the PID still belongs to our process; taskkill is async - wait up to 3 s
if defined SPID powershell -NoProfile -Command "$p=Get-CimInstance Win32_Process -Filter \"ProcessId=$env:SPID\"; if($p -and $p.Name -eq 'aistudio-rs.exe'){ taskkill /F /T /PID $env:SPID | Out-Null; for($i=0;$i -lt 6;$i++){ if(-not (Get-Process -Id $env:SPID -EA SilentlyContinue)){break}; Start-Sleep -Milliseconds 500 } } else { Write-Host '[WARN] PID reused, skip kill' }"
rem no orphans + port free (with retries: taskkill is async)
powershell -NoProfile -Command "for($i=0;$i -lt 4;$i++){ $o=Get-CimInstance Win32_Process -Filter \"Name='aistudio-rs.exe'\"; $l=Get-NetTCPConnection -LocalPort 8191 -State Listen -EA SilentlyContinue; if(-not $o -and -not $l){exit 0}; Start-Sleep -Milliseconds 500 }; exit 1" || (echo [WARN] orphans/port remain)
if exist "%PIDF%" del "%PIDF%"
exit /b 0