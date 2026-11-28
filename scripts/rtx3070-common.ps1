<#
.SYNOPSIS
    Shared portable path-resolution helpers for VIctory-RTX3070-8GB scripts.
#>

function Read-VictoryTomlPaths {
    param([Parameter(Mandatory)][string]$TomlPath)

    $result = @{}
    if (-not (Test-Path -LiteralPath $TomlPath)) {
        return $result
    }
    foreach ($line in (Get-Content -LiteralPath $TomlPath)) {
        $trimmed = $line.Trim()
        if ($trimmed -eq "" -or $trimmed.StartsWith("#")) { continue }
        if ($trimmed -match '^(game_dir|cache_dir|data_dir)\s*=\s*["'']([^"'']+)["'']') {
            $result[$Matches[1]] = $Matches[2]
        }
    }
    return $result
}

function Resolve-VictoryBinary {
    param(
        [Parameter(Mandatory)][string]$RepoRoot,
        [string]$ExplicitPath
    )

    if (-not [string]::IsNullOrWhiteSpace($ExplicitPath)) {
        if (-not (Test-Path -LiteralPath $ExplicitPath)) {
            throw "Victory executable not found: $ExplicitPath"
        }
        return (Resolve-Path -LiteralPath $ExplicitPath).Path
    }

    $candidates = @()
    if (-not [string]::IsNullOrWhiteSpace($env:CARGO_TARGET_DIR)) {
        $candidates += (Join-Path $env:CARGO_TARGET_DIR "release\victory.exe")
    }
    $candidates += (Join-Path $RepoRoot "target\release\victory.exe")
    $candidates += (Join-Path $RepoRoot "victory.exe")

    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate) {
            return (Resolve-Path -LiteralPath $candidate).Path
        }
    }

    throw "Could not find victory.exe. Build it first with: cargo build --release --bin victory"
}

function Resolve-TitleExecutable {
    param(
        [Parameter(Mandatory)][string]$RepoRoot,
        [string]$ExplicitExe,
        [string]$ExplicitGameDir
    )

    $toml = Read-VictoryTomlPaths -TomlPath (Join-Path $RepoRoot "victory.toml")

    if (-not [string]::IsNullOrWhiteSpace($ExplicitExe)) {
        if (-not (Test-Path -LiteralPath $ExplicitExe)) {
            throw "Title executable not found: $ExplicitExe"
        }
        $resolvedExe = (Resolve-Path -LiteralPath $ExplicitExe).Path
        return @{
            ExePath = $resolvedExe
            GameDir = Split-Path -Parent $resolvedExe
            Toml    = $toml
        }
    }

    $dirCandidates = @()
    if (-not [string]::IsNullOrWhiteSpace($ExplicitGameDir)) { $dirCandidates += $ExplicitGameDir }
    if (-not [string]::IsNullOrWhiteSpace($env:VICTORY_GAME_DIR)) { $dirCandidates += $env:VICTORY_GAME_DIR }
    if ($toml.ContainsKey("game_dir")) { $dirCandidates += $toml["game_dir"] }

    foreach ($dir in $dirCandidates) {
        $exePath = Join-Path $dir "game_scarlett_master.exe"
        if (Test-Path -LiteralPath $exePath) {
            return @{
                ExePath = (Resolve-Path -LiteralPath $exePath).Path
                GameDir = (Resolve-Path -LiteralPath $dir).Path
                Toml    = $toml
            }
        }
        if (Test-Path -LiteralPath $dir) {
            $firstExe = Get-ChildItem -LiteralPath $dir -Filter "*.exe" -File | Select-Object -First 1
            if ($firstExe) {
                return @{
                    ExePath = $firstExe.FullName
                    GameDir = (Resolve-Path -LiteralPath $dir).Path
                    Toml    = $toml
                }
            }
        }
    }

    throw "Could not locate your game dump. Copy victory.example.toml to victory.toml and set game_dir, or pass -GameDir / -Exe."
}
