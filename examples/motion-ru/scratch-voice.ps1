# Plan only. Synthesis is owned by the AIS queue.
param([ValidateSet("local","api","recording")][string]$Source="local")
$ErrorActionPreference="Stop"
$lines=Get-Content -LiteralPath (Join-Path $PSScriptRoot narration.json) -Encoding UTF8 -Raw | ConvertFrom-Json
$brief=Get-Content -LiteralPath (Join-Path $PSScriptRoot direction.json) -Encoding UTF8 -Raw | ConvertFrom-Json
$previous=0
$tasks=foreach($line in $lines){
    $at=[int]$line.start
    if($at -lt $previous -or [int]$line.end -le $at -or [int]$line.end -gt $brief.project.frames -or
       $line.text -isnot [string] -or !$line.text.Trim()){
        throw "Check narration slot $at"
    }
    $previous=[int]$line.end
    [ordered]@{
        id="voice-$at"
        start=$at
        end=$previous
        seconds=($previous-$at)/$brief.project.fps
        text=$line.text
        language="ru-RU"
        requiredFile="$at.wav"
        codec="PCM"
    }
}
if (!$tasks) { throw 'No lines' }
[ordered]@{
    mode="plan-only"
    source=$Source
    synthesis="ais-queue-only"
    ownerStartRequired=$true
    approvalRequired=@("voice consent","license","pronunciation","timing")
    tasks=@($tasks)
} | ConvertTo-Json -Depth 6
