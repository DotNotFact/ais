# Проверки фиксированы (harness_bootstrap п.7); пути/крейты подгони под workspace.
# Запуск из pwsh 7+. SKIP ≠ PASS: пропущенный шаг логируется явно и не считается пройденным.
# -Only <имена>: частичный прогон для MCP-инструмента `verify` (задача 7.8). Имена — из списка
# $knownGates ниже (он же whitelist моста, studio-api/src/mcp.rs:VERIFY_GATES); без -Only — все гейты.
# -AiRoot задаёт отдельный корень данных для проверок hygiene, paths и kb.
param([string[]]$Only, [string]$AiRoot)
# Из командной строки (MCP → `-Only fmt,test`) имена приходят одной строкой — разбить по запятым.
$Only = @($Only | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })
# UTF-8 для вывода: без консоли (вызов из MCP-моста) PowerShell пишет OEM-кодировкой и лог/ответ
# читаются мусором; try — без консоли установка может быть недоступна, тогда не падаем.
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }
$root = Split-Path $PSScriptRoot -Parent
$explicitRoot = $PSBoundParameters.ContainsKey('AiRoot')
if ($explicitRoot) {
    if ([string]::IsNullOrWhiteSpace($AiRoot)) { throw '-AiRoot требует путь к каталогу данных AIS' }
    $AiRoot = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($AiRoot)
} else {
    # Совместимость с размещением исходников внутри каталога данных.
    $AiRoot = Split-Path $root -Parent
}
# Существующие профили сохраняют прежний контракт. Новая структура
# подтверждается файлом очереди. Сама папка data встречается и в чужих проектах.
$legacyRoot = Test-Path -LiteralPath (Join-Path $AiRoot 'AGENTS.md') -PathType Leaf
$queuePresent = Test-Path -LiteralPath (Join-Path $AiRoot 'data\queue\queue.json') -PathType Leaf
$liveRoot = ($legacyRoot -or $queuePresent) -and
            (Test-Path -LiteralPath (Join-Path $AiRoot 'data') -PathType Container)
if ($explicitRoot -and !$liveRoot -and
    (!$Only -or $Only -contains 'hygiene-gate' -or $Only -contains 'kb-gate' -or $Only -contains 'paths-gate')) {
    throw 'Некорректный -AiRoot. Нужен каталог AIS с data\queue\queue.json или прежний профиль с AGENTS.md и data.'
}
Set-Location -LiteralPath $root
if (!(Test-Path logs)) { New-Item -ItemType Directory logs | Out-Null }
$fail = 0; $skip = 0; $excluded = 0
# Длительности гейтов (шаг 0 эскиза GIT-FAST-TESTS): замер только для отчёта, поведение гейтов не меняет.
$gateDurations = [ordered]@{}
# Имена всех гейтов этого файла — источник для -Only (и для whitelist моста, сверять при переименовании).
$knownGates = @('fmt','clippy','build','test','selftest','orphans','hex-gate','size-gate',
                'skills-gate','hygiene-gate','paths-gate','status-gate','kb-gate','deny-gate','routes-gate','e2e-phase7',
                'manifest-gate','vendor-gate','crypto-gate','calc-test-gate')
if ($Only) {
    foreach ($o in $Only) {
        if ($knownGates -notcontains $o) { Write-Host "FAIL -Only: неизвестный гейт «$o» (имена: $($knownGates -join ', '))"; exit 1 }
    }
}
# Гейты вне -Only не входят в запрошенный объём. SKIP означает реальный пропуск.
function Want([string]$name) {
    if (-not $Only -or $Only -contains $name) { return $true }
    Write-Host "EXCLUDED $name (-Only)"; $script:excluded++; return $false
}
function Run($name, $prereq, [scriptblock]$sb) {
    if (-not (Want $name)) { return }
    if (-not (Test-Path $prereq)) { Write-Host "SKIP $name (нет $($prereq) — фаза не достигнута)"; $script:skip++; return }
    Write-Host "== $name"
    $global:LASTEXITCODE = $null   # сброс: если команда не найдена, $LASTEXITCODE останется null → FAIL, а не протухший PASS
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    & $sb 2>&1 | Tee-Object -Append logs\verify.log
    $sw.Stop(); $script:gateDurations[$name] = [math]::Round($sw.Elapsed.TotalSeconds, 2)
    if ($LASTEXITCODE -ne 0) { Write-Host "FAIL $name (exit $LASTEXITCODE)"; $script:fail++ } else { Write-Host "PASS $name" }
}
# Лок «один verify разом» (задача 7.8): MCP-инструмент `verify` (harness/e2e вызывает скрипт),
# ручной запуск и pre-commit делят один приёмочный гейт. В файле — PID: живой процесс → отказ
# с кодом 3 (мост отдаёт isError «verify уже идёт»); умерший (снят по таймауту) — лок снимается.
$lockPath = 'logs\verify.lock'
if (Test-Path $lockPath) {
    $holder = "$((Get-Content $lockPath -ErrorAction SilentlyContinue | Select-Object -First 1))".Trim()
    $holderPid = 0
    if ($holder) { [void][int]::TryParse($holder, [ref]$holderPid) }
    if ($holderPid -gt 0 -and (Get-Process -Id $holderPid -ErrorAction SilentlyContinue)) {
        Write-Host "FAIL verify уже идёт (PID $holderPid, $lockPath) — дождись или останови тот процесс"
        exit 3
    }
    Remove-Item $lockPath -Force -ErrorAction SilentlyContinue
}
"$PID" | Set-Content $lockPath -Encoding utf8
try {
Run 'fmt'         'Cargo.toml'       { cargo fmt --check }
Run 'clippy'      'Cargo.toml'       { cargo clippy --all-targets -- -D warnings }
Run 'build'       'Cargo.toml'       { cargo build --release }
Run 'test'        'Cargo.toml'       { cargo test --workspace }
# ui-headless дубль убран (шаг 2 GIT-FAST-TESTS, 13.12.2026): studio-ui тесты идут в гейте test (workspace).
# ROOT (26.12.2026, docs/decisions.md): selftest-гейту нужен профиль — чистый старт
# больше не создаёт settings.json автоматически (default_settings_path → target\settings.json).
# Файл уже есть (машина владельца) — не трогаем; нет — временная песочница в TEMP.
if ((Want 'selftest') -and (-not (Test-Path .\target\settings.json)) -and (Test-Path Cargo.toml)) {
    $tmpRoot = Join-Path $env:TEMP ("ais-selftest-" + $PID)
    New-Item -ItemType Directory -Force -Path (Join-Path $tmpRoot 'data') | Out-Null
    (@{ AiRoot = $tmpRoot } | ConvertTo-Json -Compress) | Set-Content -Path .\target\settings.json -Encoding utf8
    Write-Host "selftest: временный профиль target\settings.json (AiRoot=$tmpRoot)"
}
if (Want 'selftest') {
if (-not (Test-Path Cargo.toml)) { Write-Host 'SKIP selftest (workspace — скелет)'; $skip++ }
elseif (Test-Path .\target\release\ais.exe) { Run 'selftest' 'target\release\ais.exe' { & ".\target\release\ais.exe" selftest } }
else { Write-Host 'FAIL selftest (workspace есть, exe нет — сборка или имя крейта неверны)'; $fail++ }
}
# Inline-блоки ниже (orphans…routes-gate) меряются суммарно одним Stopwatch; Run-гейты внутри
# окна (deny-gate) вычитаются при записи, иначе их время посчитается дважды.
$inlineSw = [System.Diagnostics.Stopwatch]::StartNew()
$inlineRunBase = [double](($gateDurations.Values | Measure-Object -Sum).Sum)
# 0 сирот: живой только тот, что в service.pid (пустой pid-файл → пустая строка, без падения)
if (Want 'orphans') {
$svc = if (Test-Path harness\service.pid) { (Get-Content harness\service.pid -ErrorAction SilentlyContinue | Select-Object -First 1) } else { '' }
if ($svc) { $svc = "$svc".Trim() }
$orph = Get-CimInstance Win32_Process -Filter "Name='ais.exe'" | Where-Object { "$($_.ProcessId)" -ne $svc }
if ($orph) { Write-Host "FAIL orphans: $($orph.ProcessId -join ',')"; $fail++ } else { Write-Host 'PASS orphans' }
}
# hex-гейт: в studio-ui только токены. Паттерн с кавычкой-якорем — #123 в комментарии не ложное срабатывание.
if (Want 'hex-gate') {
if (Test-Path crates\studio-ui) {
    $hex = Get-ChildItem crates\studio-ui -Recurse -Filter *.rs | Select-String -Pattern '"#[0-9a-fA-F]{3,8}'
    if ($hex) { Write-Host "FAIL hex-gate ($($hex.Count))"; $fail++ } else { Write-Host 'PASS hex-gate' }
} else { Write-Host 'SKIP hex-gate (нет crates\studio-ui — фаза не достигнута)'; $skip++ }
}
# size-гейт (D.8): промпт не раздувается волнами. Файлов нет в workspace — SKIP (гейт живёт там, где лежат промпты).
if (Want 'size-gate') {
foreach ($g in @(@('docs\prompts\RUST-STUDIO-ПРОМПТ.md', 900), @('docs\prompts\RUST-STUDIO-BOOTSTRAP.md', 160))) {
    if (Test-Path $g[0]) { $n = (Get-Content $g[0]).Count; if ($n -gt $g[1]) { Write-Host "FAIL size-gate: $($g[0]) = $n > $($g[1]) строк"; $fail++ } else { Write-Host "PASS size-gate $($g[0]) ($n/$($g[1]))" } }
    else { Write-Host "SKIP size-gate $($g[0]) (нет файла в workspace)"; $skip++ }
}
}
# skills-gate сравнивает конечные цели адаптеров Claude и записей AIS.
# В .agents\skills есть как собственные каталоги, так и ссылки на общий канон.
if (Want 'skills-gate') {
    . (Join-Path $PSScriptRoot 'skill-target.ps1')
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
        try { $same = Test-AisSkillTarget $it $d }
        catch { $skillFail += "$($d.Name): не удалось сравнить цели ссылок ($_)"; continue }
        if (!$same) { $skillFail += "$($d.Name): ссылка ведёт вне этого репозитория ($tgt)"; continue }
        $skillOk++
    }
    if ($skillFail.Count) { Write-Host "FAIL skills-gate ($($skillFail.Count)) — починка: pwsh harness\skills-link.ps1"; foreach ($s in $skillFail) { Write-Host "  - $s" }; $fail++ }
    else { Write-Host "PASS skills-gate ($skillOk скиллов видны через .claude\skills)" }
} else { Write-Host 'FAIL skills-gate (нет .agents\skills — канон скиллов удалён: восстанови из git, это DoD фазы 0)'; $fail++ }
}
# hygiene-гейт проверяет каталог данных независимо от расположения кода AIS.
# Канон — явный список (детерминированно, без эвристик); любой .md вне канона или дубль → FAIL.
if (Want 'hygiene-gate') {
if ($liveRoot) {
    $canon = @('README.md','РУКОВОДСТВО.md','AGENTS.md','CLAUDE.md','CHANGELOG.md','TODO.md','ИНВЕНТАРЬ.md')
    if (!$legacyRoot) { $canon = @() }
    $rootMd = @(Get-ChildItem -LiteralPath $aiRoot -Filter *.md -File -Force -ErrorAction Stop)
    $hyg = @()
    foreach ($f in $rootMd) { if ($canon -notcontains $f.Name) { $hyg += "неиндексированный .md: $($f.Name)" } }
    $dups = @($rootMd | Group-Object { (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash } | Where-Object { $_.Count -gt 1 })
    foreach ($d in $dups) { $hyg += "дубль контента: $(($d.Group.Name) -join ' = ')" }
    if ($hyg.Count) { Write-Host "FAIL hygiene-gate (корень $aiRoot)"; foreach ($h in $hyg) { Write-Host "  - $h" }; $fail++ } else { Write-Host "PASS hygiene-gate ($($rootMd.Count) .md в корне, все в каноне, дублей нет)" }
} else { Write-Host 'SKIP hygiene-gate (укажите -AiRoot с очередью AIS или прежним профилем)'; $skip++ }
}
# paths-gate (план восстановления docs/TODO_PATH.md, P0-A.2, 09.12.2026): в активных инструкциях нет
# устаревших путей `D:\AI\RUST-STUDIO-*` и `D:\AI\Дословно.txt` (с 08.12.2026 промпты порта — в
# docs/prompts/, директивы владельца — в docs/agent/). Список файлов детерминированный, без эвристик;
# строка с явной пометкой «историческое» — архивная, нарушением не считается.
if (Want 'paths-gate') {
    $pgFiles = @()
    $pgFiles += @(Get-ChildItem docs\prompts -Filter *.md -File -ErrorAction SilentlyContinue)
    $pgFiles += @(Get-ChildItem crates -Directory -ErrorAction SilentlyContinue | ForEach-Object { $a = Join-Path $_.FullName 'AGENTS.md'; if (Test-Path -LiteralPath $a) { Get-Item -LiteralPath $a } })
    foreach ($f in @('AGENTS.md','CLAUDE.md')) { if (Test-Path -LiteralPath $f) { $pgFiles += @(Get-Item -LiteralPath $f) } }
    if ($liveRoot) {
        foreach ($f in @((Join-Path $aiRoot 'AGENTS.md'), (Join-Path $aiRoot 'CLAUDE.md'),
                         (Join-Path $aiRoot 'docs\agent\README.md'), (Join-Path $aiRoot 'docs\agent\Дословно.txt'))) {
            if (Test-Path -LiteralPath $f) { $pgFiles += @(Get-Item -LiteralPath $f) }
        }
    }
    # Оба варианта разделителя (NIT-2 ревью 09.12.2026): backslash и forward-slash.
    $pg = @($pgFiles | Select-String -Pattern 'D:\\AI\\RUST-STUDIO-|D:/AI/RUST-STUDIO-|D:\\AI\\Дословно\.txt|D:/AI/Дословно\.txt' | Where-Object { $_.Line -notmatch 'историческое' })
    if ($pg.Count) { Write-Host "FAIL paths-gate ($($pg.Count)) — устаревшие пути в активных инструкциях"; foreach ($p in $pg) { Write-Host "  - $($p.Filename):$($p.LineNumber)" }; $fail++ }
    else { Write-Host "PASS paths-gate ($($pgFiles.Count) файлов инструкций, устаревших путей нет)" }
}
# status-gate (план восстановления docs/TODO_PATH.md, P1.2, 09.12.2026): рабочее дерево не
# замещает статус задачи. Незакоммиченный код не может быть помечен [x] в статусных доках
# (IMPLEMENTATION_PLAN/CHANGELOG/TODO); допустим только статус WIP со ссылкой на hash/ветку.
# Детерминированная пара условий: в рабочем дереве есть незакоммиченные изменения кода
# И незакоммиченный дифф статусных доков добавляет строку «- [x]» → FAIL. Одно из условий
# отсутствует — нарушения нет (код закоммичен вместе с [x] — законный паттерн приёмки).
if (Want 'status-gate') {
    $sgDirtyCode = @(git status --porcelain 2>$null | Where-Object { $_ -match '\.(rs|toml|ps1|cs|py|bat|json)$' })
    $sgAddedX = @()
    foreach ($f in @('IMPLEMENTATION_PLAN.md','CHANGELOG.md','TODO.md')) {
        if (Test-Path $f) { $sgAddedX += @(git diff HEAD -- $f | Select-String '^\+\s*- \[x\]') }
    }
    if ($sgDirtyCode.Count -and $sgAddedX.Count) {
        Write-Host "FAIL status-gate — незакоммиченный код ($($sgDirtyCode.Count) файлов) И [x] в статусных доках ($($sgAddedX.Count) строк): незакоммиченный код не может быть [x]; допустим только WIP с hash/веткой"
        $fail++
    } else { Write-Host "PASS status-gate (незакоммиченного кода: $($sgDirtyCode.Count) файлов; добавок «- [x]» в статусных доках: $($sgAddedX.Count))" }
}
# kb-gate (база знаний J2 + E2, 13.12.2026; усилен жёстким ревью): индекс знаний корня
# (docs/README.md) не ссылается на несуществующее — проверяются ВСЕ колонки табличных строк;
# токен без каталога наследует каталог предыдущего токена той же ячейки (строка
# `MODELS\VIDEO.md`, `IMAGE.md`, `TTS.md`); токены с корневыми префиксами (app\, tools\…)
# разрешаются от корня. Отсутствие объекта проверки при живом корне — FAIL, не SKIP/PASS.
# Плюс: eval-наборы скиллов (docs/skill-evals: типы, счётчики 10/5, дубли, пересечения,
# поле skill == имени файла, сироты), свежесть repo_snapshot (>14 дн — FAIL) и машинная
# сверка $knownGates ↔ VERIFY_GATES моста (порядок и состав). Только живой корень;
# у клона без него — SKIP.
if (Want 'kb-gate') {
    if ($liveRoot) {
        $kbDocs = Join-Path $aiRoot 'docs'
        $kbIndex = Join-Path $kbDocs 'README.md'
        $kbBad = @(); $kbChecked = 0; $kbEvalOk = 0; $kbSnapAge = -1
        if (!(Test-Path -LiteralPath $kbIndex)) { $kbBad += "индекс знаний отсутствует: docs/README.md" } else {
            foreach ($line in (Get-Content -LiteralPath $kbIndex -Encoding utf8)) {
                if ($line -notmatch '^\|') { continue }
                $cellIdx = 0
                foreach ($cell in (($line -split '\|') | Select-Object -Skip 1)) {
                    $cellIdx++
                    $curDir = ''
                    foreach ($tok in ([regex]::Matches($cell, '`([^`]+)`') | ForEach-Object { $_.Groups[1].Value })) {
                        $rel = $tok.Trim()
                        # Path-like только: корневой префикс, либо разделитель+расширение файла,
                        # либо каталог (заканчивается разделителем) в ПЕРВОЙ колонке. Проза
                        # второй колонки (`timings.json`, рецепт `lesson`, агент `ui-qa`) — не ссылки.
                        $isRootPrefixed = $rel -match '^(app|data|output|tools|ais|studio-rs|docs)[\\/]'
                        $isFilePath = ($rel -match '[\\/]([^\\/]+\.(md|json|py|html|ps1|txt|rs))$') -or (($cellIdx -eq 1) -and ($rel -match '\.[a-z0-9]+$'))
                        $isDirEntry = ($cellIdx -eq 1) -and ($rel -match '[\\/]$')
                        if (!$isRootPrefixed -and !$isFilePath -and !$isDirEntry) { continue }
                        $target = $null
                        if ($isRootPrefixed) { $target = Join-Path $aiRoot $rel }
                        else {
                            $sepIdx = $rel.LastIndexOfAny(@('\', '/'))
                            if ($sepIdx -ge 0) { $curDir = $rel.Substring(0, $sepIdx + 1) } else { $rel = $curDir + $rel }
                            $target = Join-Path $kbDocs $rel
                        }
                        $kbChecked++
                        if (!(Test-Path -LiteralPath $target)) { $kbBad += "$rel (строка: $($line.Substring(0, [math]::Min(60, $line.Length)))…)" }
                    }
                }
            }
        }
        # Eval-наборы скиллов (docs/skill-evals, E2): строгая структурная валидация.
        $kbEvals = Join-Path $aiRoot 'docs\skill-evals'
        $kbSkills = @(Get-ChildItem -LiteralPath (Join-Path $root '.agents\skills') -Directory -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Name)
        if (Test-Path -LiteralPath (Join-Path $aiRoot '.claude\skills\motion-craft')) { $kbSkills += 'motion-craft' }
        if ($kbSkills.Count -eq 0) { $kbBad += "канон скиллов пуст (.agents/skills не найден) — вакуумная проверка запрещена" }
        foreach ($sk in $kbSkills) {
            $ef = Join-Path $kbEvals "$sk.json"
            if (!(Test-Path -LiteralPath $ef)) { $kbBad += "eval-набор отсутствует: docs/skill-evals/$sk.json"; continue }
            try { $ev = Get-Content -LiteralPath $ef -Raw -Encoding utf8 | ConvertFrom-Json } catch { $kbBad += "eval-набор не парсится: $sk.json ($($_.Exception.Message))"; continue }
            $badEv = @()
            if ($ev.skill -ne $sk) { $badEv += "поле skill='$($ev.skill)' != имени файла" }
            foreach ($pair in @(@('should_trigger', 10), @('should_not_trigger', 5))) {
                $field = $pair[0]; $min = $pair[1]; $arr = $ev.$field
                if ($arr -isnot [System.Array]) { $badEv += "$field не массив"; continue }
                if (@($arr | Where-Object { $_ -isnot [string] -or [string]::IsNullOrWhiteSpace($_) }).Count) { $badEv += "$field содержит не-строки/пустые" }
                if (@($arr | Group-Object | Where-Object { $_.Count -gt 1 }).Count) { $badEv += "$field содержит дубли" }
                if ($arr.Count -lt $min) { $badEv += "$field=$($arr.Count) (надо >=$min)" }
            }
            if (($ev.should_trigger -is [System.Array]) -and ($ev.should_not_trigger -is [System.Array])) {
                $inter = @($ev.should_trigger | Where-Object { $ev.should_not_trigger -contains $_ })
                if ($inter.Count) { $badEv += "пересечение should/should_not: $($inter -join '; ')" }
            }
            if ($badEv.Count) { $kbBad += "eval-набор $sk.json`: $($badEv -join '; ')" } else { $kbEvalOk++ }
        }
        foreach ($ef in @(Get-ChildItem -LiteralPath $kbEvals -Filter *.json -File -ErrorAction SilentlyContinue)) {
            if ($kbSkills -notcontains $ef.BaseName) { $kbBad += "eval-сирота без скилла: docs/skill-evals/$($ef.Name)" }
        }
        # Свежесть generated-снапшота (J2): старше 14 дней или отсутствует — FAIL (не PASS вакуума).
        $kbSnap = Join-Path $root 'harness\repo_snapshot.md'
        if (Test-Path -LiteralPath $kbSnap) {
            $kbSnapAge = [int]((Get-Date) - (Get-Item -LiteralPath $kbSnap).LastWriteTime).TotalDays
            if ($kbSnapAge -gt 14) { $kbBad += "repo_snapshot.md устарел ($kbSnapAge дн > 14) — перегенерируй: pwsh harness/hydrate.ps1" }
        } else { $kbBad += "repo_snapshot.md отсутствует — перегенерируй: pwsh harness/hydrate.ps1" }
        # Машинная сверка списков гейтов: $knownGates (этот файл) == VERIFY_GATES (mcp.rs), порядок и состав.
        $kbMcp = Join-Path $root 'crates\studio-api\src\mcp.rs'
        if (Test-Path -LiteralPath $kbMcp) {
            $kbMcpText = Get-Content -LiteralPath $kbMcp -Raw -Encoding utf8
            $kbSeg = [regex]::Match($kbMcpText, 'VERIFY_GATES[^=]*=\s*\[([^\]]*)\]', 'Singleline').Groups[1].Value
            $kbBridge = @([regex]::Matches($kbSeg, '"([a-z0-9][a-z0-9-]*)"') | ForEach-Object { $_.Groups[1].Value })
            if (($kbBridge -join ',') -ne ($knownGates -join ',')) { $kbBad += "дрейф списков гейтов: verify.ps1=[$($knownGates -join ',')] vs mcp.rs=[$($kbBridge -join ',')]" }
        } else { $kbBad += "mcp.rs не найден — сверка гейтов невозможна" }
        if ($kbBad.Count) { Write-Host "FAIL kb-gate ($($kbBad.Count) проблем: индекс ссылок $kbChecked, eval-наборов ок $kbEvalOk, снапшот ${kbSnapAge} дн)"; foreach ($p in $kbBad) { Write-Host "  - $p" }; $fail++ }
        else { Write-Host "PASS kb-gate (индекс docs/README.md: $kbChecked ссылок во всех колонках, все существуют; eval-наборов: $kbEvalOk; снапшот: $kbSnapAge дн; гейты синхронны)" }
    } else { Write-Host 'SKIP kb-gate (укажите -AiRoot с очередью AIS или прежним профилем)'; $skip++ }
}
# deny-gate (план восстановления docs/TODO_PATH.md, P1.1, 09.12.2026): cargo-deny —
# licenses/advisories/bans/sources по deny.toml (политика — инж. стандарт 4
# RUST-STUDIO-BOOTSTRAP.md; обоснованные исключения — в deny.toml). SKIP запрещён:
# гейт — часть DoD P1.1; нет cargo-deny или deny.toml — FAIL с инструкцией.
if (Want 'deny-gate') {
    if (!(Get-Command cargo-deny -ErrorAction SilentlyContinue)) {
        Write-Host 'FAIL deny-gate (cargo-deny не установлен: cargo install cargo-deny --locked)'; $fail++
    } elseif (!(Test-Path deny.toml)) {
        Write-Host 'FAIL deny-gate (нет deny.toml — восстанови из git: это DoD P1.1)'; $fail++
    } else { Run 'deny-gate' 'deny.toml' { cargo deny check } }
}
# routes-gate: таблица маршрутов Router (7.3) = список эндпоинтов 7.3 в IMPLEMENTATION_PLAN.md.
# Ловит дрейф «код ↔ план» в обе стороны (маршрут без строки в плане и строка без маршрута) +
# правило 4: запрещённые пути (start/pause/...) не должны быть зарегистрированы вовсе. План читается
# только между маркерами routes-gate:begin/end (строки GET/POST/FORBID) — проза не влияет.
# Нет endpoints.rs (клон до 7.3) → SKIP с причиной; есть файл, но нет маркеров/роутера → FAIL (§4: не молчать).
if (Want 'routes-gate') {
if (!(Test-Path crates\studio-api\src\endpoints.rs)) { Write-Host 'SKIP routes-gate (нет crates\studio-api\src\endpoints.rs — 7.3 не достигнута)'; $skip++ }
else {
    $rgCode = Get-Content crates\studio-api\src\endpoints.rs -Raw
    $rgPlan = if (Test-Path IMPLEMENTATION_PLAN.md) { Get-Content IMPLEMENTATION_PLAN.md -Raw } else { '' }
    $rgCodeRoutes = @(); $rgProblems = @()
    $rgFnAt = $rgCode.IndexOf('pub fn router(')
    if ($rgFnAt -ge 0) {
        $rgFn = $rgCode.Substring($rgFnAt); $rgClose = $rgFn.IndexOf("`n}")
        if ($rgClose -ge 0) { $rgFn = $rgFn.Substring(0, $rgClose) }
        foreach ($m in [regex]::Matches($rgFn, '\.(get|post)\("(/api/[^"]*)"')) { $rgCodeRoutes += $m.Groups[1].Value.ToUpper() + ' ' + $m.Groups[2].Value }
    }
    $rgBegin = $rgPlan.IndexOf('routes-gate:begin'); $rgEnd = $rgPlan.IndexOf('routes-gate:end')
    $rgPlanRoutes = @(); $rgForbidden = @()
    if ($rgBegin -ge 0 -and $rgEnd -gt $rgBegin) {
        foreach ($rgLine in ($rgPlan.Substring($rgBegin, $rgEnd - $rgBegin) -split "`n")) {
            $rgL = $rgLine.Trim(); $rgMethod = ''; $rgRest = ''
            if ($rgL -match '^GET\s+(.+)$') { $rgMethod = 'GET'; $rgRest = $Matches[1] }
            elseif ($rgL -match '^POST\s+(.+)$') { $rgMethod = 'POST'; $rgRest = $Matches[1] }
            elseif ($rgL -match '^FORBID\s+(.+)$') { $rgMethod = 'FORBID'; $rgRest = $Matches[1] }
            else { continue }
            foreach ($m in [regex]::Matches($rgRest, '/api/[A-Za-z0-9/_\-]*(?:\{[^}]+\})?')) {
                $rgTok = $m.Value; $rgOnes = @()
                if ($rgTok -match '^(.+)\{([^}]+)\}$') { $rgPre = $Matches[1]; foreach ($rgI in $Matches[2].Split(',')) { $rgOnes += $rgPre + $rgI.Trim() } }
                elseif ($rgTok -match '^/api/[A-Za-z0-9/_\-]+$') { $rgOnes += $rgTok }
                foreach ($rgOne in $rgOnes) { if ($rgMethod -eq 'FORBID') { $rgForbidden += $rgOne } else { $rgPlanRoutes += "$rgMethod $rgOne" } }
            }
        }
    }
    $rgPlanSet = @($rgPlanRoutes | Sort-Object -Unique); $rgCodeSet = @($rgCodeRoutes | Sort-Object -Unique)
    if (!(Test-Path IMPLEMENTATION_PLAN.md)) { $rgProblems += 'нет IMPLEMENTATION_PLAN.md — сверять не с чем' }
    elseif ($rgBegin -lt 0 -or $rgEnd -le $rgBegin) { $rgProblems += 'в IMPLEMENTATION_PLAN.md нет маркеров routes-gate:begin/end' }
    if ($rgFnAt -lt 0) { $rgProblems += 'в endpoints.rs нет pub fn router(' }
    foreach ($rgR in $rgPlanSet) { if ($rgCodeSet -notcontains $rgR) { $rgProblems += "в плане есть, в Router нет: $rgR" } }
    foreach ($rgR in $rgCodeSet) { if ($rgPlanSet -notcontains $rgR) { $rgProblems += "в Router есть, в плане нет: $rgR" } }
    foreach ($rgR in $rgCodeSet) { $rgP = ($rgR -split ' ')[1]; if ($rgForbidden -contains $rgP) { $rgProblems += "запрещённый правилом 4 маршрут зарегистрирован: $rgR" } }
    if ($rgProblems.Count) { Write-Host "FAIL routes-gate ($($rgProblems.Count)) — сверка IMPLEMENTATION_PLAN.md (7.3) ↔ endpoints.rs"; foreach ($rgP in $rgProblems) { Write-Host "  - $rgP" }; $fail++ }
    else { Write-Host "PASS routes-gate ($($rgCodeSet.Count) маршрутов = план: $(@($rgCodeSet | Where-Object { $_ -like 'GET *' }).Count) GET + $(@($rgCodeSet | Where-Object { $_ -like 'POST *' }).Count) POST; запрещённых нет)" }
}
}
# manifest-gate (AIS 2.0, фаза 0.10; полная JSON Schema — фаза 2.7): все plugins/**/manifest.json —
# валидный JSON-объект с полями manifest_version (число 2), id, version, provides (непустой;
# provides.capabilities — непустой массив). Нет каталога plugins/ или 0 манифестов — PASS
# «0 манифестов» (реальная проверка пустого множества, не заглушка).
if (Want 'manifest-gate') {
    try {
        $mfFiles = @(Get-ChildItem -Path plugins -Recurse -Filter manifest.json -File -ErrorAction SilentlyContinue)
        if (!(Test-Path -LiteralPath 'plugins' -PathType Container)) { Write-Host 'PASS manifest-gate (0 манифестов: каталог plugins/ ещё не создан)' }
        elseif ($mfFiles.Count -eq 0) { Write-Host 'PASS manifest-gate (0 манифестов: в plugins/ нет manifest.json)' }
        else {
            $mfBad = @()
            foreach ($f in $mfFiles) {
                try { $mf = Get-Content -LiteralPath $f.FullName -Raw -Encoding utf8 | ConvertFrom-Json -ErrorAction Stop }
                catch { $mfBad += "$($f.FullName): не JSON ($($_.Exception.Message))"; continue }
                if ($null -eq $mf -or $mf -isnot [System.Management.Automation.PSCustomObject]) { $mfBad += "$($f.FullName): корень манифеста должен быть объектом"; continue }
                $names = @($mf.PSObject.Properties.Name)
                foreach ($req in @('manifest_version','id','version','provides')) {
                    if ($names -cnotcontains $req) { $mfBad += "$($f.FullName): нет обязательного поля $req" }
                }
                if ($names -ccontains 'manifest_version') {
                    $mv = $mf.manifest_version
                    $isNum = ($mv -is [int]) -or ($mv -is [long]) -or ($mv -is [double]) -or ($mv -is [decimal])
                    if (!$isNum -or [double]$mv -ne 2.0) { $mfBad += "$($f.FullName): manifest_version=$mv, ожидается число 2" }
                }
                if ($names -ccontains 'id' -and "$($mf.id)".Trim() -eq '') { $mfBad += "$($f.FullName): поле id пустое" }
                if ($names -ccontains 'version' -and "$($mf.version)".Trim() -eq '') { $mfBad += "$($f.FullName): поле version пустое" }
                if ($names -ccontains 'provides') {
                    $pv = $mf.provides
                    if ($null -eq $pv -or ($pv -is [array] -and $pv.Count -eq 0) -or ($pv -is [string] -and $pv.Trim() -eq '')) { $mfBad += "$($f.FullName): provides пуст" }
                    elseif ($pv -isnot [System.Management.Automation.PSCustomObject]) { $mfBad += "$($f.FullName): provides должен быть объектом" }
                    else {
                        $pvNames = @($pv.PSObject.Properties.Name)
                        if ($pvNames -cnotcontains 'capabilities') { $mfBad += "$($f.FullName): provides.capabilities отсутствует" }
                        elseif ($pv.capabilities -isnot [array]) { $mfBad += "$($f.FullName): provides.capabilities должен быть массивом" }
                        elseif (@($pv.capabilities).Count -eq 0) { $mfBad += "$($f.FullName): provides.capabilities пуст" }
                    }
                }
            }
            if ($mfBad.Count) { Write-Host "FAIL manifest-gate ($($mfBad.Count))"; foreach ($b in $mfBad) { Write-Host "  - $b" }; $fail++ }
            else { Write-Host "PASS manifest-gate ($($mfFiles.Count) манифестов валидны)" }
        }
    } catch { Write-Host "FAIL manifest-gate (исключение: $($_.Exception.Message))"; $fail++ }
}
# vendor-gate (AIS 2.0, фаза 0.11; полный запрет — фаза 3.5): в дефолтах нет абсолютных путей.
# Baseline-allowlist — текущее число строк с D:\ или C:\ (без учёта регистра, вне target/)
# в crates/**/*.rs: 280 на 2026-12-25 (регистрозависимо rg — 274).
# Рост = FAIL; цель фазы 3 — 0.
$vendorBaseline = 280
if (Want 'vendor-gate') {
    try {
        $vHits = @(Get-ChildItem -Path crates -Recurse -Filter *.rs -File -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -notmatch '[\\/]target[\\/]' } |
            Select-String -Pattern 'D:\\|C:\\')
        if ($vHits.Count -gt $vendorBaseline) {
            Write-Host "FAIL vendor-gate ($($vHits.Count) строк с D:\ или C:\ > baseline $vendorBaseline)"
            foreach ($v in ($vHits | Select-Object -First 10)) { Write-Host "  - $($v.Path):$($v.LineNumber)" }
            $fail++
        } else { Write-Host "PASS vendor-gate ($($vHits.Count) <= baseline $vendorBaseline; цель фазы 3 — 0)" }
    } catch { Write-Host "FAIL vendor-gate (исключение: $($_.Exception.Message))"; $fail++ }
}
# crypto-gate (AIS 2.0, фаза 0.12; рабочая проверка — фаза 8.9): целостность встроенных правил по
# crates/studio-crypto/data/integrity.json: {"files":[{"path":"data/...","sha256":"<64 hex>"}]},
# path — относительно crates/studio-crypto и только внутри data/ (без `..`). Каждый файл каталога
# data/ (кроме integrity.json) обязан быть в списке. Нет манифеста и нет файлов — PASS «0 правил»;
# файлы без манифеста, пустой/null/битый манифест, лишний/недостающий файл — FAIL.
if (Want 'crypto-gate') {
    try {
        $cgRoot = 'crates\studio-crypto'
        $cgRootAbs = [System.IO.Path]::GetFullPath((Join-Path (Get-Location).Path $cgRoot))
        $cgDataAbs = [System.IO.Path]::GetFullPath((Join-Path $cgRootAbs 'data'))
        $cgData = Join-Path $cgRoot 'data'
        $cgIndex = Join-Path $cgData 'integrity.json'
        $cgIndexFull = [System.IO.Path]::GetFullPath((Join-Path (Get-Location).Path $cgIndex))
        $cgDataFiles = @(Get-ChildItem -LiteralPath $cgData -Recurse -File -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -ne $cgIndexFull })
        if (!(Test-Path -LiteralPath $cgIndex -PathType Leaf)) {
            if ($cgDataFiles.Count -gt 0) {
                Write-Host "FAIL crypto-gate (в $cgData есть $($cgDataFiles.Count) файлов, но нет манифеста $cgIndex)"
                $fail++
            } else { Write-Host 'PASS crypto-gate (0 встроенных правил: crates\studio-crypto\data\integrity.json ещё не создан)' }
        } else {
            $cgBad = @(); $cgCount = 0; $cg = $null; $cgText = ''
            try { $cgText = Get-Content -LiteralPath $cgIndex -Raw -Encoding utf8 -ErrorAction Stop }
            catch { $cgBad += "integrity.json не читается: $($_.Exception.Message)" }
            if ($cgBad.Count -eq 0) {
                if ([string]::IsNullOrWhiteSpace($cgText)) { $cgBad += 'integrity.json пуст' }
                else {
                    try { $cg = $cgText | ConvertFrom-Json -ErrorAction Stop }
                    catch { $cgBad += "integrity.json не парсится: $($_.Exception.Message)" }
                }
            }
            if ($cgBad.Count -eq 0) {
                if ($null -eq $cg -or $cg -isnot [System.Management.Automation.PSCustomObject]) {
                    $cgBad += 'integrity.json: корень должен быть объектом (не null/массив)'
                } elseif (@($cg.PSObject.Properties.Name) -cnotcontains 'files') {
                    $cgBad += 'integrity.json: нет поля files'
                } elseif ($cg.files -isnot [array] -or @($cg.files).Count -eq 0) {
                    $cgBad += 'integrity.json: files — непустой массив обязателен'
                } else {
                    $cgListed = @()
                    foreach ($entry in @($cg.files)) {
                        $rel = ''; $sha = ''
                        if ($entry -is [System.Management.Automation.PSCustomObject]) {
                            $en = @($entry.PSObject.Properties.Name)
                            if ($en -ccontains 'path') { $rel = "$($entry.path)".Trim().Replace('/','\') }
                            if ($en -ccontains 'sha256') { $sha = "$($entry.sha256)".Trim() }
                        }
                        if ($rel -eq '') { $cgBad += 'integrity.json: запись без path'; continue }
                        if ($rel -match '(^|[\\/])\.\.([\\/]|$)' -or $rel -match '^[\\/]' -or $rel -match '^[A-Za-z]:') { $cgBad += "$rel`: путь вне data/"; continue }
                        if ($sha -notmatch '^[0-9a-fA-F]{64}$') { $cgBad += "$rel`: sha256 не 64 hex"; continue }
                        $target = [System.IO.Path]::GetFullPath((Join-Path $cgRoot $rel))
                        if (!$target.StartsWith($cgDataAbs + '\', [System.StringComparison]::OrdinalIgnoreCase)) { $cgBad += "$rel`: путь вне $cgData"; continue }
                        $cgListed += [System.IO.Path]::GetRelativePath($cgRootAbs, $target)
                        if (!(Test-Path -LiteralPath $target -PathType Leaf)) { $cgBad += "$rel`: файл отсутствует"; continue }
                        try { $actual = (Get-FileHash -LiteralPath $target -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() }
                        catch { $cgBad += "$rel`: не удалось прочитать ($($_.Exception.Message))"; continue }
                        $cgCount++
                        if ($actual -ne $sha.ToLowerInvariant()) { $cgBad += "$rel`: sha256 $actual != $sha" }
                    }
                    foreach ($f in $cgDataFiles) {
                        $rel = [System.IO.Path]::GetRelativePath($cgRootAbs, $f.FullName)
                        if ($cgListed -inotcontains $rel) { $cgBad += "$rel`: файл не указан в integrity.json" }
                    }
                }
            }
            if ($cgBad.Count) { Write-Host "FAIL crypto-gate ($($cgBad.Count))"; foreach ($b in $cgBad) { Write-Host "  - $b" }; $fail++ }
            else { Write-Host "PASS crypto-gate ($cgCount файлов, sha256 совпадает)" }
        }
    } catch { Write-Host "FAIL crypto-gate (исключение: $($_.Exception.Message))"; $fail++ }
}
# calc-test-gate (AIS 2.0, фаза 0.13; рабочий гейт — фаза 4.8): тесты studio-calc.
if (Want 'calc-test-gate') {
    if (!(Test-Path 'crates\studio-calc\Cargo.toml')) { Write-Host 'FAIL calc-test-gate (нет crates\studio-calc — фаза 0.8 не выполнена)'; $fail++ }
    else { Run 'calc-test-gate' 'crates\studio-calc\Cargo.toml' { cargo test -p studio-calc } }
}
$inlineSw.Stop()
$gateDurations['inline'] = [math]::Round([math]::Max(0, $inlineSw.Elapsed.TotalSeconds - ([double](($gateDurations.Values | Measure-Object -Sum).Sum) - $inlineRunBase)), 2)
# e2e-гейт фазы 7 (7.7): HTTP + MCP + ACP в одном прогоне на живом демоне — свой временный AiRoot,
# свой порт, свой exe (очередь и порт 8191 владельца не трогаются). Скрипт — harness\e2e-phase7.ps1.
if (Want 'e2e-phase7') {
if (-not (Test-Path harness\e2e-phase7.ps1)) { Write-Host 'SKIP e2e-phase7 (нет harness\e2e-phase7.ps1 — 7.7 не достигнута)'; $skip++ }
elseif (-not (Test-Path .\target\release\ais.exe)) { Write-Host 'FAIL e2e-phase7 (exe не собран — смотри build-гейт выше)'; $fail++ }
else { Run 'e2e-phase7' 'harness\e2e-phase7.ps1' { pwsh -NoProfile -ExecutionPolicy Bypass -File harness\e2e-phase7.ps1 } }
}
} catch {
    # Любое необработанное исключение внутри гейтов = FAIL, а не молчаливый зелёный итог.
    Write-Host "FAIL verify (необработанное исключение: $($_.Exception.Message))"
    $fail++
} finally {
    # Лок снимается на любом выходе из гейтов (успех/красный/исключение).
    Remove-Item $lockPath -Force -ErrorAction SilentlyContinue
}
# Итог длительностей (шаг 0): только реально выполнявшиеся гейты, в порядке $knownGates + inline;
# формат F2 инвариантный — запятая локали не должна ломать вид «1.23s» для парсеров/глаза по логу.
$durParts = foreach ($g in @($knownGates) + @('inline')) { if ($gateDurations.Contains($g)) { "$g=$($gateDurations[$g].ToString('F2', [System.Globalization.CultureInfo]::InvariantCulture))s" } }
$durLine = "gate durations: $($durParts -join ' ')"
Write-Host $durLine; $durLine | Out-File -Append -Encoding utf8 logs\verify.log
# Счётчик красных прогонов подряд (review_loops п.8): считает машина в logs\red_streak.json, а не память агента между свежими Ralph-процессами.
if ($Only -and $skip -gt 0) {
    Write-Host "FAIL -Only: пропущено запрошенных проверок $skip"
    $fail++
}
$streak = 0
if (Test-Path logs\red_streak.json) { try { $streak = [int]((Get-Content logs\red_streak.json -Raw | ConvertFrom-Json).streak) } catch { $streak = 0 } }
if ($fail -gt 0) { $streak++ } else { $streak = 0 }
"{""streak"": $streak}" | Set-Content logs\red_streak.json -Encoding utf8
if ($streak -ge 3) { Write-Host "RED-BLOCK: $streak красных прогонов подряд — эскалация тимлиду: смена подхода или docs/deferred.md (review_loops п.8)"; exit 2 }
if ($fail -gt 0) { Write-Host "RED: $fail"; exit 1 }
if ($skip -gt 0) { Write-Host "INCOMPLETE (пропущено $skip)"; exit 1 }
Write-Host "GREEN (вне выбора $excluded)"
exit 0
