# mr-train.ps1 — локальный MR-поток без remote (AIS-10, plans/08: «одна задача — один MR»).
#
# Правило владельца «одна задача — один MR» сохраняется ЛОКАЛЬНО: задача получает свою ветку
# от master, ветка мержится в master только после зелёного verify (harness\verify.ps1 —
# существующие гейты), а каждый прогон пишется в append-only журнал (data\mr-train.jsonl:
# задача, ветка, хеши, вердикт гейтов). Никуда НЕ пушится: у репозитория нет remote, а создание
# remote = пуш — запрещено правилом владельца «не пушить без моего слова» (13.12).
#
# Использование:
#   pwsh harness\mr-train.ps1 -Task AIS-10 -Phase start    # ветка task/<Task> от master
#   ... (правка и коммиты на ветке) ...
#   pwsh harness\mr-train.ps1 -Task AIS-10 -Phase finish   # verify → merge в master + журнал
#
# Параметры:
#   -Task         id задачи (ветка task/<Task>, поле журнала).
#   -Phase        start — создать ветку от master; finish — verify + merge в master.
#   -Root         корень репозитория (по умолчанию — репозиторий скрипта). Нужен селф-тесту.
#   -VerifyScript скрипт verify (по умолчанию <Root>\harness\verify.ps1). Нужен селф-тесту.
#   -Journal      путь журнала (по умолчанию <aiRoot>\data\mr-train.jsonl, где aiRoot — родитель
#                 корня репозитория; если data\ нет — <Root>\data\mr-train.jsonl).
#
# Коды выхода: 0 — успех; 1 — отказ (грязное дерево / ветка есть / красный verify / конфликт);
# 2 — ошибка использования.
param(
    [Parameter(Mandatory)][string]$Task,
    [Parameter(Mandatory)][ValidateSet('start', 'finish')][string]$Phase,
    [string]$Root,
    [string]$VerifyScript,
    [string]$Journal
)
$ErrorActionPreference = 'Stop'
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }
if (-not $Root) { $Root = Split-Path $PSScriptRoot -Parent }
if (-not (Test-Path (Join-Path $Root '.git'))) { Write-Host "mr-train: $Root — не корень репозитория (.git не найден)"; exit 2 }
Set-Location $Root
if ($Task -notmatch '^[A-Za-z0-9._-]+$') { Write-Host "mr-train: недопустимый id задачи «$Task» (буквы/цифры/._-)"; exit 2 }
$branch = "task/$Task"

# Хеш ревизии или $null (без падения на отсутствующей ветке).
function Git-Hash([string]$rev) {
    $h = & git rev-parse --verify --quiet "$rev^{commit}" 2>$null
    if ($LASTEXITCODE -ne 0 -or -not $h) { return $null }
    return "$h".Trim()
}

# Грязное дерево мешает чистому MR: отслеживаемые правки — отказ; неотслеживаемые файлы
# (логи harness и пр.) не мешают.
function Assert-CleanTree([string]$where) {
    $dirty = @(git status --porcelain | Where-Object { $_ -notmatch '^\?\?' })
    if ($dirty.Count) {
        Write-Host "mr-train ($where): в дереве незакоммиченные изменения ($($dirty.Count) файлов) — закоммить или спрячь (stash)"
        exit 1
    }
}

# --- start: ветка от master ------------------------------------------------------------------
if ($Phase -eq 'start') {
    if (-not (Git-Hash 'master')) { Write-Host 'mr-train: нет ветки master — ветвиться не от чего'; exit 2 }
    Assert-CleanTree 'start'
    & git rev-parse --verify --quiet $branch | Out-Null
    if ($LASTEXITCODE -eq 0) {
        Write-Host "mr-train: ветка $branch уже существует — одна задача, один MR (сначала заверши текущую: -Phase finish)"
        exit 1
    }
    & git checkout -b $branch master
    if ($LASTEXITCODE -ne 0) { Write-Host "mr-train: не удалось создать ветку $branch"; exit 1 }
    Write-Host "mr-train: ветка $branch создана от master — правь и коммить, затем: pwsh harness\mr-train.ps1 -Task $Task -Phase finish"
    exit 0
}

# --- finish: verify → merge в master + журнал --------------------------------------------------
$cur = (& git branch --show-current).Trim()
if ($cur -ne $branch) { Write-Host "mr-train: finish выполняется на ветке $branch (сейчас на $cur)"; exit 1 }
Assert-CleanTree 'finish'
& git merge-base --is-ancestor $branch master 2>$null | Out-Null
if ($LASTEXITCODE -eq 0) {
    Write-Host "mr-train: ветка $branch уже смержена в master — одна задача, один MR"
    exit 1
}

$base = Git-Hash 'master'
$head = Git-Hash $branch
if (-not $VerifyScript) { $VerifyScript = Join-Path $Root 'harness\verify.ps1' }
if (-not (Test-Path $VerifyScript)) { Write-Host "mr-train: скрипт verify не найден: $VerifyScript"; exit 2 }

Write-Host "== mr-train: verify на ветке $branch (полный приёмочный гейт)"
& pwsh -NoProfile -ExecutionPolicy Bypass -File $VerifyScript
$verifyExit = $LASTEXITCODE

# Журнал (append-only): задача, ветка, хеши, вердикт гейтов. Путь — по умолчанию в data\ студии.
if (-not $Journal) {
    $aiRoot = Split-Path $Root -Parent
    $dataDir = Join-Path $aiRoot 'data'
    if (Test-Path $dataDir) { $Journal = Join-Path $dataDir 'mr-train.jsonl' }
    else { $Journal = Join-Path $Root 'data\mr-train.jsonl' }
}
$journalDir = Split-Path $Journal -Parent
if (-not (Test-Path $journalDir)) { New-Item -ItemType Directory -Path $journalDir -Force | Out-Null }

function Add-MrTrainJournal([string]$verdict, [string]$mergeHash) {
    $entry = [ordered]@{
        ts          = (Get-Date).ToString('yyyy-MM-ddTHH:mm:sszzz')
        task        = $Task
        branch      = $branch
        base        = $base
        head        = $head
        merge       = $mergeHash
        verdict     = $verdict
        verify_exit = $verifyExit
    }
    ($entry | ConvertTo-Json -Compress) | Add-Content -Path $Journal -Encoding utf8
    Write-Host "mr-train: журнал — $Journal"
}

if ($verifyExit -ne 0) {
    # Без зелёного verify ветка НЕ мержится (правило владельца). Красный вердикт — в журнал.
    Add-MrTrainJournal 'red' $null
    Write-Host "mr-train: verify красный (exit $verifyExit) — ветка $branch НЕ смержена; почини и повтори -Phase finish"
    exit 1
}

& git checkout master
if ($LASTEXITCODE -ne 0) { Write-Host 'mr-train: не удалось переключиться на master'; exit 1 }
& git merge --no-ff $branch -m "mr-train: $Task — $branch -> master"
if ($LASTEXITCODE -ne 0) {
    & git merge --abort 2>$null | Out-Null
    Add-MrTrainJournal 'conflict' $null
    Write-Host "mr-train: конфликт мержа (master ушёл вперёд) — мерж отменён, ветка $branch сохранена"
    exit 1
}
$mergeHash = Git-Hash 'HEAD'
Add-MrTrainJournal 'green' $mergeHash
Write-Host "mr-train: $branch смержена в master (merge $mergeHash) — MR задачи $Task завершён локально; пуш не выполнялся (правило владельца)"
exit 0