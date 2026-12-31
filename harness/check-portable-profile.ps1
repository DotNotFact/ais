#requires -Version 7.0
# AIS #22. Use a trusted ais.exe and a trusted ZIP containing that same build.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$SourceExe,
    [Parameter(Mandatory)][string]$Archive,
    [Parameter(Mandatory)][string]$EvidenceRoot,
    [ValidateRange(1, 600)][int]$TimeoutSeconds = 30
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'Запустите проверку на Windows.' }

$evidenceParent = Get-Item -LiteralPath $EvidenceRoot
if ($evidenceParent -isnot [System.IO.DirectoryInfo]) {
    throw 'EvidenceRoot должен указывать на существующий каталог для пробных данных.'
}
$work = Join-Path $evidenceParent.FullName "ais-p01-$([guid]::NewGuid().ToString('N'))"
$fixture = Join-Path $work 'проба профиля'
$sourceLayout = Join-Path $fixture 'из исходников'
$zipLayout = Join-Path $fixture 'из архива/app'
$storage = Join-Path $fixture 'общее хранилище'
$workingDirectory = Join-Path $fixture 'рабочий каталог'
$systemPath = [Environment]::SystemDirectory
New-Item -ItemType Directory -Path $work | Out-Null

function Invoke-Plugins([string]$Exe, [string]$Run) {
    $start = [System.Diagnostics.ProcessStartInfo]::new($Exe, 'plugins')
    $start.WorkingDirectory = $workingDirectory
    $start.UseShellExecute = $false
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.StandardOutputEncoding = [System.Text.Encoding]::UTF8
    $start.StandardErrorEncoding = [System.Text.Encoding]::UTF8
    $start.Environment['PATH'] = $systemPath
    foreach ($name in 'APPDATA', 'LOCALAPPDATA', 'USERPROFILE', 'HOME', 'TEMP', 'TMP') {
        $start.Environment[$name] = $workingDirectory
    }
    $process = [System.Diagnostics.Process]::Start($start)
    try {
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        $timedOut = -not $process.WaitForExit($TimeoutSeconds * 1000)
        if ($timedOut) {
            $process.Kill()
            $process.WaitForExit()
        }
        $result = [ordered]@{
            exit_code = $process.ExitCode
            timed_out = $timedOut
            stdout = $stdout.GetAwaiter().GetResult()
            stderr = $stderr.GetAwaiter().GetResult()
        }
        $report.runs[$Run] = $result
        if ($timedOut) { throw "$Run`: превышен таймаут $TimeoutSeconds с." }
        return $result
    } finally {
        $process.Dispose()
    }
}

function Get-FixtureEntries {
    Get-ChildItem -LiteralPath $fixture -Force -Recurse -Name | Sort-Object
}

$report = [ordered]@{
    result = 'FAIL'
    scope = 'Windows CLI profile comparison'
    time_utc = [DateTime]::UtcNow.ToString('o')
    windows_version = [System.Runtime.InteropServices.RuntimeInformation]::OSDescription
    architecture = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
    powershell = $PSVersionTable.PSVersion.ToString()
    child_path = 'Windows system directory only'
    command = 'ais.exe plugins'
    runs = [ordered]@{}
}

try {
    $sourceBin = Join-Path $sourceLayout 'release'
    New-Item -ItemType Directory -Path $sourceBin, $zipLayout, $workingDirectory | Out-Null
    $source = Join-Path $sourceBin 'ais.exe'
    Copy-Item -LiteralPath $SourceExe -Destination $source
    $report.source_exe_sha256 = (Get-FileHash -LiteralPath $source).Hash
    $report.archive_sha256 = (Get-FileHash -LiteralPath $Archive).Hash
    Expand-Archive -LiteralPath $Archive -DestinationPath $zipLayout
    $zipExe = Join-Path $zipLayout 'ais.exe'
    $marker = Get-Item -LiteralPath (Join-Path $zipLayout 'portable.txt') -ErrorAction SilentlyContinue
    if ($marker -isnot [System.IO.FileInfo] -or $marker.Length -ne 0) {
        throw 'Ожидался пустой portable.txt рядом с ais.exe в ZIP.'
    }
    $report.zip_exe_sha256 = (Get-FileHash -LiteralPath $zipExe).Hash
    if ($report.source_exe_sha256 -cne $report.zip_exe_sha256) {
        throw 'SHA-256 ais.exe различается. Возьмите ZIP, собранный из проверяемого exe.'
    }

    $variants = [ordered]@{
        source = @{ exe = $source; profile = Join-Path $sourceLayout 'settings.json' }
        zip = @{ exe = $zipExe; profile = Join-Path $zipLayout 'settings.json' }
    }
    $cleanEntries = @(Get-FixtureEntries)
    foreach ($name in $variants.Keys) {
        $variant = $variants[$name]
        if (Test-Path -LiteralPath $variant.profile) {
            throw "$name`: нужен чистый экземпляр без settings.json."
        }
        $clean = Invoke-Plugins $variant.exe "$name-clean"
        if ($clean.exit_code -ne 1 -or $clean.stderr -notlike '*хранилище не привязано*' -or
            -not $clean.stderr.Contains($variant.profile, [StringComparison]::OrdinalIgnoreCase)) {
            throw "$name`: чистый запуск должен сообщить, где ищет профиль и как выбрать хранилище."
        }
        if (Compare-Object $cleanEntries @(Get-FixtureEntries)) {
            throw "$name`: чистый запуск изменил состав пробного дерева."
        }
    }
    $report.clean_layout_unchanged = $true

    $sample = Join-Path $storage 'data/plugins/p01-sample'
    New-Item -ItemType Directory -Path $sample | Out-Null
    Set-Content -LiteralPath (Join-Path $storage 'data/recipes.json') -Value '[]' -Encoding utf8NoBOM
    @{ key = 'p01-sample'; version = '1'; title = 'Пример P01'; engine = 'none'; prompt = 'текст примера.md' } |
        ConvertTo-Json -Compress | Set-Content -LiteralPath (Join-Path $sample 'plugin.json') -Encoding utf8NoBOM
    Set-Content -LiteralPath (Join-Path $sample 'текст примера.md') -Value 'Пробный текст.' -Encoding utf8NoBOM
    $profile = @{ AiRoot = $storage; ToolPolicy = 'never' } | ConvertTo-Json -Compress

    $report.fixture_profiles = [ordered]@{}
    foreach ($name in $variants.Keys) {
        $variant = $variants[$name]
        Set-Content -LiteralPath $variant.profile -Value $profile -Encoding utf8NoBOM
        $before = (Get-FileHash -LiteralPath $variant.profile).Hash
        $bound = Invoke-Plugins $variant.exe "$name-bound"
        $loaded = Get-Content -LiteralPath $variant.profile -Raw | ConvertFrom-Json
        if ($bound.exit_code -ne 0 -or $bound.stdout -notlike '*p01-sample 1 — Пример P01*' -or
            $bound.stdout -notlike '*проверка: всё на месте*' -or
            $loaded.AiRoot -cne $storage -or $loaded.ToolPolicy -cne 'never') {
            throw "$name`: CLI не прочитал пробный профиль с относительной ссылкой на пример."
        }
        $after = (Get-FileHash -LiteralPath $variant.profile).Hash
        $repeat = Invoke-Plugins $variant.exe "$name-repeat"
        if ($repeat.exit_code -ne $bound.exit_code -or $repeat.stdout -cne $bound.stdout -or
            $repeat.stderr -cne $bound.stderr -or $after -cne (Get-FileHash -LiteralPath $variant.profile).Hash) {
            throw "$name`: повторный запуск изменил ответ или пробный профиль."
        }
        $report.fixture_profiles[$name] = @{ initial_sha256 = $before; loaded_sha256 = $after }
    }
    foreach ($path in 'data/logs', 'data/runs') {
        if (-not (Test-Path -LiteralPath (Join-Path $storage $path) -PathType Container)) {
            throw "Привязанный профиль не создал $path в пробном хранилище."
        }
    }
    if ($report.runs['source-bound'].stdout -cne $report.runs['zip-bound'].stdout -or
        $report.runs['source-bound'].stderr -cne $report.runs['zip-bound'].stderr -or
        $report.fixture_profiles.source.loaded_sha256 -cne $report.fixture_profiles.zip.loaded_sha256) {
        throw 'Профили или вывод CLI различаются при одинаковом хранилище.'
    }
    $report.result = 'PASS'
} catch {
    $report.error = $_.Exception.Message
    [Console]::Error.WriteLine($report.error)
} finally {
    $reportPath = Join-Path $work 'report.json'
    $report | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $reportPath -Encoding utf8NoBOM
    Write-Output "$($report.result) — $reportPath"
}

if ($report.result -ne 'PASS') { exit 1 }
