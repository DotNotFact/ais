# e2e-гейт фазы 7 (задача 7.7): HTTP + MCP + ACP в ОДНОМ прогоне, на живом демоне.
#
# Зачем: юнит-тесты крейтов гоняют мосты по отдельности (7.3/7.5/7.6). Этот гейт проверяет,
# что три входа студии работают ВМЕСТЕ на одном демоне и одной очереди — как у внешнего клиента.
# Скоуп DoD C.7 «7 API» (мастер-промт:613):
#   - HTTP: /api/health и /api/queue отвечают; POST /api/run БЕЗ Origin → 403 (D-P7-2);
#     с Origin → 200 и id задачи;
#   - MCP: initialize + tools/list; tools/call generate с `text_file` ВНЕ песочницы →
#     isError=true (песочница держит и через мост); рабочий generate → задача в очереди;
 #   - ACP: initialize (protocolVersion «1»), session/new (cwd в песочнице), session/prompt →
 #     end_turn (ToolPolicy = never: разрешения 7.9 — не предмет этого гейта);
#   - очередь на диске: ровно три задачи (HTTP + MCP + ACP), все ждут ▶ владельца
#     (правило 4: ни одна не запущена), id — 8 hex;
#   - после остановки демона сирот нет.
#
# Изоляция: свой временный AiRoot, свой settings.json с DaemonPort = свободный порт,
# свой экземпляр exe. Очередь владельца (D:\AI\app\queue) и порт 8191 НЕ трогаются.
# Запускается из verify.ps1 (Run 'e2e-phase7'); в одиночку — pwsh harness/e2e-phase7.ps1.
# SKIP ≠ PASS: нет exe — FAIL на уровне verify, нет скрипта — явный SKIP.
$ErrorActionPreference = 'Stop'
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }   # UTF-8 для stdout без консоли (MCP 7.8)
$root = Split-Path $PSScriptRoot -Parent; Set-Location $root
$exe = Join-Path $root 'target\release\aistudio-rs.exe'
if (!(Test-Path $exe)) { Write-Host "FAIL e2e-phase7 (нет $exe — сначала cargo build --release)"; exit 1 }

$checks = 0
$bad = @()
function Check([string]$name, [bool]$ok, [string]$detail) {
    $script:checks++
    if ($ok) { Write-Host "  ok   $name" } else { $script:bad += "$name — $detail"; Write-Host "  FAIL $name — $detail" }
}
function Get-Status($resp) {
    # Invoke-WebRequest с -SkipHttpErrorCheck отдаёт любой код; ошибка сети — исключение.
    try { return [int]$resp.StatusCode } catch { return 0 }
}

$tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("studio-e2e-phase7-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
$bin = Join-Path $tmp 'bin'
$aiRoot = Join-Path $tmp 'root'
$proc = $null
try {
    New-Item -ItemType Directory -Force -Path $bin, (Join-Path $aiRoot 'app') | Out-Null
    Copy-Item $exe $bin
    # Свободный порт: слушатель на :0 отдаёт назначенный, затем закрывается (число — в наш конфиг).
    $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
    $listener.Start(); $port = ([System.Net.IPEndPoint]$listener.LocalEndpoint).Port; $listener.Stop()
    $slash = { param($p) $p -replace '\\', '/' }
    # ToolPolicy = never (7.9): e2e проверяет транспорт, а не диалог разрешений — иначе ACP
    # ждал бы ответа клиента на session/request_permission до таймаута и получил бы refusal.
    $settings = @{ AiRoot = (& $slash $aiRoot); DaemonPort = $port; ToolPolicy = 'never' } | ConvertTo-Json -Compress
    # UTF-8 без BOM: с BOM Settings::load тоже справится, но файл должен быть как у владельца.
    [System.IO.File]::WriteAllText((Join-Path $tmp 'settings.json'), $settings, [System.Text.UTF8Encoding]::new($false))
    [System.IO.File]::WriteAllText((Join-Path $aiRoot 'app\recipes.json'),
        '[{ "key": "photo", "engine": "comfy", "kind": "Images" }]', [System.Text.UTF8Encoding]::new($false))
    $outside = Join-Path $tmp 'outside.md'
    [System.IO.File]::WriteAllText($outside, 'файл вне песочницы', [System.Text.UTF8Encoding]::new($false))
    $outsideId = & $slash $outside

    # ── демон: тот же exe, что видит владелец ──
    $proc = Start-Process -FilePath (Join-Path $bin 'aistudio-rs.exe') -ArgumentList '--no-window' `
        -WorkingDirectory $tmp -WindowStyle Hidden -PassThru `
        -RedirectStandardOutput (Join-Path $tmp 'daemon.out') -RedirectStandardError (Join-Path $tmp 'daemon.err')
    $base = "http://127.0.0.1:$port"
    $origin = @{ Origin = $base }
    $up = $false
    for ($i = 0; $i -lt 60 -and -not $up; $i++) {
        try { $h = Invoke-WebRequest -Uri "$base/api/health" -SkipHttpErrorCheck -TimeoutSec 2; $up = ((Get-Status $h) -eq 200) } catch { $up = $false }
        if (-not $up) { Start-Sleep -Milliseconds 250 }
    }
    Check 'демон поднят (/api/health 200)' $up 'демон не ответил за 15 с — смотри daemon.err'
    if (-not $up) { throw 'демон не поднялся' }

    # ── HTTP: чтение, Origin-гейт, постановка ──
    $q = Invoke-WebRequest -Uri "$base/api/queue" -SkipHttpErrorCheck
    Check 'HTTP GET /api/queue → 200' ((Get-Status $q) -eq 200) "код $((Get-Status $q))"

    $noOrigin = Invoke-WebRequest -Uri "$base/api/run" -Method Post -Body '{}' -ContentType 'application/json' -SkipHttpErrorCheck
    Check 'HTTP POST /api/run без Origin → 403 (D-P7-2)' ((Get-Status $noOrigin) -eq 403) "код $((Get-Status $noOrigin))"

    $payload = @{ recipe = 'photo'; topic = 'E2E'; text = 'нормальный текст задачи из HTTP' } | ConvertTo-Json -Compress
    $run = Invoke-WebRequest -Uri "$base/api/run" -Method Post -Body $payload -ContentType 'application/json' -Headers $origin -SkipHttpErrorCheck
    $runJson = $run.Content | ConvertFrom-Json
    $httpId = "$($runJson.id)"
    Check 'HTTP POST /api/run с Origin → 200 + id' `
        (((Get-Status $run) -eq 200) -and ($httpId -match '^[0-9a-f]{8}$')) "код $((Get-Status $run)), id «$httpId»"

    # ── MCP: initialize, tools/list, песочница, рабочая постановка ──
    $mcpIn = @(
        @{ jsonrpc = '2.0'; id = 1; method = 'initialize'; params = @{ protocolVersion = '2025-06-18' } }
        @{ jsonrpc = '2.0'; method = 'notifications/initialized' }
        @{ jsonrpc = '2.0'; id = 2; method = 'tools/list' }
        @{ jsonrpc = '2.0'; id = 3; method = 'tools/call'; params = @{ name = 'generate'; arguments = @{ recipe = 'photo'; group = 'E2E'; text = 'нормальный текст задачи из MCP'; text_file = $outsideId } } }
        @{ jsonrpc = '2.0'; id = 4; method = 'tools/call'; params = @{ name = 'generate'; arguments = @{ recipe = 'photo'; group = 'E2E'; text = 'нормальный текст задачи из MCP' } } }
    ) | ForEach-Object { $_ | ConvertTo-Json -Compress -Depth 8 }
    $mcpInPath = Join-Path $tmp 'mcp.in.jsonl'
    [System.IO.File]::WriteAllLines($mcpInPath, $mcpIn, [System.Text.UTF8Encoding]::new($false))
    $mcp = Start-Process -FilePath (Join-Path $bin 'aistudio-rs.exe') -ArgumentList 'mcp' -WorkingDirectory $tmp `
        -WindowStyle Hidden -PassThru -Wait `
        -RedirectStandardInput $mcpInPath -RedirectStandardOutput (Join-Path $tmp 'mcp.out.jsonl') `
        -RedirectStandardError (Join-Path $tmp 'mcp.err')
    $mcpBy = @{}; $mcpRaw = @{}
    foreach ($line in (Get-Content (Join-Path $tmp 'mcp.out.jsonl') -Encoding utf8)) {
        if (-not $line.Trim()) { continue }
        $m = $line | ConvertFrom-Json
        if ($null -ne $m.id) { $mcpBy["$($m.id)"] = $m; $mcpRaw["$($m.id)"] = $line }
    }
    Check 'MCP initialize → serverInfo ai-studio' `
        ($mcpBy.ContainsKey('1') -and $mcpBy['1'].result.serverInfo.name -eq 'ai-studio') "ответ: $($mcpRaw['1'])"
    $toolNames = @($mcpBy['2'].result.tools | ForEach-Object { "$($_.name)" })
    Check 'MCP tools/list → 17 инструментов (D-P7-5 + голоса/словарь + MCP поверх доменов + free_pc 7.5 + prompt/harness_generate A1 + харнес 7.8)' `
        ($mcpBy.ContainsKey('2') -and ($toolNames -join ',') -eq 'generate,queue_status,cancel,voices_list,voices_add,tts_prepare,dict_add,pc_health,whats_running,recent_files,free_pc,review_create,review_result,prompt_generate,harness_generate,repo_snapshot,verify') "имена: $($toolNames -join ',')"
    Check 'MCP generate с text_file вне песочницы → isError' `
        ($mcpBy.ContainsKey('3') -and $mcpBy['3'].result.isError -eq $true) "ответ: $($mcpRaw['3'])"
    $mcpText = if ($mcpBy.ContainsKey('4')) { "$($mcpBy['4'].result.content[0].text)" } else { '' }
    $mcpId = if ($mcpText -match 'id ([0-9a-f]{8})') { $Matches[1] } else { '' }
    Check 'MCP generate рабочий → задача с id' `
        (($mcpBy.ContainsKey('4')) -and ($mcpBy['4'].result.isError -eq $false) -and ($mcpId -match '^[0-9a-f]{8}$')) "текст: «$mcpText»"
    Check 'MCP вышел штатно (exit 0)' ($mcp.ExitCode -eq 0) "код $($mcp.ExitCode)"

    # ── ACP: initialize (v1), session/new, session/prompt ──
    $acpIn = @(
        @{ jsonrpc = '2.0'; id = 1; method = 'initialize'; params = @{ protocolVersion = '1'; clientCapabilities = @{}; clientInfo = @{ name = 'e2e'; version = '1' } } }
        @{ jsonrpc = '2.0'; id = 2; method = 'session/new'; params = @{ cwd = (& $slash $aiRoot); mcpServers = @() } }
        @{ jsonrpc = '2.0'; id = 3; method = 'session/prompt'; params = @{ sessionId = 'acp-000001'; prompt = @(@{ type = 'text'; text = 'нормальный текст задачи из ACP' }) } }
    ) | ForEach-Object { $_ | ConvertTo-Json -Compress -Depth 8 }
    $acpInPath = Join-Path $tmp 'acp.in.jsonl'
    [System.IO.File]::WriteAllLines($acpInPath, $acpIn, [System.Text.UTF8Encoding]::new($false))
    $acp = Start-Process -FilePath (Join-Path $bin 'aistudio-rs.exe') -ArgumentList 'acp' -WorkingDirectory $tmp `
        -WindowStyle Hidden -PassThru -Wait `
        -RedirectStandardInput $acpInPath -RedirectStandardOutput (Join-Path $tmp 'acp.out.jsonl') `
        -RedirectStandardError (Join-Path $tmp 'acp.err')
    $acpBy = @{}; $acpRaw = @{}
    foreach ($line in (Get-Content (Join-Path $tmp 'acp.out.jsonl') -Encoding utf8)) {
        if (-not $line.Trim()) { continue }
        $m = $line | ConvertFrom-Json
        if ($null -ne $m.id) { $acpBy["$($m.id)"] = $m; $acpRaw["$($m.id)"] = $line }
    }
    Check 'ACP initialize → protocolVersion 1' `
        ($acpBy.ContainsKey('1') -and $acpBy['1'].result.protocolVersion -eq '1') "ответ: $($acpRaw['1'])"
    Check 'ACP session/new → sessionId' `
        ($acpBy.ContainsKey('2') -and "$($acpBy['2'].result.sessionId)" -eq 'acp-000001') "ответ: $($acpRaw['2'])"
    Check 'ACP session/prompt → end_turn' `
        ($acpBy.ContainsKey('3') -and $acpBy['3'].result.stopReason -eq 'end_turn') "ответ: $($acpRaw['3'])"
    Check 'ACP вышел штатно (exit 0)' ($acp.ExitCode -eq 0) "код $($acp.ExitCode)"

    # ── одна очередь на три входа: 3 задачи, все ждут ▶ (правило 4) ──
    $queuePath = Join-Path $aiRoot 'app\queue\queue.json'
    $items = if (Test-Path $queuePath) { @((Get-Content $queuePath -Raw -Encoding utf8 | ConvertFrom-Json).items) } else { @() }
    $ids = @($items | ForEach-Object { "$($_.id)" })
    $waiting = @($items | Where-Object { "$($_.status)" -eq 'waiting' })
    Check 'очередь: 3 задачи (HTTP + MCP + ACP)' ($items.Count -eq 3) "items=$($items.Count): $($ids -join ',')"
    Check 'очередь: все id 8 hex' (@($ids | Where-Object { $_ -match '^[0-9a-f]{8}$' }).Count -eq $ids.Count -and $ids.Count -gt 0) "ids: $($ids -join ',')"
    Check 'очередь: все ждут ▶ владельца (ничего не запущено)' ($waiting.Count -eq $items.Count) "waiting=$($waiting.Count) из $($items.Count)"

    # ── демон пережил три входа ──
    $after = Invoke-WebRequest -Uri "$base/api/health" -SkipHttpErrorCheck
    Check 'демон жив после HTTP+MCP+ACP' ((Get-Status $after) -eq 200) "код $((Get-Status $after))"
}
catch {
    Check 'прогон без исключений' $false "$($_.Exception.Message) (строка $($_.InvocationInfo.ScriptLineNumber))"
}
finally {
    # ── стоп демона и 0 сирот (PID-файл относителен cwd демона) ──
    $pidFile = Join-Path $tmp 'harness\service.pid'
    $daemonPid = $null
    if (Test-Path $pidFile) { $daemonPid = (Get-Content $pidFile -ErrorAction SilentlyContinue | Select-Object -First 1) }
    if ($daemonPid) { & taskkill /PID "$daemonPid".Trim() /F 2>&1 | Out-Null }
    elseif ($proc -and -not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
    Start-Sleep -Milliseconds 500
    $left = @(Get-Process -Name 'aistudio-rs' -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($tmp, [StringComparison]::OrdinalIgnoreCase) })
    Check 'после остановки демона сирот нет' ($left.Count -eq 0) "живые: $($left.Id -join ',')"
    Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
}

if ($bad.Count) {
    Write-Host "FAIL e2e-phase7 ($($bad.Count) из $checks)"
    foreach ($b in $bad) { Write-Host "  - $b" }
    exit 1
}
Write-Host "PASS e2e-phase7 ($checks проверок: HTTP + MCP + ACP на одном демоне)"
exit 0
