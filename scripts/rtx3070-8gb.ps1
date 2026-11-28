<#
.SYNOPSIS
    Portable RTX 3070 8 GB launcher & shader pre-warmer for VIctory-RTX3070-8GB (v2).
#>
[CmdletBinding()]
param(
    [string]$Exe,
    [switch]$SeriesS,
    [switch]$SeriesX,
    [ValidateSet('1440', '1080to1440', '4k')][string]$Res = '1080to1440',
    [ValidateSet('off', 'dlaa', 'quality', 'balanced', 'performance')][string]$Dlss = 'quality',
    [switch]$FSR3FG,
    [switch]$MFGUnlocker,
    [switch]$Preload,
    [int]$Jobs = 0,
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path

function Resolve-TitleExe {
    param([string]$Root, [string]$ExplicitExe)
    if (-not [string]::IsNullOrWhiteSpace($ExplicitExe)) {
        if (-not (Test-Path -LiteralPath $ExplicitExe)) { throw "Title executable not found: $ExplicitExe" }
        return (Resolve-Path -LiteralPath $ExplicitExe).Path
    }
    $tomlPath = Join-Path $Root 'victory.toml'
    $candidates = @()
    if (-not [string]::IsNullOrWhiteSpace($env:VICTORY_GAME_DIR)) {
        $candidates += $env:VICTORY_GAME_DIR
    }
    if (Test-Path -LiteralPath $tomlPath) {
        foreach ($line in (Get-Content -LiteralPath $tomlPath)) {
            if ($line.Trim() -match '^game_dir\s*=\s*["'']([^"'']+)["'']') {
                $candidates += $Matches[1]
            }
        }
    }
    $candidates += $Root
    foreach ($dir in $candidates) {
        $probe = Join-Path $dir 'game_scarlett_master.exe'
        if (Test-Path -LiteralPath $probe) {
            return (Resolve-Path -LiteralPath $probe).Path
        }
    }
    throw "Could not find game_scarlett_master.exe. Copy victory.example.toml to victory.toml and set game_dir, or pass -Exe."
}

function Resolve-VictoryExe {
    param([string]$Root)
    $probes = @()
    if (-not [string]::IsNullOrWhiteSpace($env:CARGO_TARGET_DIR)) {
        $probes += (Join-Path $env:CARGO_TARGET_DIR 'release\victory.exe')
    }
    $probes += (Join-Path $Root 'target\release\victory.exe')
    $probes += (Join-Path $Root 'victory.exe')
    foreach ($p in $probes) {
        if (Test-Path -LiteralPath $p) {
            return (Resolve-Path -LiteralPath $p).Path
        }
    }
    return $null
}

$TitleExe = Resolve-TitleExe -Root $RepoRoot -ExplicitExe $Exe
$GameDir = Split-Path -Parent $TitleExe
$VictoryExe = Resolve-VictoryExe -Root $RepoRoot

# Windows 10 (build < 22000) stops at SM 6.5 without Agility SDK beside victory.exe.
$OsBuild = [Environment]::OSVersion.Version.Build
if ($OsBuild -lt 22000 -and $VictoryExe) {
    $AgilityDll = Join-Path (Split-Path -Parent $VictoryExe) 'D3D12\D3D12Core.dll'
    if (-not (Test-Path -LiteralPath $AgilityDll)) {
        Write-Warning "Windows 10 (build $OsBuild) detected without D3D12\D3D12Core.dll beside $VictoryExe."
        Write-Warning "Run: `"$VictoryExe`" get-d3d12  (or scripts\get-d3d12.ps1) before launching."
    }
}

# Tuned RTX 3070 8 GB overrides: keep VRAM pool + idle slots capped near ~75% to avoid Windows WDDM paging spikes.
$Rtx3070Overrides = [ordered]@{
    VICTORY_POOL_SMALL               = '1'
    VICTORY_CARD_WINDOWS_MB          = '256'
    VICTORY_CARD_ROOM_FOR_TARGETS_MB = '1024'
    VICTORY_TEXTURE_ROOM_PERCENT     = '75'
    VICTORY_SLOT_EVICT_PERCENT       = '75'
    VICTORY_HOST_WAVE                = '32'
}

if ($Preload) {
    if (-not $VictoryExe) {
        throw "victory.exe not found yet. Build it first (`cargo build --release --locked -p victory`) or run Play-SeriesS-3070.cmd once."
    }
    $env:VICTORY_THIN               = '1'
    $env:VICTORY_EARLY_DEPTH        = '1'
    $env:VICTORY_AMBIENT            = '0.8'
    $env:VICTORY_AMBIENT_AIR        = '1.5'
    $env:VICTORY_AMBIENT_SPECULAR   = '1'
    $env:VICTORY_LEAVE_OUT          = '02384a60fda6f2d0,731a39171b568298'
    $env:VICTORY_SLOT_EVICT         = '1'
    $env:VICTORY_ALLOCATOR_TRIM     = '1'
    $env:VICTORY_BUDGET_PACK        = '1'
    foreach ($kv in $Rtx3070Overrides.GetEnumerator()) {
        Set-Item -Path "Env:$($kv.Key)" -Value $kv.Value
    }
    $preloadArgs = @('preload', $GameDir)
    if ($Jobs -gt 0) { $preloadArgs += @('--jobs', "$Jobs") }
    if ($DryRun) {
        Write-Host "[DryRun] $VictoryExe $($preloadArgs -join ' ')"
        exit 0
    }
    Push-Location $RepoRoot
    try { & $VictoryExe @preloadArgs; exit $LASTEXITCODE }
    finally { Pop-Location }
}

if ($MFGUnlocker) {
    if (-not $VictoryExe) {
        throw "victory.exe not found. Build it first (`cargo build --release --locked -p victory`) before using MFG Unlocker."
    }
    $sl = if ($env:VICTORY_STREAMLINE_DIR) { $env:VICTORY_STREAMLINE_DIR } else { Join-Path $RepoRoot 'nvidia-sdk\Streamline\bin\x64' }
    if (Test-Path -LiteralPath (Join-Path $sl 'sl.interposer.dll')) {
        $env:VICTORY_STREAMLINE_DIR = $sl
    }
    $playArgs = @('play', $TitleExe, '--dlss', $Dlss, '--framegen', '2', '--fg-type', 'dlss', '--set', 'VICTORY_MFG_UNLOCKER=1')
    if (-not $SeriesX) { $playArgs += '--series-s' } else { $playArgs += @('--res', $Res) }
    foreach ($kv in $Rtx3070Overrides.GetEnumerator()) {
        $playArgs += @('--set', "$($kv.Key)=$($kv.Value)")
    }
    if ($DryRun) {
        Write-Host "[DryRun] $VictoryExe $($playArgs -join ' ')"
        exit 0
    }
    Push-Location $RepoRoot
    try { & $VictoryExe @playArgs; exit $LASTEXITCODE }
    finally { Pop-Location }
}

$Foxhound = Join-Path $PSScriptRoot 'play-foxhound.ps1'
$MoreTable = @{}
foreach ($kv in $Rtx3070Overrides.GetEnumerator()) { $MoreTable[$kv.Key] = $kv.Value }

$Params = @{
    Exe  = $TitleExe
    Dlss = $Dlss
    More = $MoreTable
}
if ($SeriesX) {
    $Params['Res'] = $Res
} else {
    $Params['SeriesS'] = $true
}
if ($FSR3FG) {
    $Params['FrameGen'] = $true
    $Params['FgType'] = 'fsr'
    $Params['FrameGenX'] = 2
}

if ($DryRun) {
    Write-Host "[DryRun] Foxhound: $Foxhound | Exe=$TitleExe | SeriesX=$SeriesX | FSR3FG=$FSR3FG | Dlss=$Dlss"
    Write-Host "[DryRun] Overrides: $($Rtx3070Overrides.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" } | Sort-Object | Out-String)"
    exit 0
}

& $Foxhound @Params
exit $LASTEXITCODE
