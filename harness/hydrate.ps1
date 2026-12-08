# Подкладывается в промт КАЖДОЙ итерации. Модель не угадывает факты — только отсюда.
# Запуск из pwsh 7+: Windows PowerShell 5.1 добавляет BOM при -Encoding UTF8 и портит кириллицу в BOM-less скриптах.
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }   # UTF-8 для stdout без консоли (MCP 7.8)
$ErrorActionPreference='Stop'; $root=Split-Path $PSScriptRoot -Parent; Set-Location $root
$L=@("# repo_snapshot","# generated $(Get-Date -Format o)","")
$L+="## git"
$b = (git branch --show-current 2>$null); if (-not $b) { $b='(нет)' }; $L+="branch: $b"
$h = (git rev-parse --short HEAD 2>$null); if ($LASTEXITCODE -ne 0 -or -not $h) { $h='(нет коммитов)' }; $L+="head: $h"
$L+="status:"; $st = git status --porcelain; if ($st) { $st | ForEach-Object { $L+="  $_" } } else { $L+="  (чисто)" }
$L+=""; $L+="## toolchain"; $L+="rustc: $(rustc --version)"; $L+="cargo: $(cargo --version)"
$L+=""; $L+="## tree (глубина<=3, без target/data/logs/.git; файлы и каталоги)"
function Tree($d,$dep){ if($dep -le 0){return}; Get-ChildItem $d -ErrorAction SilentlyContinue |
  Where-Object { $_.Name -notin 'target','data','logs','.git' } | ForEach-Object {
    $rel=$_.FullName.Substring($root.Length+1)
    if ($_.PSIsContainer) { $script:L+="  $rel\"; Tree $_.FullName ($dep-1) } else { $script:L+="  $rel" } } }
Tree $root 3
$L+=""; $L+="## current task (первая незакрытая)"
$t = if (Test-Path IMPLEMENTATION_PLAN.md) { Select-String -Path IMPLEMENTATION_PLAN.md -Pattern '- \[ \]' | Select-Object -First 1 } else { $null }
$L+= if($t){ $t.Line.Trim() } else { '(IMPLEMENTATION_PLAN.md нет или нет открытых задач)' }
$L | Set-Content harness\repo_snapshot.md -Encoding UTF8
Write-Host "snapshot -> harness\repo_snapshot.md ($($L.Count) строк)"