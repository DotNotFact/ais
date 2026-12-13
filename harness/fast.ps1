# Быстрый путь T1 по эскизу docs/GIT-FAST-TESTS-SKETCH.md (раздел 3.2): агентская самопроверка
# перед коммитом. НЕ заменяет harness\verify.ps1: здесь нет release-сборки, selftest, deny,
# e2e-phase7 и PowerShell-гейтов (hex/skills/status/...). Полный приём — только verify.ps1.
#
# Что делает:
#   1. git diff --name-only <ref> (+ untracked под crates/) -> изменённые файлы.
#   2. Граф внутренних зависимостей читается из crates\*\Cargo.toml на этом запуске
#      (строки вида `studio-x = { path = "../studio-x" }`), ничего не захардкожено:
#      при смене зависимостей affected пересчитается сам.
#   3. Affected = изменённые крейты + обратное замыкание (все потребители транзитивно).
#      Правка корневых Cargo.toml/Cargo.lock/.cargo, бинара .rs вне crates или файла
#      неизвестного крейта -> fail-safe: весь workspace.
#   4. cargo fmt --check (только если в диффе есть .rs; как в verify — весь workspace),
#      cargo clippy -p <affected...> --all-targets -- -D warnings,
#      cargo test -p <affected...>. Печатаются граф, выбранные крейты и тайминги шагов.
# Файлы вне крейтов (docs/, harness/*.ps1, *.md) на affected не влияют — перечисляются отдельно.
#
# Использование:
#   pwsh harness\fast.ps1                                  # дифф от HEAD (рабочее дерево + staged)
#   pwsh harness\fast.ps1 -ChangedFrom master              # ветка/коммит/тег — точка отсечения
#   pwsh harness\fast.ps1 -ChangedFrom HEAD -SharedTarget $true
# Пустой дифф (или только вне-крейтовые файлы) -> подсказка + exit 2: проверяемому нечего.
# Коды: 0 — все шаги зелёные; 1 — красный шаг (fmt-красное не останавливает clippy/test,
# clippy-красное останавливает test); 2 — нечего проверять / неверный ref.
# Общий target (-SharedTarget $true): CARGO_TARGET_DIR на target главного дерева этого репо
# (в worktree — через git rev-parse --git-common-dir; в главном дереве совпадает с локальным
# target). По умолчанию $false — окружение не трогаем (локальный target репозитория).
# Внимание: общий target не снимает cargo-lock компиляции — параллельные сборки всё равно
# встанут в «Blocking waiting for file lock» (эскиз, раздел 3.4).
# -SharedTarget — строкой ('$true'/'$false'): [bool]-параметр не биндится при запуске через
# `pwsh -File ... -SharedTarget $true` (приходит строкой "True" — проверено прогоном); строка
# разбирается ниже и работает в обоих стилях запуска.
param([string]$ChangedFrom = 'HEAD', [string]$SharedTarget = '$false')
$useSharedTarget = switch ($SharedTarget.Trim()) { '$true' { $true } 'true' { $true } '1' { $true } 'yes' { $true } '$false' { $false } 'false' { $false } '0' { $false } default { $null } }
if ($null -eq $useSharedTarget) { Write-Host "fast.ps1: недопустимое значение -SharedTarget '$SharedTarget' (надо `$true или `$false)"; exit 2 }
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }
$root = Split-Path $PSScriptRoot -Parent; Set-Location $root
function Fmt-Sec([double]$s) { $s.ToString('F2', [Globalization.CultureInfo]::InvariantCulture) }
function Usage-Hint([string]$why) {
    $br = (& git branch --show-current 2>$null); if (-not $br) { $br = '(detached HEAD)' }
    Write-Host "fast.ps1: $why (ветка: $br)"
    Write-Host 'Использование: сначала правка в рабочем дереве, затем:'
    Write-Host '  pwsh harness\fast.ps1                          # изменения относительно HEAD'
    Write-Host '  pwsh harness\fast.ps1 -ChangedFrom <ref>       # ветка/коммит — точка отсечения'
    Write-Host 'Полный приёмочный гейт (не заменяется этим скриптом): pwsh harness\verify.ps1'
}
# --- Граф зависимостей из Cargo.toml крейтов ---------------------------------------------
$crateDirs = @(Get-ChildItem crates -Directory -ErrorAction SilentlyContinue |
    Where-Object { Test-Path (Join-Path $_.FullName 'Cargo.toml') } | Sort-Object Name)
if (-not $crateDirs.Count) { Write-Host 'fast.ps1: FAIL — крейты crates\*\Cargo.toml не найдены (запуск не из studio-rs?)'; exit 2 }
# Порядок workspace — из members корневого Cargo.toml (детерминированный вывод affected).
$memberOrder = @()
$rootToml = Get-Content Cargo.toml -Raw -ErrorAction SilentlyContinue
if ($rootToml) { $memberOrder = @([regex]::Matches($rootToml, '"crates/(?<d>[a-z0-9-]+)"') | ForEach-Object { $_.Groups['d'].Value }) }
$byDir = @{}; $depsOf = @{}   # dir -> pkg; pkg -> [internal deps]
foreach ($d in $crateDirs) {
    $text = Get-Content (Join-Path $d.FullName 'Cargo.toml') -Raw
    $pkg = ([regex]::Match($text, '(?m)^\s*name\s*=\s*"(?<n>[^"]+)"')).Groups['n'].Value
    if (-not $pkg) { $pkg = $d.Name }
    $byDir[$d.Name] = $pkg
    $internal = @([regex]::Matches($text, '(?m)^\s*(studio-[a-z0-9-]+)\s*=\s*\{[^}\r\n]*path\s*=\s*"\.\./') |
        ForEach-Object { $_.Groups[1].Value } | Where-Object { $_ -ne $pkg } | Sort-Object -Unique)
    $depsOf[$pkg] = $internal
}
$orderedPkgs = @($memberOrder | ForEach-Object { $byDir[$_] } | Where-Object { $_ })
foreach ($d in $crateDirs) { $p = $byDir[$d.Name]; if ($p -and $orderedPkgs -notcontains $p) { $orderedPkgs += $p } }
Write-Host 'graph (crate -> внутренние зависимости, из Cargo.toml):'
foreach ($p in $orderedPkgs) { Write-Host "  $p -> $($depsOf[$p] -join ', ')" }
# --- Изменённые файлы ----------------------------------------------------------------------
$changed = @(& git diff --name-only $ChangedFrom 2>$null)
if ($LASTEXITCODE -ne 0) { Usage-Hint "git diff --name-only $ChangedFrom не выполнен (неверный ref?)"; exit 2 }
# Новые неотслеживаемые файлы внутри крейтов git diff не показывает — дособираем только их
# (untracked в harness/docs намеренно игнорируем: на affected крейтов они не влияют).
$untracked = @(& git ls-files --others --exclude-standard -- crates 2>$null)
$changed = @($changed + $untracked | Where-Object { $_ } | Sort-Object -Unique | ForEach-Object { $_ -replace '\\', '/' })
if (-not $changed.Count) { Usage-Hint "пустой дифф относительно $ChangedFrom — нечего проверять"; exit 2 }
Write-Host "changed ($($changed.Count), от $ChangedFrom): $($changed -join '; ')"
# --- Классификация: seeds -> обратное замыкание --------------------------------------------
$seeds = @(); $nonCrate = @(); $failSafe = $false; $hasRs = $false
foreach ($f in $changed) {
    if ($f -match '\.rs$') { $hasRs = $true }
    if ($f -match '^crates/(?<d>[^/]+)/') {
        $d = $Matches['d']
        if ($byDir.ContainsKey($d)) { if ($seeds -notcontains $byDir[$d]) { $seeds += $byDir[$d] } }
        else { $failSafe = $true; Write-Host "  fail-safe: неизвестный крейт в пути $f" }
    } elseif ($f -in @('Cargo.toml', 'Cargo.lock') -or $f.StartsWith('.cargo/') -or ($f -match '\.rs$')) {
        $failSafe = $true; Write-Host "  fail-safe: $f тянет весь workspace"
    } else { $nonCrate += $f }
}
if ($nonCrate.Count) { Write-Host "changed вне крейтов (на affected не влияют): $($nonCrate -join '; ')" }
if ($failSafe) { $seeds = $orderedPkgs }
if (-not $seeds.Count) { Usage-Hint 'изменения только вне крейтов — affected пуст, T0/T1 гонять не по чему'; exit 2 }
$consumersOf = @{}   # dep -> [потребители]
foreach ($p in $orderedPkgs) { foreach ($dep in $depsOf[$p]) { if (-not $consumersOf[$dep]) { $consumersOf[$dep] = @() }; $consumersOf[$dep] += $p } }
$affectedSet = @{}; $queue = [System.Collections.Generic.Queue[string]]::new()
foreach ($s in $seeds) { $affectedSet[$s] = $true; $queue.Enqueue($s) }
while ($queue.Count) {
    $cur = $queue.Dequeue()
    $consumers = $consumersOf[$cur]   # $null, если потребителей нет: foreach по @($null) дал бы итерацию с $null — guard обязателен
    if ($consumers) { foreach ($c in $consumers) { if (-not $affectedSet.ContainsKey($c)) { $affectedSet[$c] = $true; $queue.Enqueue($c) } } }
}
$affected = @($orderedPkgs | Where-Object { $affectedSet.ContainsKey($_) })
# Правило таблицы эскиза (3.2): правка studio-core -> весь workspace. Чистое обратное замыкание
# дало бы 7 крейтов (studio-theme от core не зависит), но эскиз сознательно трактует корень
# fail-safe целиком — тесты theme дёшевы, а экономия на них меньше риска рассинхрона с таблицей.
if ($seeds -contains 'studio-core' -and $affected.Count -ne $orderedPkgs.Count) {
    Write-Host "affected расширен до всего workspace: правка studio-core по таблице эскиза 3.2 тянет все $($orderedPkgs.Count) крейтов (чистое замыкание: $($affected.Count))"
    $affected = $orderedPkgs
}
Write-Host "changed crates: $($seeds -join ', ')"
Write-Host "affected (с потребителями): $($affected -join ', ')"
# --- Общий target (опционально) -------------------------------------------------------------
if ($useSharedTarget) {
    $targetDir = Join-Path $root 'target'
    $gitEntry = Join-Path $root '.git'
    if ((Test-Path $gitEntry) -and -not (Get-Item $gitEntry).PSIsContainer) {
        $common = (& git rev-parse --git-common-dir 2>$null)
        if ($common) {
            $commonPath = $common; if (-not [System.IO.Path]::IsPathRooted($commonPath)) { $commonPath = Join-Path $root $commonPath }
            try { $targetDir = Join-Path (Split-Path (Resolve-Path -LiteralPath $commonPath).Path -Parent) 'target' } catch { }
        }
    }
    $env:CARGO_TARGET_DIR = $targetDir
    Write-Host "CARGO_TARGET_DIR=$targetDir (общий; cargo-lock сборки параллельных агентов всё равно блокирует)"
} else {
    Write-Host "CARGO_TARGET_DIR=$($env:CARGO_TARGET_DIR) — локальный target репозитория (окружение не тронуто)"
}
# --- Шаги: fmt (только при .rs) -> clippy -> test --------------------------------------------
$durations = [ordered]@{}; $failed = $false; $total = [System.Diagnostics.Stopwatch]::StartNew()
$clippyArgs = @('clippy') + ($affected | ForEach-Object { @('-p', $_) }) + @('--all-targets', '--', '-D', 'warnings')
$testArgs = @('test') + ($affected | ForEach-Object { @('-p', $_) })
if ($hasRs) {
    Write-Host '== fmt (cargo fmt --check)'
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    & cargo fmt --check
    $durations['fmt'] = $sw.Elapsed.TotalSeconds
    if ($LASTEXITCODE -ne 0) { Write-Host "FAIL fmt (exit $LASTEXITCODE)"; $failed = $true } else { Write-Host 'PASS fmt' }
} else { Write-Host 'SKIP fmt (нет .rs в диффе)' }
Write-Host "== clippy (cargo $($clippyArgs -join ' '))"
$sw = [System.Diagnostics.Stopwatch]::StartNew()
& cargo @clippyArgs
$durations['clippy'] = $sw.Elapsed.TotalSeconds
if ($LASTEXITCODE -ne 0) {
    Write-Host "FAIL clippy (exit $LASTEXITCODE)"; $failed = $true
} else {
    Write-Host 'PASS clippy'
    Write-Host "== test (cargo $($testArgs -join ' '))"
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    & cargo @testArgs
    $durations['test'] = $sw.Elapsed.TotalSeconds
    if ($LASTEXITCODE -ne 0) { Write-Host "FAIL test (exit $LASTEXITCODE)"; $failed = $true } else { Write-Host 'PASS test' }
}
$total.Stop(); if (-not $durations.Contains('total')) { $durations['total'] = $total.Elapsed.TotalSeconds }
$parts = foreach ($k in $durations.Keys) { "$k=$(Fmt-Sec $durations[$k])s" }
Write-Host "fast durations: $($parts -join ' ')"
Write-Host "affected: $($affected -join ', ')"
if ($failed) { Write-Host 'RED fast (см. FAIL выше; полный гейт: pwsh harness\verify.ps1)'; exit 1 }
Write-Host 'GREEN fast (это НЕ verify: release/selftest/deny/e2e и PS-гейты не гонялись)'
exit 0
