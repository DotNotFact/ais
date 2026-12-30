# Run the CLI from a trusted ZIP that has already passed tools/package_portable.py.
param(
    [Parameter(Mandatory)][string]$Archive,
    [Parameter(Mandatory)][string]$Manifest,
    [Parameter(Mandatory)][string]$TemporaryRoot
)

$ErrorActionPreference = 'Stop'
python -B (Join-Path $PSScriptRoot '../tools/package_portable.py') verify $Archive $Manifest
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$work = Join-Path (Resolve-Path -LiteralPath $TemporaryRoot) "ais-portable-smoke-$([guid]::NewGuid().ToString('N'))"
$app = Join-Path $work 'app'
$storage = Join-Path $work 'storage'
Expand-Archive -LiteralPath $Archive -DestinationPath $app
New-Item -ItemType Directory -Path (Join-Path $storage 'data') -Force | Out-Null
# The portable marker selects settings.json next to the executable.
(@{ AiRoot = $storage } | ConvertTo-Json -Compress) |
    Set-Content -LiteralPath (Join-Path $app 'settings.json') -Encoding utf8NoBOM

$smoke = Start-Process -FilePath (Join-Path $app 'ais.exe') -WorkingDirectory $app `
    -ArgumentList selftest -Wait -PassThru -NoNewWindow
exit $smoke.ExitCode
