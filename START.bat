@echo off
chcp 65001 >nul
cd /d "%~dp0"
rem 0) already running - do not spawn a second instance (port-wait would wait for a stranger)
tasklist /FI "IMAGENAME eq ais.exe" 2>nul | find /I "ais.exe" >nul && (echo [WARN] ais.exe already running - STOP first & exit /b 0)
rem 1) toolchain: rustc + target + link.exe (rustup has NO linker; vswhere returns 0 even with empty -find - check CONTENT, not exit code)
where rustup >nul 2>nul || (echo [ERR] rustup not found - install from rustup.rs & pause & exit /b 1)
rustc --version >nul 2>nul || (echo [ERR] No toolchain - rustup toolchain install stable & pause & exit /b 1)
rustup target list --installed | find "x86_64-pc-windows-msvc" >nul || (echo [ERR] rustup target add x86_64-pc-windows-msvc & pause & exit /b 1)
"%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" -latest -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find "VC\Tools\MSVC\*\bin\Hostx64\x64\link.exe" 2>nul | find /I "link.exe" >nul || (echo [ERR] No link.exe: VS Build Tools + "Desktop development with C++" & pause & exit /b 1)
rem 2) build (log: logs\build.log, per windows11_contract)
if not exist logs mkdir logs
call cargo build --release > logs\build.log 2>&1 || (echo [ERR] build - see logs\build.log & pause & exit /b 1)
rem 2.5) ROOT (26.12.2026): clean start writes nothing - daemon refuses without a storage
rem    profile (target\settings.json = default_settings_path for target\release\ais.exe).
rem    Fail fast with the real reason instead of a 20s port-wait blaming data\logs.
if not exist target\settings.json (echo [ERR] target\settings.json missing - daemon needs a storage profile; clean start makes no writes until a profile exists & pause & exit /b 1)
rem 3) start daemon, PID -> harness\service.pid (phase 2: daemon --no-window; now the exe is a phase-0 skeleton)
powershell -NoProfile -Command "$p=Start-Process .\target\release\ais.exe -ArgumentList '--no-window' -WindowStyle Hidden -PassThru; Set-Content harness\service.pid $p.Id"
rem 4) wait for the port
powershell -NoProfile -Command "for($i=0;$i -lt 40;$i++){ if(Get-NetTCPConnection -LocalPort 8191 -State Listen -EA SilentlyContinue){exit 0}; Start-Sleep -Milliseconds 500 }; exit 1" || (echo [ERR] daemon not up on :8191 - check target\settings.json (storage profile; clean start writes nothing until folder choice) & pause & exit /b 1)
rem 5) native GPUI window (owner decision 2026-12-06: browser on :8191 replaced
rem    once the native window ships; daemon above stays for MCP/CLI clients)
start "" "%~dp0target\release\ais-ui.exe"