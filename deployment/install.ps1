param(
    [string]$InstallDir = $(Join-Path $env:LOCALAPPDATA "Autov\bin"),
    [switch]$AddToUserPath
)

$ErrorActionPreference = "Stop"
$packageRoot = (Resolve-Path (Split-Path -Parent $MyInvocation.MyCommand.Path)).Path
$sumsPath = Join-Path $packageRoot "SHA256SUMS.txt"
if (-not (Test-Path -LiteralPath $sumsPath -PathType Leaf)) {
    throw "SHA256SUMS.txt was not found in the extracted package: $packageRoot"
}
foreach ($line in (Get-Content -LiteralPath $sumsPath -Encoding UTF8)) {
    if ($line -notmatch "^([0-9a-f]{64})  (.+)$") {
        throw "Malformed checksum line: $line"
    }
    $expected = $Matches[1]
    $relative = $Matches[2]
    $target = Join-Path $packageRoot $relative
    if (-not (Test-Path -LiteralPath $target -PathType Leaf)) {
        throw "Package file listed in SHA256SUMS.txt is missing: $relative"
    }
    $actual = (Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $expected) {
        throw "Checksum mismatch for package file: $relative"
    }
}

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
$resolvedInstallDir = (Resolve-Path -LiteralPath $InstallDir).Path
$backupDir = "$resolvedInstallDir.rollback"
if (Test-Path -LiteralPath (Join-Path $resolvedInstallDir "autov.exe") -PathType Leaf) {
    if (Test-Path -LiteralPath $backupDir) {
        Remove-Item -LiteralPath $backupDir -Recurse -Force
    }
    Copy-Item -LiteralPath $resolvedInstallDir -Destination $backupDir -Recurse -Force
    Write-Output "Backed up the previous installation to: $backupDir"
}
Copy-Item -Path (Join-Path $packageRoot "bin\*.exe") -Destination $resolvedInstallDir -Force
foreach ($name in @("DEPLOYMENT.md", "LICENSE", "THIRD_PARTY_NOTICES.md", "manifest.json", "sbom.cdx.json", "sbom-desktop.cdx.json", "desktop-cargo.lock")) {
    $source = Join-Path $packageRoot $name
    if (Test-Path -LiteralPath $source -PathType Leaf) {
        Copy-Item -LiteralPath $source -Destination (Join-Path $resolvedInstallDir $name) -Force
    }
}
$licenses = Join-Path $packageRoot "licenses"
if (Test-Path -LiteralPath $licenses -PathType Container) {
    $targetLicenses = Join-Path $resolvedInstallDir "licenses"
    New-Item -ItemType Directory -Force -Path $targetLicenses | Out-Null
    Copy-Item -Path (Join-Path $licenses "*") -Destination $targetLicenses -Recurse -Force
}

if ($AddToUserPath) {
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if ($null -eq $userPath) { $userPath = "" }
    $entries = @($userPath -split ";" | Where-Object { $_ -ne "" })
    if (-not ($entries | Where-Object { $_.TrimEnd("\") -ieq $resolvedInstallDir.TrimEnd("\") })) {
        $newPath = if ($userPath.Trim() -eq "") { $resolvedInstallDir } else { $userPath.TrimEnd(";") + ";" + $resolvedInstallDir }
        [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
    }
}

Write-Output "Installed Autov binaries and notices to: $resolvedInstallDir"
Write-Output "Start the workbench with AUTOV_WORKSPACE set, or run autov-core-host.exe / autov.exe from this directory."
if (-not $AddToUserPath) {
    Write-Output "User PATH was not changed. Re-run with -AddToUserPath to add this directory explicitly."
}
