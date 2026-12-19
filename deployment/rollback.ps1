param(
    [string]$InstallDir = $(Join-Path $env:LOCALAPPDATA "Autov\bin")
)

$ErrorActionPreference = "Stop"
if (-not (Test-Path -LiteralPath $InstallDir -PathType Container)) {
    throw "Autov install directory does not exist: $InstallDir"
}
$resolvedInstallDir = (Resolve-Path -LiteralPath $InstallDir).Path
$backupDir = "$resolvedInstallDir.rollback"
if (-not (Test-Path -LiteralPath $backupDir -PathType Container)) {
    throw "No rollback backup exists at: $backupDir"
}
$backupHasBinaries = (Test-Path -LiteralPath (Join-Path $backupDir "autov.exe") -PathType Leaf) -and
    (Test-Path -LiteralPath (Join-Path $backupDir "autov-core-host.exe") -PathType Leaf) -and
    (Test-Path -LiteralPath (Join-Path $backupDir "autov-desktop.exe") -PathType Leaf)
if (-not $backupHasBinaries) {
    throw "Refusing to roll back from a backup without the expected Autov binaries: $backupDir"
}
$staging = "$resolvedInstallDir.rollback-staging"
if (Test-Path -LiteralPath $staging) {
    Remove-Item -LiteralPath $staging -Recurse -Force
}
Copy-Item -LiteralPath $backupDir -Destination $staging -Recurse -Force
Remove-Item -LiteralPath $resolvedInstallDir -Recurse -Force
Move-Item -LiteralPath $staging -Destination $resolvedInstallDir
Remove-Item -LiteralPath $backupDir -Recurse -Force
Write-Output "Rolled back Autov binaries and notices to the previous installation: $resolvedInstallDir"
Write-Output "Project workspaces and user data were not modified."
