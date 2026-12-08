# Скиллы: одна физическая копия. Канон — .agents/skills (стандарт agentskills.io).
# Claude Code ищет скиллы только в .claude/skills, поэтому там лежат junction-ссылки.
# Ссылки в git не версионируются: на чистом клоне их нет — создаёт этот скрипт,
# а skills-gate в verify.ps1 краснеет, пока скилла не видно.
#   pwsh harness\skills-link.ps1          — создать недостающие, починить ссылки с чужой целью
#   pwsh harness\skills-link.ps1 -Force   — заменить настоящие каталоги старого клона, но только
#                                           если их содержимое совпадает с каноном; отличающееся — отказ
# Коды: 0 — все ссылки на месте; 1 — есть проблема (причина в выводе).
param([switch]$Force)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$canon = Join-Path $root '.agents\skills'
$links = Join-Path $root '.claude\skills'

function Test-IsLink($item) { [bool]($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) }
function Get-LinkTarget($item) { @($item.Target) | Where-Object { $_ } | Select-Object -First 1 }
function Test-SamePath($a, $b) {
    try { return ((Resolve-Path -LiteralPath $a).Path -eq (Resolve-Path -LiteralPath $b).Path) } catch { return $false }
}
function Test-SameTree($a, $b) {
    $sig = { param($p) Get-ChildItem -LiteralPath $p -Recurse -File | ForEach-Object {
        $_.FullName.Substring($p.Length).TrimStart('\') + '|' + (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash } }
    return ($null -eq (Compare-Object @(& $sig $a) @(& $sig $b)))
}

if (!(Test-Path -LiteralPath $canon)) { Write-Host "FAIL нет каталога канона: $canon"; exit 1 }
if (!(Test-Path -LiteralPath $links)) { New-Item -ItemType Directory -Path $links -Force | Out-Null }

$failed = 0
$made = 0
foreach ($d in Get-ChildItem -LiteralPath $canon -Directory | Sort-Object Name) {
    $name = $d.Name
    $link = Join-Path $links $name
    if (!(Test-Path -LiteralPath (Join-Path $d.FullName 'SKILL.md'))) {
        Write-Host "FAIL $name — в каноне нет SKILL.md ($($d.FullName))"
        $failed++
        continue
    }
    if (Test-Path -LiteralPath $link) {
        $item = Get-Item -LiteralPath $link -Force
        if (Test-IsLink $item) {
            $cur = Get-LinkTarget $item
            if ($cur -and (Test-SamePath $cur $d.FullName)) { Write-Host "OK   $name -> $cur"; continue }
            Write-Host "FIX  $name — ссылка ведёт в другое место: $cur"
            $item.Delete()
        }
        elseif (!$Force) {
            Write-Host "FAIL $name — настоящий каталог вместо ссылки (старый клон): pwsh harness\skills-link.ps1 -Force"
            $failed++
            continue
        }
        elseif (!(Test-SameTree $link $d.FullName)) {
            Write-Host "FAIL $name — каталог отличается от канона: перенеси правки в .agents\skills\$name, потом повтори"
            $failed++
            continue
        }
        else {
            Write-Host "FIX  $name — идентичная копия канона заменяется ссылкой (-Force)"
            Remove-Item -LiteralPath $link -Recurse -Force
        }
    }
    New-Item -ItemType Junction -Path $link -Target $d.FullName | Out-Null
    Write-Host "LINK $name -> $($d.FullName)"
    $made++
}

if ($failed) { Write-Host "ИТОГ: проблем $failed — см. FAIL выше"; exit 1 }
Write-Host "ИТОГ: все скиллы видны через .claude\skills (создано ссылок: $made)"
exit 0
