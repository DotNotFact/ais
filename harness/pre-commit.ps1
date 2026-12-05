# pre-commit гейт: cargo fmt --check + clippy -D warnings + build (harness_bootstrap п.6).
# Полный приёмочный гейт — harness/verify.ps1 (Stop-хук .claude/hooks/build-check.ps1).
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
cargo fmt --check
if ($LASTEXITCODE -ne 0) { Write-Host 'pre-commit: fmt --check провалился — выполни cargo fmt'; exit 1 }
cargo clippy --all-targets -- -D warnings
if ($LASTEXITCODE -ne 0) { Write-Host 'pre-commit: clippy провалился'; exit 1 }
cargo build
if ($LASTEXITCODE -ne 0) { Write-Host 'pre-commit: сборка провалилась (см. вывод выше)'; exit 1 }
exit 0