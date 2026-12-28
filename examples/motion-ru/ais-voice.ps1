# Invoked by the AIS Film worker only. Offline, fixed script, no user-provided SSML.
param([Parameter(Mandatory)][string]$Destination)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
if ($Destination.StartsWith('\\?\') -and $Destination.Substring(4) -match '^[A-Za-z]:\\') {
    $Destination = $Destination.Substring(4)
}
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$type = [Windows.Media.SpeechSynthesis.SpeechSynthesizer,Windows.Media.SpeechSynthesis,ContentType=WindowsRuntime]
$streamType = [Windows.Media.SpeechSynthesis.SpeechSynthesisStream,Windows.Media.SpeechSynthesis,ContentType=WindowsRuntime]
$task = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Length -eq 1 -and
    $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
} | Select-Object -First 1
$synth = [Activator]::CreateInstance($type)
try {
    $speaker = $type::AllVoices | Where-Object { $_.Language -eq 'ru-RU' -and $_.DisplayName -match 'Pavel' } | Select-Object -First 1
    if (!$speaker) { throw 'Russian Pavel offline voice unavailable' }
    $synth.Voice = $speaker
    $synth.Options.SpeakingRate = 1.06
    $lines = Get-Content -Raw -Encoding UTF8 -LiteralPath (Join-Path $PSScriptRoot 'narration-ais.json') | ConvertFrom-Json
    foreach ($line in $lines) {
        $op = $synth.SynthesizeTextToStreamAsync([string]$line.text)
        $result = $task.MakeGenericMethod($streamType).Invoke($null,@($op)).GetAwaiter().GetResult()
        $inputStream = [System.IO.WindowsRuntimeStreamExtensions]::AsStreamForRead($result)
        try {
            $file = [IO.File]::Open((Join-Path $Destination ("{0}.wav" -f [int]$line.start)),[IO.FileMode]::CreateNew)
            try { $inputStream.CopyTo($file) } finally { $file.Dispose() }
        } finally { $inputStream.Dispose() }
    }
} finally { $synth.Dispose() }
