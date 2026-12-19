param(
    [switch]$SkipBuild,
    [switch]$AllowDirty,
    [string]$OutputDir = "dist",
    [string]$Version = ""
)

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $repoRoot

function Invoke-Checked {
    param([scriptblock]$Action, [string]$Label)
    & $Action
    if ($LASTEXITCODE -ne 0) {
        throw "$Label failed with exit code $LASTEXITCODE"
    }
}

if (-not $Version) {
    $metadata = & cargo metadata --no-deps --format-version 1 --locked | Out-String
    if ($LASTEXITCODE -ne 0) { throw "cargo metadata failed" }
    $parsed = $metadata | ConvertFrom-Json
    $app = @($parsed.packages | Where-Object { $_.name -eq "autov-app" })
    if ($app.Count -ne 1) { throw "autov-app package metadata not found" }
    $Version = [string]$app[0].version
}
$hostLine = @(& rustc -vV | Where-Object { $_ -like "host:*" })
if ($LASTEXITCODE -ne 0 -or $hostLine.Count -ne 1) { throw "could not determine rustc host target" }
$target = ($hostLine[0] -replace "^host:\s*", "").Trim()
$isWindowsTarget = $target -match "windows"
$extension = if ($isWindowsTarget) { ".exe" } else { "" }
$binaryNames = @(
    "autov", "autov-core-host", "autov-worker",
    "autov-approve", "autov-backup", "autov-reconcile"
)
$desktopBinaryName = "autov-desktop"
$commit = (& git rev-parse HEAD).Trim()
$trackedDirty = ((& git status --porcelain --untracked-files=no) -join "`n").Trim().Length -gt 0
if ($trackedDirty -and -not $AllowDirty) {
    throw "tracked working tree is dirty; commit changes or pass -AllowDirty for a non-release local package"
}

if (-not $SkipBuild) {
    Write-Output "Building autov-app release binaries for $target..."
    Invoke-Checked -Label "cargo build" -Action { cargo build --locked --release --target $target -p autov-app --bins }
    Write-Output "Building minimal Tauri desktop release binary..."
    $env:CARGO_TARGET_DIR = Join-Path $repoRoot "target"
    Invoke-Checked -Label "cargo build desktop" -Action { cargo build --locked --release --manifest-path "apps/desktop/src-tauri/Cargo.toml" --target $target -p autov-desktop }
}

$releaseDir = Join-Path $repoRoot "target/$target/release"
$outRoot = if ([System.IO.Path]::IsPathRooted($OutputDir)) { $OutputDir } else { Join-Path $repoRoot $OutputDir }
New-Item -ItemType Directory -Force -Path $outRoot | Out-Null
$packageName = "autov-$Version-$target"
$stageDir = Join-Path $outRoot $packageName
if (Test-Path $stageDir) { Remove-Item -Recurse -Force -LiteralPath $stageDir }
$binDir = Join-Path $stageDir "bin"
New-Item -ItemType Directory -Force -Path $binDir | Out-Null

$binaries = @()
foreach ($name in $binaryNames) {
    $fileName = "$name$extension"
    $source = Join-Path $releaseDir $fileName
    if (-not (Test-Path $source -PathType Leaf)) {
        throw "expected release binary missing: $source"
    }
    Copy-Item -LiteralPath $source -Destination (Join-Path $binDir $fileName)
    $binaries += "bin/$fileName"
}
$desktopFileName = "$desktopBinaryName$extension"
$desktopSource = Join-Path $releaseDir $desktopFileName
if (-not (Test-Path $desktopSource -PathType Leaf)) {
    throw "expected desktop release binary missing: $desktopSource (run without -SkipBuild or build apps/desktop)"
}
Copy-Item -LiteralPath $desktopSource -Destination (Join-Path $binDir $desktopFileName)
$binaries += "bin/$desktopFileName"
Copy-Item -LiteralPath (Join-Path $repoRoot "LICENSE") -Destination (Join-Path $stageDir "LICENSE")
Copy-Item -LiteralPath (Join-Path $repoRoot "reports/sbom.cdx.json") -Destination (Join-Path $stageDir "sbom.cdx.json")
Copy-Item -LiteralPath (Join-Path $repoRoot "reports/sbom-desktop.cdx.json") -Destination (Join-Path $stageDir "sbom-desktop.cdx.json")
Copy-Item -LiteralPath (Join-Path $repoRoot "apps/desktop/src-tauri/Cargo.lock") -Destination (Join-Path $stageDir "desktop-cargo.lock")
Copy-Item -LiteralPath (Join-Path $repoRoot "deployment/THIRD_PARTY_NOTICES.md") -Destination (Join-Path $stageDir "THIRD_PARTY_NOTICES.md")
Copy-Item -LiteralPath (Join-Path $repoRoot "deployment/install.ps1") -Destination (Join-Path $stageDir "install.ps1")
Copy-Item -LiteralPath (Join-Path $repoRoot "deployment/uninstall.ps1") -Destination (Join-Path $stageDir "uninstall.ps1")
Copy-Item -LiteralPath (Join-Path $repoRoot "deployment/rollback.ps1") -Destination (Join-Path $stageDir "rollback.ps1")
New-Item -ItemType Directory -Force -Path (Join-Path $stageDir "licenses") | Out-Null
Copy-Item -LiteralPath (Join-Path $repoRoot "deployment/licenses/MPL-2.0.txt") -Destination (Join-Path $stageDir "licenses/MPL-2.0.txt")
Copy-Item -LiteralPath (Join-Path $repoRoot "deployment/README-windows.md") -Destination (Join-Path $stageDir "DEPLOYMENT.md")

function Get-RelativeFiles {
    param([string]$Root, [string[]]$Exclude = @())
    Get-ChildItem -LiteralPath $Root -Recurse -File |
        ForEach-Object { $_.FullName.Substring($Root.Length + 1).Replace("\", "/") } |
        Where-Object { $Exclude -notcontains $_ } |
        Sort-Object
}

$manifestPath = Join-Path $stageDir "manifest.json"
$rustcVersion = (& rustc --version).Trim()
$cargoVersion = (& cargo --version).Trim()
$files = @()
foreach ($relative in Get-RelativeFiles -Root $stageDir -Exclude @("SHA256SUMS.txt")) {
    $full = Join-Path $stageDir $relative
    $hash = (Get-FileHash -LiteralPath $full -Algorithm SHA256).Hash.ToLowerInvariant()
    $files += [ordered]@{
        path = $relative
        size = (Get-Item -LiteralPath $full).Length
        sha256 = $hash
    }
}
$manifest = [ordered]@{
    schema_version = 1
    product = "autov-base"
    version = $Version
    target = $target
    profile = "release"
    git_commit = $commit
    git_tracked_dirty = $trackedDirty
    built_at_utc = [DateTime]::UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ")
    rustc = $rustcVersion
    cargo = $cargoVersion
    binaries = $binaries
    files = $files
}
[System.IO.File]::WriteAllText($manifestPath, ($manifest | ConvertTo-Json -Depth 8), $utf8NoBom)

$checksumLines = @()
foreach ($relative in Get-RelativeFiles -Root $stageDir -Exclude @("SHA256SUMS.txt")) {
    $hash = (Get-FileHash -LiteralPath (Join-Path $stageDir $relative) -Algorithm SHA256).Hash.ToLowerInvariant()
    $checksumLines += "$hash  $relative"
}
[System.IO.File]::WriteAllText((Join-Path $stageDir "SHA256SUMS.txt"), (($checksumLines -join "`n") + "`n"), $utf8NoBom)

$zipPath = Join-Path $outRoot "$packageName.zip"
if (Test-Path $zipPath) { Remove-Item -Force -LiteralPath $zipPath }
Compress-Archive -LiteralPath $stageDir -DestinationPath $zipPath -CompressionLevel Optimal
$zipHash = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
[System.IO.File]::WriteAllText("$zipPath.sha256", "$zipHash  $packageName.zip`n", $utf8NoBom)

$verifyRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("autov-verify-" + [Guid]::NewGuid().ToString("N"))
try {
    Expand-Archive -LiteralPath $zipPath -DestinationPath $verifyRoot
    $extracted = Join-Path $verifyRoot $packageName
    if (-not (Test-Path (Join-Path $extracted "manifest.json"))) { throw "zip verification: manifest missing" }
    $sums = Get-Content -LiteralPath (Join-Path $extracted "SHA256SUMS.txt") -Encoding UTF8
    $verified = 0
    foreach ($line in $sums) {
        if ($line -notmatch "^([0-9a-f]{64})  (.+)$") { throw "zip verification: malformed checksum line" }
        $expected = $Matches[1]
        $relative = $Matches[2]
        $actual = (Get-FileHash -LiteralPath (Join-Path $extracted $relative) -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -ne $expected) { throw "zip verification: checksum mismatch for $relative" }
        $verified += 1
    }
    $extractedManifest = Get-Content -Raw -Encoding UTF8 (Join-Path $extracted "manifest.json") | ConvertFrom-Json
    if ($extractedManifest.binaries.Count -ne ($binaryNames.Count + 1)) { throw "zip verification: binary count mismatch" }
    if ($isWindowsTarget) {
        $help = (& (Join-Path $extracted "bin/autov.exe") --help 2>&1 | Out-String)
        if ($LASTEXITCODE -ne 0 -or $help -notmatch "(usage:|Commands:)") { throw "zip verification: autov.exe --help failed" }
    }
    if (($sums | Measure-Object).Count -ne $verified) { throw "zip verification: checksum list incomplete" }
} finally {
    if (Test-Path $verifyRoot) { Remove-Item -Recurse -Force -LiteralPath $verifyRoot }
}

Write-Output "package_dir=$stageDir"
Write-Output "package_zip=$zipPath"
Write-Output "zip_sha256=$zipHash"
Write-Output "binaries=$($binaryNames.Count)"
Write-Output "manifest_files=$($files.Count)"
Write-Output "verified_checksums=$($checksumLines.Count)"
