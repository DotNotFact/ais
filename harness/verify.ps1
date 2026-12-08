# Проверки фиксированы (harness_bootstrap п.7); пути/крейты подгони под workspace.
# Запуск из pwsh 7+. SKIP ≠ PASS: пропущенный шаг логируется явно и не считается пройденным.
$root = Split-Path $PSScriptRoot -Parent; Set-Location $root
if (!(Test-Path logs)) { New-Item -ItemType Directory logs | Out-Null }
$fail = 0; $skip = 0
function Run($name, $prereq, [scriptblock]$sb) {
    if (-not (Test-Path $prereq)) { Write-Host "SKIP $name (нет $($prereq) — фаза не достигнута)"; $script:skip++; return }
    Write-Host "== $name"
    $global:LASTEXITCODE = $null   # сброс: если команда не найдена, $LASTEXITCODE останется null → FAIL, а не протухший PASS
    & $sb 2>&1 | Tee-Object -Append logs\verify.log
    if ($LASTEXITCODE -ne 0) { Write-Host "FAIL $name (exit $LASTEXITCODE)"; $script:fail++ } else { Write-Host "PASS $name" }
}
Run 'fmt'         'Cargo.toml'       { cargo fmt --check }
Run 'clippy'      'Cargo.toml'       { cargo clippy --all-targets -- -D warnings }
Run 'build'       'Cargo.toml'       { cargo build --release }
Run 'test'        'Cargo.toml'       { cargo test --workspace }
Run 'ui-headless' 'crates\studio-ui' { cargo test -p studio-ui }   # ввод → state → focus → layout → AccessKit
if (-not (Test-Path Cargo.toml)) { Write-Host 'SKIP selftest (workspace — скелет)'; $skip++ }
elseif (Test-Path .\target\release\aistudio-rs.exe) { Run 'selftest' 'target\release\aistudio-rs.exe' { & ".\target\release\aistudio-rs.exe" selftest } }
else { Write-Host 'FAIL selftest (workspace есть, exe нет — сборка или имя крейта неверны)'; $fail++ }
# 0 сирот: живой только тот, что в service.pid (пустой pid-файл → пустая строка, без падения)
$svc = if (Test-Path harness\service.pid) { (Get-Content harness\service.pid -ErrorAction SilentlyContinue | Select-Object -First 1) } else { '' }
if ($svc) { $svc = "$svc".Trim() }
$orph = Get-CimInstance Win32_Process -Filter "Name='aistudio-rs.exe'" | Where-Object { "$($_.ProcessId)" -ne $svc }
if ($orph) { Write-Host "FAIL orphans: $($orph.ProcessId -join ',')"; $fail++ } else { Write-Host 'PASS orphans' }
# hex-гейт: в studio-ui только токены. Паттерн с кавычкой-якорем — #123 в комментарии не ложное срабатывание.
if (Test-Path crates\studio-ui) {
    $hex = Get-ChildItem crates\studio-ui -Recurse -Filter *.rs | Select-String -Pattern '"#[0-9a-fA-F]{3,8}'
    if ($hex) { Write-Host "FAIL hex-gate ($($hex.Count))"; $fail++ } else { Write-Host 'PASS hex-gate' }
} else { Write-Host 'SKIP hex-gate (нет crates\studio-ui — фаза не достигнута)'; $skip++ }
# size-гейт (D.8): промпт не раздувается волнами. Файлов нет в workspace — SKIP (гейт живёт там, где лежат промпты).
foreach ($g in @(@('docs\prompts\RUST-STUDIO-ПРОМПТ.md', 900), @('docs\prompts\RUST-STUDIO-BOOTSTRAP.md', 160))) {
    if (Test-Path $g[0]) { $n = (Get-Content $g[0]).Count; if ($n -gt $g[1]) { Write-Host "FAIL size-gate: $($g[0]) = $n > $($g[1]) строк"; $fail++ } else { Write-Host "PASS size-gate $($g[0]) ($n/$($g[1]))" } }
    else { Write-Host "SKIP size-gate $($g[0]) (нет файла в workspace)"; $skip++ }
}
# skills-gate: скиллы существуют физически один раз. Канон — .agents\skills; Claude Code читает только
# .claude\skills, где обязаны быть ссылки В ЭТОТ репозиторий. Ссылки не версионируются, поэтому на
# чистом клоне гейт краснеет (SKIP запрещён: робота без скиллов не должна выглядеть зелёной).
if (Test-Path .agents\skills) {
    $skillFail = @(); $skillOk = 0
    foreach ($d in Get-ChildItem .agents\skills -Directory) {
        $linkDir = Join-Path '.claude\skills' $d.Name
        if (!(Test-Path -LiteralPath (Join-Path $d.FullName 'SKILL.md'))) { $skillFail += "$($d.Name): нет SKILL.md в .agents\skills"; continue }
        if (!(Test-Path -LiteralPath $linkDir)) { $skillFail += "$($d.Name): не виден через .claude\skills"; continue }
        if (!(Test-Path -LiteralPath (Join-Path $linkDir 'SKILL.md'))) { $skillFail += "$($d.Name): .claude\skills\$($d.Name)\SKILL.md не читается"; continue }
        $it = Get-Item -LiteralPath $linkDir -Force
        if (!($it.Attributes -band [System.IO.FileAttributes]::ReparsePoint)) { $skillFail += "$($d.Name): настоящий каталог вместо ссылки (дубль копии) — pwsh harness\skills-link.ps1 -Force"; continue }
        $tgt = @($it.Target) | Where-Object { $_ } | Select-Object -First 1
        $same = $false
        if ($tgt) { try { $same = ((Resolve-Path -LiteralPath $tgt).Path -eq (Resolve-Path -LiteralPath $d.FullName).Path) } catch { $same = $false } }
        if (!$same) { $skillFail += "$($d.Name): ссылка ведёт вне этого репозитория ($tgt)"; continue }
        $skillOk++
    }
    if ($skillFail.Count) { Write-Host "FAIL skills-gate ($($skillFail.Count)) — починка: pwsh harness\skills-link.ps1"; foreach ($s in $skillFail) { Write-Host "  - $s" }; $fail++ }
    else { Write-Host "PASS skills-gate ($skillOk скиллов видны через .claude\skills)" }
} else { Write-Host 'FAIL skills-gate (нет .agents\skills — канон скиллов удалён: восстанови из git, это DoD фазы 0)'; $fail++ }
# hygiene-гейт: корень D:\AI (parent $root) — без неиндексированных временных .md и дублей контента.
# Канон — явный список (детерминированно, без эвристик); любой .md вне канона или дубль → FAIL.
# Гейт применим только к живому корню D:\AI: признак — рядом AGENTS.md (канон) и app\ (C#-студия).
# Клон репозитория в другой папке имеет другого «родителя»: канона там нет, проверять нечего —
# SKIP с причиной (не молчаливая зелень: гейт корня продолжает работать в D:\AI\studio-rs).
$aiRoot = Split-Path $root -Parent
$hygApplicable = (Test-Path (Join-Path $aiRoot 'AGENTS.md')) -and (Test-Path (Join-Path $aiRoot 'app'))
if ($hygApplicable) {
    $canon = @('README.md','РУКОВОДСТВО.md','AGENTS.md','CLAUDE.md','CHANGELOG.md','TODO.md','ИНВЕНТАРЬ.md')
    $rootMd = @(Get-ChildItem -LiteralPath $aiRoot -Filter *.md -File -ErrorAction SilentlyContinue)
    $hyg = @()
    foreach ($f in $rootMd) { if ($canon -notcontains $f.Name) { $hyg += "неиндексированный .md: $($f.Name)" } }
    $dups = @($rootMd | Group-Object { (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash } | Where-Object { $_.Count -gt 1 })
    foreach ($d in $dups) { $hyg += "дубль контента: $(($d.Group.Name) -join ' = ')" }
    if ($hyg.Count) { Write-Host "FAIL hygiene-gate (корень $aiRoot)"; foreach ($h in $hyg) { Write-Host "  - $h" }; $fail++ } else { Write-Host "PASS hygiene-gate ($($rootMd.Count) .md в корне, все в каноне, дублей нет)" }
} else { Write-Host "SKIP hygiene-gate (родитель $aiRoot — не живой корень D:\AI: нет AGENTS.md + app\\)"; $skip++ }
# Счётчик красных прогонов подряд (review_loops п.8): считает машина в logs\red_streak.json, а не память агента между свежими Ralph-процессами.
$streak = 0
if (Test-Path logs\red_streak.json) { try { $streak = [int]((Get-Content logs\red_streak.json -Raw | ConvertFrom-Json).streak) } catch { $streak = 0 } }
if ($fail -gt 0) { $streak++ } else { $streak = 0 }
"{""streak"": $streak}" | Set-Content logs\red_streak.json -Encoding utf8
if ($streak -ge 3) { Write-Host "RED-BLOCK: $streak красных прогонов подряд — эскалация тимлиду: смена подхода или docs/deferred.md (review_loops п.8)"; exit 2 }
if ($fail -gt 0) { Write-Host "RED: $fail"; exit 1 } else { Write-Host "GREEN (пропущено $skip — не пройдено)"; exit 0 }