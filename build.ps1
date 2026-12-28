[CmdletBinding()]
param([switch]$SkipTests)

$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    if (-not $SkipTests) {
        cargo test --locked --release
        if ($LASTEXITCODE -ne 0) { throw 'Tests failed.' }
    }
    cargo build --locked --release
    if ($LASTEXITCODE -ne 0) { throw 'Build failed.' }
    $project = cargo metadata --no-deps --format-version 1 --locked | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'Could not find Cargo output.' }
    $exe = Join-Path $project.target_directory 'release\family-photos.exe'
    $out = Join-Path $PSScriptRoot 'dist'
    New-Item -Path $out -ItemType Directory -Force | Out-Null
    Copy-Item -LiteralPath $exe -Destination (Join-Path $out 'FamilyPhotos.exe') -Force
    Get-Item -LiteralPath (Join-Path $out 'FamilyPhotos.exe')
}
finally { Pop-Location }

