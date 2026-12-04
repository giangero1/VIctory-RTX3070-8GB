[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('Play', 'Prewarm', 'PrewarmAll')][string]$Mode,
    # 0 = uncapped (no 30 fps title limiter); pass e.g. 60 or 30 to cap.
    [ValidateRange(0, 999)][int]$Fps = 0,
    [ValidateSet('performance', 'balanced', 'quality')][string]$Dlss = 'performance',
    # Opt-in F4 mod menu (VICTORY_LEILA_MENU=1) & JSON story-save capture (VICTORY_SAVE_CAPTURE).
    [switch]$ModMenu,
    [switch]$SaveCapture,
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
$profileDir = Join-Path $runtime 'profile'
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

# RTX 3070 8 GB + 5800X3D (Foxhound v0.8.3 + v3.5 tuning):
# - Keeps v0.8.3's fast write/submit/texspk defaults from play-foxhound.ps1
#   (SUBMIT_SPLIT=1, ASK_FIRST=1, OFF_LINE=1, TEXSPK_PASS_MS=8, PASSES_HOT=1,
#   STORE_BESIDE=1, GUARD_HOT=50, FAULT_UNLOCKED=1).
# - Enables v3.5 RTX 3070 8 GB residency & pool-margin protection (#458, #322),
#   64 MiB XMem pools (#418), 8px DLSS render alignment (#332 -> 952x536 cloud pass),
#   triple-buffered swapchain (#414), barrier coalescing & no-wait joins (#415),
#   per-lane priorities (#417), OMSetSampleMaskX LOD fading (#419), whole-quad kills,
#   direct alias copies, neutral stand-in alpha (#420), and polling-loop CSE (#401).
$overrides = @{
    VICTORY_AMBIENT = '0.8'
    VICTORY_AMBIENT_SPECULAR = '1'
    VICTORY_HOST_WAVE = '32'
    VICTORY_LEVELS_ON_DEMAND = '0'
    VICTORY_FRAMEGEN = '0'
    VICTORY_FSR_FRAMEGEN = '0'
    VICTORY_HW_RT = '0'
    VICTORY_BVH_MISS = '1'
    VICTORY_SHADOW_RAYS_LIT = '1'
    VICTORY_INPLACE = '0'
    VICTORY_RIPE_BLOCKS = '0'
    VICTORY_POOL_SMALL = '1'
    VICTORY_CARD_WINDOWS_MB = '256'
    VICTORY_CARD_ROOM_FOR_TARGETS_MB = '1024'
    VICTORY_TEXTURE_ROOM_PERCENT = '75'
    VICTORY_TEXTURE_STAGE_MS = '24'
    VICTORY_CARD_AWAKE = '0'
    VICTORY_FFX_RENDER_ALIGN = '8'
    VICTORY_SWAPCHAIN_BUFFERS = '3'
    VICTORY_SECTION_MB = '64'
    VICTORY_HOST_NVIDIA = '1'
    VICTORY_WAIT_RESIDENT = 'textures'
    VICTORY_ROOM_BY_BLOCKS = '1'
    VICTORY_SPARE_MOST_MB = '512'
    VICTORY_PRESSURE_RELATIVE = '1'
    VICTORY_KEEP_SHOWN = '2'
    VICTORY_QUEUE_SNAPSHOT = '1'
    VICTORY_D3D12_BACKGROUND = 'world'
    VICTORY_STREAM_BOUND = '1'
    VICTORY_LOOSE_READ = '1'
    VICTORY_WINDOW_KB = '1024'
    VICTORY_WINDOW_TAILS = '1'
    VICTORY_PIPELINE_WORKERS = '8'
    VICTORY_PIPELINE_WAIT_MS = '100'
    VICTORY_PIPELINE_WAIT_ALL = '0'
    VICTORY_SCREEN_WAIT_MS = '500'
    VICTORY_COMPUTE_WAIT_MS = '150'
    VICTORY_TRIM_BELOW_MB = '2048'
    VICTORY_STALL_MS = '0'
}
if (Test-Path -LiteralPath (Join-Path $profileDir 'profile.toml') -PathType Leaf) {
    $overrides.VICTORY_TITLE_PROFILE_DIR = $profileDir
}
if ($ModMenu) {
    $overrides.VICTORY_LEILA_MENU = '1'
}
if ($SaveCapture) {
    $overrides.VICTORY_SAVE_CAPTURE = Join-Path $data 'saves-json'
}
$launcherFps = if ($Fps -eq 0) {
    $overrides.VICTORY_TITLE_FPS = '0'
    1000
} else {
    $Fps
}

$params = @{
    Exe = $exe
    SeriesS = $true
    Dlss = $Dlss
    Fps = $launcherFps
    More = $overrides
    PrepareOnly = ($Mode -in 'Prewarm', 'PrewarmAll')
    NoPrepare = ($Mode -eq 'Play')
}

if ($DryRun) {
    Write-Host "[DryRun] Mode=$Mode SeriesS=$($params.SeriesS) Dlss=$($params.Dlss) Fps=$($params.Fps) PrepareOnly=$($params.PrepareOnly) NoPrepare=$($params.NoPrepare)"
    $overrides.GetEnumerator() | Sort-Object Name | ForEach-Object {
        Write-Host ("  {0}={1}" -f $_.Name, $_.Value)
    }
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
