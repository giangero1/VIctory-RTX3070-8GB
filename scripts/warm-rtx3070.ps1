<#
.SYNOPSIS
    Pre-warm CPU shader translations into the VIctory shader cache for RTX 3070 Wave32.
#>
[CmdletBinding()]
param(
    [string]$GameDir,
    [string]$Exe,
    [string]$VictoryExe,
    [int]$Jobs = 8,
    [int]$Seconds = 0,
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
. (Join-Path $PSScriptRoot "rtx3070-common.ps1")

$ResolvedVictory = Resolve-VictoryBinary -RepoRoot $RepoRoot -ExplicitPath $VictoryExe
$Title = Resolve-TitleExecutable -RepoRoot $RepoRoot -ExplicitExe $Exe -ExplicitGameDir $GameDir

# Must match the runtime Wave32 settings so translation_fingerprint() hits the exact same cache.
$env:VICTORY_HOST_WAVE     = "32"
$env:VICTORY_HOST_MAX_WAVE = "32"
if ($Seconds -gt 0) {
    $env:VICTORY_WARM_SECONDS = "$Seconds"
}

$CliArgs = @("translate", "--warm", "all", "--jobs", "$Jobs", $Title.GameDir)

Write-Host "Pre-warming shader cache (Wave32)..."
Write-Host "VIctory binary : $ResolvedVictory"
Write-Host "Game directory : $($Title.GameDir)"
Write-Host "Jobs           : $Jobs"
Write-Host "Note           : GPU D3D12 pipelines (<cache>\pipelines\) warm automatically during first play."

if ($DryRun) {
    Write-Host "[DryRun] Command: $ResolvedVictory $($CliArgs -join ' ')"
    exit 0
}

Push-Location $RepoRoot
try {
    & $ResolvedVictory @CliArgs
    exit $LASTEXITCODE
}
finally {
    Pop-Location
}
