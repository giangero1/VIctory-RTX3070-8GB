[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('Play', 'Prewarm')][string]$Mode,
    [ValidateRange(0, 999)][int]$Fps = 0,
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
$runtime = Split-Path -Parent $PSScriptRoot
$lab = Split-Path -Parent $runtime
$game = Split-Path -Parent $lab
$exe = Join-Path $game 'game_scarlett_master.exe'
$binaryDir = Join-Path $runtime 'target\release'
$localData = Join-Path $runtime 'localappdata'
$roamingData = Join-Path $runtime 'appdata'
$homeDir = Join-Path $localData 'victory'
$cache = Join-Path $runtime 'cache'
$data = Join-Path $runtime 'data'
$streamline = Join-Path $runtime 'nvidia-sdk\Streamline\bin\x64'
$fidelity = Join-Path $runtime 'amd-sdk\FidelityFX\bin'
$config = Join-Path $runtime 'victory.toml'

$required = @(
    $exe
    $config
    (Join-Path $binaryDir 'victory.exe')
    (Join-Path $binaryDir 'D3D12\D3D12Core.dll')
    (Join-Path $streamline 'sl.interposer.dll')
    (Join-Path $streamline 'sl.common.dll')
    (Join-Path $streamline 'sl.dlss.dll')
    (Join-Path $streamline 'nvngx_dlss.dll')
)
foreach ($file in $required) {
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "Required file missing: $file" }
}

# The .cmd starts its own PowerShell process. Overrides are scoped to this run.
Get-ChildItem Env:VICTORY_* -ErrorAction SilentlyContinue | ForEach-Object {
    Remove-Item -LiteralPath "Env:$($_.Name)"
}
Remove-Item Env:GTA6_ADA_MFG, Env:RUST_LOG -ErrorAction SilentlyContinue
$env:LOCALAPPDATA = $localData
$env:APPDATA = $roamingData
$env:VICTORY_HOME = $homeDir
$env:VICTORY_GAME_DIR = $game
$env:VICTORY_CACHE_DIR = $cache
$env:VICTORY_DATA_DIR = $data
$env:VICTORY_CONFIG = $config
$env:VICTORY_STREAMLINE_DIR = $streamline
$env:VICTORY_FIDELITYFX_DIR = $fidelity

$overrides = @{
    VICTORY_AMBIENT = '1.3'
    VICTORY_POOL_SMALL = '1'
    VICTORY_TEXTURE_ROOM_PERCENT = '75'
    VICTORY_CARD_ROOM_FOR_TARGETS_MB = '1024'
    VICTORY_HOST_WAVE = '32'
    VICTORY_LEVELS_ON_DEMAND = '0'
    VICTORY_FRAMEGEN = '0'
    VICTORY_FSR_FRAMEGEN = '0'
    VICTORY_HW_RT = '0'
    VICTORY_INPLACE = '0'
    VICTORY_RIPE_BLOCKS = '0'
    VICTORY_ROOM_REAL = '1'
    VICTORY_HOST_NVIDIA = '1'
}

# Use 1000 as the launcher's no-wait setting.
$launcherFps = if ($Fps -eq 0) { 1000 } else { $Fps }
if ($Fps -eq 0) {
    # Use the title's own no-limit setting as well for an FPS comparison.
    $overrides.VICTORY_TITLE_FPS = '0'
}

$params = @{
    Exe = $exe
    SeriesS = $true
    Dlss = 'performance'
    Fps = $launcherFps
    More = $overrides
    DryRun = $DryRun
    CoupledFrameRate = $true
}
$params['PrepareOnly'] = $Mode -eq 'Prewarm'
$params['WarmUsed'] = $params['PrepareOnly'] -and (Test-Path -LiteralPath (Join-Path $cache 'pipelines\early-pipelines.txt') -PathType Leaf)
$params['NoPrepare'] = $Mode -eq 'Play'

if ($DryRun) {
    & (Join-Path $PSScriptRoot 'play-foxhound.ps1') @params
    exit 0
}

foreach ($path in $homeDir, $cache, $data, $roamingData) {
    [IO.Directory]::CreateDirectory($path) | Out-Null
}
# Prevent simultaneous processes from writing to the same cache and saves.
$lock = [IO.File]::Open((Join-Path $runtime '.session.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
try {
    # Apply a locally staged executable only after the previous run exits.
    $pending = Join-Path $binaryDir 'victory.pending.exe'
    if (Test-Path -LiteralPath $pending -PathType Leaf) {
        Copy-Item -LiteralPath $pending -Destination (Join-Path $binaryDir 'victory.exe')
        Remove-Item -LiteralPath $pending
    }

    # Native stderr is also part of the upstream launchers' log stream on PS 5.1.
    $ErrorActionPreference = 'Continue'
    $global:LASTEXITCODE = 0
    & (Join-Path $PSScriptRoot 'play-foxhound.ps1') @params
    exit $LASTEXITCODE
} finally {
    $lock.Dispose()
}
