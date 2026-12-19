param(
    [string]$InstallDir = $(Join-Path $env:LOCALAPPDATA "Autov\bin"),
    [switch]$RemoveFromUserPath
)

$ErrorActionPreference = "Stop"
if (-not (Test-Path -LiteralPath $InstallDir -PathType Container)) {
    Write-Output "Autov install directory does not exist: $InstallDir"
    return
}
$resolvedInstallDir = (Resolve-Path -LiteralPath $InstallDir).Path
$hasAutovBinaries = (Test-Path -LiteralPath (Join-Path $resolvedInstallDir "autov.exe") -PathType Leaf) -and
    (Test-Path -LiteralPath (Join-Path $resolvedInstallDir "autov-core-host.exe") -PathType Leaf) -and
    (Test-Path -LiteralPath (Join-Path $resolvedInstallDir "autov-desktop.exe") -PathType Leaf)
if (-not $hasAutovBinaries) {
    throw "Refusing to remove a directory that does not contain the expected Autov binaries: $resolvedInstallDir"
}
Remove-Item -LiteralPath $resolvedInstallDir -Recurse -Force
Write-Output "Removed Autov binaries and notices from: $resolvedInstallDir"
Write-Output "Project workspaces and user data were not modified."

if ($RemoveFromUserPath) {
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if ($null -ne $userPath) {
        $entries = @($userPath -split ";" | Where-Object { $_ -ne "" -and $_.TrimEnd("\") -ine $resolvedInstallDir.TrimEnd("\") })
        [Environment]::SetEnvironmentVariable("Path", ($entries -join ";"), "User")
    }
    Write-Output "Removed the install directory from the user PATH."
}
