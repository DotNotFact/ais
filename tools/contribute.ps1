param(
 [Parameter(Mandatory)][ValidateRange(1,999999999)][int]$Issue,
 [Parameter(Mandatory)][ValidateSet("start","push","pr")][string]$Action,
 [string]$Message,
 [string[]]$Paths
)
$ErrorActionPreference="Stop"
Set-Location (Split-Path $PSScriptRoot)
function Invoke-CheckedCommand {
 param([string]$Tool,[string[]]$Arguments)
 $result = & $Tool @Arguments
 if ($LASTEXITCODE -ne 0) { throw "$Tool failed" }
 return $result
}
$branch="task/$Issue-ais"
$repo="DotNotFact/ais"
$origin=Invoke-CheckedCommand git @("remote","get-url","--push","origin")
if ($origin -notmatch '^(?:https://github\.com/|git@github\.com:)([\w.-]+)/ais(?:\.git)?$') { throw "Check origin" }
$owner=$Matches[1]
if ($owner -ne (Invoke-CheckedCommand gh @("api","user","--jq",".login"))) { throw "Clone your own fork first" }
if ((Invoke-CheckedCommand gh @("issue","view","$Issue","--repo",$repo,"--json","state","--jq",".state")) -ne "OPEN") {throw "Issue is closed"}
if ($Action -eq "start") {
 if (Invoke-CheckedCommand git @("status","--porcelain")) {throw "Commit or set aside local edits first"}
 Invoke-CheckedCommand git @("fetch","https://github.com/$repo.git","main")
 Invoke-CheckedCommand git @("switch","-c",$branch,"FETCH_HEAD")
 return
}
if ((Invoke-CheckedCommand git @("branch","--show-current")) -ne $branch) {throw "Switch to $branch"}
if ($Action -eq "push" -and $Message) {
 if (!$Paths -or (Invoke-CheckedCommand git @("diff","--cached","--name-only"))) {throw "Specify files and clear previous staging"}
 foreach ($path in $Paths) {
  if (!(Test-Path -LiteralPath $path -PathType Leaf) -or $path -match '(?i)(^|[\\/])(checks|node_modules|\.env[^\\/]*)([\\/]|$)|\.(wav|mp4|log|pem|key)$') {throw "Check selected files"}
 }
 Invoke-CheckedCommand git (@("--literal-pathspecs","add","--")+$Paths)
 Invoke-CheckedCommand git @("diff","--cached","--check")
 Invoke-CheckedCommand git @("commit","-m","$Message (#$Issue)")
}
if (Invoke-CheckedCommand git @("status","--porcelain")) {throw "Review outstanding edits before publishing"}
Invoke-CheckedCommand git @("push","-u","origin","HEAD:refs/heads/$branch")
if ($Action -eq "pr") {
 $title=Invoke-CheckedCommand gh @("issue","view","$Issue","--repo",$repo,"--json","title","--jq",".title")
 $head=if ($owner -eq "DotNotFact") {$branch} else {"${owner}:$branch"}
 if (!$Message) {throw "Provide test evidence in -Message"}
 Invoke-CheckedCommand gh @("pr","create","--repo",$repo,"--head",$head,"--base","main","--title",$title,"--body","Closes #$Issue`n`n$Message")
}
