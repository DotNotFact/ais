# Селф-тест mr-train.ps1 (AIS-10, срез 4): поток на временном репозитории с фейковым verify.
#
# Что проверяется: start создаёт ветку от master; второй start отклоняется (одна задача — один MR);
# зелёный verify → merge в master + строка журнала (verdict=green, хеши base/head/merge);
# красный verify → ветка НЕ мержится, в журнал verdict=red; журнал append-only (первая строка
# не меняется); finish вне ветки задачи отклоняется; журнал по умолчанию — aiRoot\data\.
# Реальный репозиторий и реальные гейты не затрагиваются: всё во временном каталоге, verify —
# фейковый. Запуск: pwsh harness\mr-train-selftest.ps1 (exit 0 — всё зелёное).
param()
$ErrorActionPreference = 'Stop'
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }
$script:fail = 0
function Check([bool]$cond, [string]$name) {
    if ($cond) { Write-Host "PASS $name" } else { Write-Host "FAIL $name"; $script:fail++ }
}
function Run-MrTrain([string[]]$MrArgs) {
    # Выходной поток дочернего pwsh гасим (иначе он смешается с кодом возврата); сообщения
    # mr-train — Write-Host, они видны и через пайп.
    & pwsh -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'mr-train.ps1') @MrArgs | Out-Null
    return $LASTEXITCODE
}

$work = Join-Path ([System.IO.Path]::GetTempPath()) ("mr-train-selftest-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
$repo = Join-Path $work 'repo'
$journal = Join-Path $work 'journal.jsonl'
try {
    # Временный репозиторий с master и первым коммитом.
    New-Item -ItemType Directory -Path $repo | Out-Null
    & git init -b master $repo 2>&1 | Out-Null
    & git -C $repo config user.name 'mr-train-selftest'
    & git -C $repo config user.email 'selftest@local'
    Set-Content (Join-Path $repo 'README.md') "# mr-train selftest" -Encoding utf8
    & git -C $repo add -A | Out-Null
    & git -C $repo commit -m 'init' | Out-Null
    $master0 = (& git -C $repo rev-parse master).Trim()

    # Фейковый verify: зелёный и красный.
    $green = Join-Path $work 'verify-green.ps1'
    $red = Join-Path $work 'verify-red.ps1'
    Set-Content $green 'exit 0' -Encoding utf8
    Set-Content $red "Write-Host 'FAIL fake-gate'`nexit 1" -Encoding utf8

    # 1. start: ветка task/T1 от master.
    $code = Run-MrTrain @('-Task', 'T1', '-Phase', 'start', '-Root', $repo, '-Journal', $journal)
    Check ($code -eq 0) 'start: exit 0'
    $br = (& git -C $repo branch --show-current).Trim()
    Check ($br -eq 'task/T1') "start: ветка task/T1 создана (сейчас на $br)"

    # 2. Второй start той же задачи отклоняется (одна задача — один MR).
    $code = Run-MrTrain @('-Task', 'T1', '-Phase', 'start', '-Root', $repo, '-Journal', $journal)
    Check ($code -eq 1) 'start: второй start отклонён (exit 1)'

    # 3. Коммит на ветке + зелёный finish: merge в master + строка журнала.
    Set-Content (Join-Path $repo 'change.txt') 'change' -Encoding utf8
    & git -C $repo add -A | Out-Null
    & git -C $repo commit -m 'T1: change' | Out-Null
    $head1 = (& git -C $repo rev-parse 'task/T1').Trim()
    $code = Run-MrTrain @('-Task', 'T1', '-Phase', 'finish', '-Root', $repo, '-VerifyScript', $green, '-Journal', $journal)
    Check ($code -eq 0) 'finish green: exit 0'
    $masterNow = (& git -C $repo rev-parse master).Trim()
    Check ($masterNow -ne $master0) 'finish green: master сдвинулся'
    & git -C $repo merge-base --is-ancestor 'task/T1' master | Out-Null
    Check ($LASTEXITCODE -eq 0) 'finish green: ветка смержена в master'
    Check (Test-Path $journal) 'журнал создан'
    $lines = @(Get-Content $journal)
    Check ($lines.Count -eq 1) "журнал: 1 строка (получено $($lines.Count))"
    $e1 = $lines[0] | ConvertFrom-Json
    Check (($e1.verdict -eq 'green') -and ($e1.task -eq 'T1') -and ($e1.branch -eq 'task/T1')) 'журнал: verdict=green, task, branch'
    Check (($e1.base -eq $master0) -and ($e1.head -eq $head1) -and ($e1.merge)) 'журнал: хеши base/head/merge'
    $line1 = $lines[0]

    # 4. Красный finish: ветка НЕ мержится, в журнал verdict=red; журнал append-only.
    $code = Run-MrTrain @('-Task', 'T2', '-Phase', 'start', '-Root', $repo, '-Journal', $journal)
    Check ($code -eq 0) 'T2 start: exit 0'
    Set-Content (Join-Path $repo 'change2.txt') 'change2' -Encoding utf8
    & git -C $repo add -A | Out-Null
    & git -C $repo commit -m 'T2: change' | Out-Null
    $masterBeforeRed = (& git -C $repo rev-parse master).Trim()
    $code = Run-MrTrain @('-Task', 'T2', '-Phase', 'finish', '-Root', $repo, '-VerifyScript', $red, '-Journal', $journal)
    Check ($code -eq 1) 'finish red: exit 1'
    $masterAfterRed = (& git -C $repo rev-parse master).Trim()
    Check ($masterAfterRed -eq $masterBeforeRed) 'finish red: master НЕ сдвинулся'
    $lines = @(Get-Content $journal)
    Check ($lines.Count -eq 2) "журнал: 2 строки (получено $($lines.Count))"
    Check ($lines[0] -eq $line1) 'журнал: append-only — первая строка не изменилась'
    $e2 = $lines[1] | ConvertFrom-Json
    Check (($e2.verdict -eq 'red') -and ($e2.task -eq 'T2')) 'журнал: verdict=red, task T2'

    # 5. finish вне ветки задачи отклоняется.
    & git -C $repo checkout master 2>&1 | Out-Null
    $code = Run-MrTrain @('-Task', 'T2', '-Phase', 'finish', '-Root', $repo, '-VerifyScript', $green, '-Journal', $journal)
    Check ($code -eq 1) 'finish вне ветки задачи: отклонён (exit 1)'

    # 6. Журнал по умолчанию: aiRoot\data\mr-train.jsonl (aiRoot — родитель корня репозитория).
    New-Item -ItemType Directory -Path (Join-Path $work 'data') | Out-Null
    $code = Run-MrTrain @('-Task', 'T3', '-Phase', 'start', '-Root', $repo)
    Check ($code -eq 0) 'T3 start (журнал по умолчанию): exit 0'
    Set-Content (Join-Path $repo 'change3.txt') 'change3' -Encoding utf8
    & git -C $repo add -A | Out-Null
    & git -C $repo commit -m 'T3: change' | Out-Null
    $code = Run-MrTrain @('-Task', 'T3', '-Phase', 'finish', '-Root', $repo, '-VerifyScript', $green)
    Check ($code -eq 0) 'T3 finish (журнал по умолчанию): exit 0'
    Check (Test-Path (Join-Path $work 'data\mr-train.jsonl')) 'журнал по умолчанию: aiRoot\data\mr-train.jsonl создан'

    if ($script:fail -eq 0) { Write-Host 'GREEN selftest mr-train' } else { Write-Host "RED selftest mr-train: $($script:fail)" }
} finally {
    Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}
if ($script:fail -eq 0) { exit 0 } else { exit 1 }