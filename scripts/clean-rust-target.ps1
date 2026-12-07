param(
    # Delete only the incremental caches: dependencies stay built and the next build redoes
    # only AeroEdits itself (a few minutes). Most of the growth is here.
    [switch]$Incremental,
    # Also delete release builds (target\release, target\hook): the next installer build starts
    # from nothing.
    [switch]$All
)

# Old builds are never removed by cargo: every feature set, test build and settings change leaves
# its own copy of AeroEdits in target\debug (each 0.5-4 GB). Run this every few weeks.
$ErrorActionPreference = 'Stop'
$tauri = Join-Path (Split-Path -Parent $PSScriptRoot) 'src-tauri'
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $tauri 'target' }

if (Get-Process cargo, rustc -ErrorAction SilentlyContinue) {
    throw 'A cargo build is running. Stop it (and cargo tauri dev) first.'
}

function Get-FolderGB($path) {
    if (-not (Test-Path $path)) { return 0 }
    $bytes = (Get-ChildItem $path -Recurse -File -Force -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum
    [math]::Round($bytes / 1GB, 1)
}

$before = Get-FolderGB $target
Push-Location $tauri
try {
    if ($Incremental) {
        Remove-Item -Recurse -Force (Join-Path $target 'debug\incremental') -ErrorAction SilentlyContinue
    } elseif ($All) {
        cargo clean
    } else {
        cargo clean --profile dev
    }
} finally {
    Pop-Location
}
# An old second target folder from agent sessions (24 Oct); nothing uses it now.
Remove-Item -Recurse -Force (Join-Path $tauri 'target-check') -ErrorAction SilentlyContinue

Write-Output "$target`: $before GB -> $(Get-FolderGB $target) GB"
