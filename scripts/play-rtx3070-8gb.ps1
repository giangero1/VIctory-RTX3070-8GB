<#
.SYNOPSIS
    Launch VIctory with the tuned RTX 3070 8 GB (Wave32) profile.
#>
[CmdletBinding()]
param(
    [string]$GameDir,
    [string]$Exe,
    [string]$VictoryExe,
    [switch]$SeriesS,
    [switch]$AutoMenu,
    [switch]$Mouse,
    [switch]$Borderless,
    [int]$WindowPercent = 0,
    [switch]$NoAmbient,
    [switch]$ComparePieces,
    [string]$Resolution,
    [string]$LogFile,
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
. (Join-Path $PSScriptRoot "rtx3070-common.ps1")

$ResolvedVictory = Resolve-VictoryBinary -RepoRoot $RepoRoot -ExplicitPath $VictoryExe
$Title = Resolve-TitleExecutable -RepoRoot $RepoRoot -ExplicitExe $Exe -ExplicitGameDir $GameDir

# Windows 10 (build < 22000) stops at SM 6.5 in the inbox D3D12 runtime.
$OsBuild = [Environment]::OSVersion.Version.Build
$VictoryDir = Split-Path -Parent $ResolvedVictory
$AgilityDll = Join-Path $VictoryDir "D3D12\D3D12Core.dll"
if ($OsBuild -lt 22000 -and -not (Test-Path -LiteralPath $AgilityDll)) {
    Write-Warning "Windows 10 (build $OsBuild) detected without Agility SDK at: $AgilityDll"
    Write-Warning "Translated SM 6.6 shaders require Microsoft.Direct3D.D3D12 (e.g. 1.614.1) D3D12\ next to victory.exe."
}

# Tuned RTX 3070 8 GB (Wave32) runtime environment.
$RuntimeEnv = [ordered]@{
    VICTORY_HOST_WAVE                = "32"
    VICTORY_HOST_MAX_WAVE            = "32"
    VICTORY_LEVELS_ON_DEMAND         = "0"
    VICTORY_TEXTURE_DROP_MIPS        = "1"
    VICTORY_WIDE_TEXTURES            = "1"
    VICTORY_TEXTURE_NO_WAIT          = "1"
    VICTORY_TEXTURE_STAGE_MS         = "400"
    VICTORY_WAIT_RESIDENT            = "1"
    VICTORY_KEEP_SHOWN               = "1"
    VICTORY_CARD_WINDOWS_MB          = "256"
    VICTORY_CARD_ROOM_FOR_TARGETS_MB = "512"
    VICTORY_SETTLE_ROOM              = "1"
    VICTORY_VRAM_IDLE_MS             = "15000,2500,1000"
    VICTORY_RELOOK_MS                = "5000"
    VICTORY_REAPER                   = "1"
    VICTORY_RETIRE_LEAN              = "1"
    VICTORY_OWNERLESS_VIEWS          = "1048576"
    VICTORY_DSTORAGE_PRIORITY        = "-1"
    VICTORY_DISK_CORES               = "slow"
    VICTORY_ASYNC_SUBMIT             = "1"
    VICTORY_QUEUE2                   = "1"
    VICTORY_INDIRECT_WINDOW          = "1"
    VICTORY_INDIRECT_WINDOW_DRAWS    = "1"
    VICTORY_INDIRECT_GATHER          = "1"
    VICTORY_CLAMP_WAITS              = "0"
    VICTORY_MERGE_GAP                = "64"
    VICTORY_JOIN_COPIES              = "1"
    VICTORY_JOIN_PARTS               = "1"
    VICTORY_BACK_OWN_VIEW            = "1"
    VICTORY_GUARD_HOLES_FRAME        = "2"
    VICTORY_HEAP_WORKER              = "1"
    VICTORY_ALIAS_ONCE               = "1"
    VICTORY_COPY_PLAIN               = "1"
    VICTORY_SKIP_WC_COMPARE          = "1"
    VICTORY_BAKE_SOURCES             = "1"
    VICTORY_TABLE_STAGES             = "1"
    VICTORY_PORT_JOURNAL             = "1"
    VICTORY_PARALLEL_REFRESH         = "1"
    VICTORY_CBV_SNAPSHOT_REUSE       = "1"
    VICTORY_CARD_SYNC_BATCH          = "1"
    VICTORY_CARD_HASH_LEN            = "0"
    VICTORY_BVH_MISS                 = "1"
    VICTORY_NAN_SCRUB                = "1"
    VICTORY_XMEM_PERSISTENT_VIEW     = "1"
    VICTORY_FRAME_INTERVAL_MS        = "16.667"
    VICTORY_FPS_COUNTER              = "1"
}

if (-not $NoAmbient) {
    $RuntimeEnv["VICTORY_AMBIENT"]     = "0.8"
    $RuntimeEnv["VICTORY_AMBIENT_AIR"] = "1"
    $RuntimeEnv["VICTORY_AMBIENT_SKY"] = "0.36,0.05,0.4"
}
if ($AutoMenu) {
    $RuntimeEnv["VICTORY_BENCH_AUTO_A"] = "1"
}
if ($Mouse) {
    $RuntimeEnv["VICTORY_MOUSE"] = "1"
}
if ($Borderless) {
    $RuntimeEnv["VICTORY_BORDERLESS"] = "1"
}
if ($WindowPercent -gt 0) {
    $RuntimeEnv["VICTORY_WINDOW_PERCENT"] = "$WindowPercent"
}
if (-not [string]::IsNullOrWhiteSpace($Resolution)) {
    $RuntimeEnv["VICTORY_RESOLUTION"] = $Resolution
}
if ($ComparePieces) {
    $RuntimeEnv["VICTORY_COMPARE_PIECES"] = "1"
}

$RtOffHashesFile = Join-Path $RepoRoot "scripts\rt_off_hashes.txt"
if ((Test-Path -LiteralPath $RtOffHashesFile) -and [string]::IsNullOrWhiteSpace($env:VICTORY_SKIP_PIPELINES)) {
    $hashes = Get-Content -LiteralPath $RtOffHashesFile |
        ForEach-Object { $_.Trim() } |
        Where-Object { $_ -and -not $_.StartsWith("#") }
    if ($hashes.Count -gt 0) {
        $RuntimeEnv["VICTORY_SKIP_PIPELINES"] = ($hashes -join ",")
    }
}

foreach ($entry in $RuntimeEnv.GetEnumerator()) {
    Set-Item -Path "Env:$($entry.Key)" -Value $entry.Value
}

$CliArgs = @("run", "--execute", $Title.ExePath)
if ($SeriesS) {
    $CliArgs += @("--console", "series-s")
}

Write-Host "VIctory binary : $ResolvedVictory"
Write-Host "Title exe      : $($Title.ExePath)"
Write-Host "Console profile: $(if ($SeriesS) { 'series-s (1080p)' } else { 'series-x' })"
Write-Host "Wave target    : Wave$($env:VICTORY_HOST_WAVE) | VRAM windows=$($env:VICTORY_CARD_WINDOWS_MB)MB targets=$($env:VICTORY_CARD_ROOM_FOR_TARGETS_MB)MB"

if ($DryRun) {
    Write-Host "[DryRun] Command: $ResolvedVictory $($CliArgs -join ' ')"
    exit 0
}

Push-Location $RepoRoot
try {
    if (-not [string]::IsNullOrWhiteSpace($LogFile)) {
        & $ResolvedVictory @CliArgs 2>&1 | Tee-Object -FilePath $LogFile
        exit $LASTEXITCODE
    }
    & $ResolvedVictory @CliArgs
    exit $LASTEXITCODE
}
finally {
    Pop-Location
}
