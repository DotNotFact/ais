# Stop-хук studio-rs: если код крейтов новее последнего зелёного verify — прогнать полный verify.ps1.
# Узкий по путям (образец D:\AI\.claude\hooks\build-check.ps1): правки docs/, *.md, bat сборки не требуют.
# Ошибка → код 2 (Claude Code покажет её агенту и не даст остановиться). Красное не сливается.
$in = [Console]::In.ReadToEnd() | ConvertFrom-Json -ErrorAction SilentlyContinue
if ($in.stop_hook_active) { exit 0 }

$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$gate = Join-Path $root 'logs\verify.log'
$verified = if (Test-Path $gate) { (Get-Item $gate).LastWriteTime } else { [datetime]::MinValue }
$changed = Get-ChildItem (Join-Path $root 'crates') -Recurse -Include *.rs -ErrorAction SilentlyContinue |
    Where-Object LastWriteTime -gt $verified
if (-not $changed) { exit 0 }

$out = & pwsh -NoProfile -File (Join-Path $root 'harness\verify.ps1') 2>&1 | Out-String
$code = $LASTEXITCODE
if ($code -eq 0) { exit 0 }
$errors = ($out -split "`n" | Where-Object { $_ -match 'FAIL|RED|error' } | Select-Object -Unique -First 15) -join "`n"
[Console]::Error.WriteLine("verify.ps1 провалился (exit $code):`n$errors")
exit 2