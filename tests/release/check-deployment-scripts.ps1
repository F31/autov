param(
    [string]$PackageDir = "dist\autov-0.1.0-x86_64-pc-windows-msvc"
)

$ErrorActionPreference = "Stop"
$scriptPath = $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $scriptPath))
$stage = (Resolve-Path -LiteralPath (Join-Path $repoRoot $PackageDir)).Path
$root = Join-Path $env:TEMP ("autov-deploy-check-" + [guid]::NewGuid().ToString("N").Substring(0, 8))
$pkgCopy = Join-Path $root "package"
$installDir = Join-Path $root "Autov Install"
$foreignDir = Join-Path $root "foreign"
$workspaceMarker = Join-Path $root "workspace-marker.txt"
$psExe = (Get-Process -Id $PID).Path

New-Item -ItemType Directory -Path $root, $pkgCopy, $foreignDir -Force | Out-Null
Copy-Item -Path (Join-Path $stage "*") -Destination $pkgCopy -Recurse -Force

$results = [System.Collections.Generic.List[object]]::new()

function Invoke-DeploymentScript {
    param([string]$Script, [string]$Dir, [string[]]$Extra = @())
    $arguments = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", $Script, "-InstallDir", $Dir) + $Extra
    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try {
        $output = & $psExe @arguments 2>&1 | Out-String
        $exitCode = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
    [pscustomobject]@{ exit = $exitCode; output = $output.Trim() }
}

function Add-Result {
    param([string]$Name, [bool]$Passed, [string]$Detail)
    $results.Add([pscustomobject]@{ name = $Name; passed = $Passed; detail = $Detail })
    Write-Output ("{0}: {1} ({2})" -f $(if ($Passed) { "PASS" } else { "FAIL" }), $Name, $Detail)
    if (-not $Passed) { throw "deployment check failed: $Name ($Detail)" }
}

$installScript = Join-Path $pkgCopy "install.ps1"
$rollbackScript = Join-Path $pkgCopy "rollback.ps1"
$uninstallScript = Join-Path $pkgCopy "uninstall.ps1"
$backupDir = "$installDir.rollback"
$originalDeployment = [System.IO.File]::ReadAllText((Join-Path $pkgCopy "DEPLOYMENT.md"))

# A. A tampered checksummed file must fail before installing anything.
[System.IO.File]::AppendAllText((Join-Path $pkgCopy "DEPLOYMENT.md"), "`nTAMPERED`n")
$tampered = Invoke-DeploymentScript -Script $installScript -Dir $installDir
Add-Result -Name "tampered_package_rejected" -Passed ($tampered.exit -ne 0 -and $tampered.output -match "Checksum mismatch" -and -not (Test-Path -LiteralPath $installDir)) -Detail ("exit={0}" -f $tampered.exit)

# Restore the original packaged file for the clean install.
[System.IO.File]::WriteAllText((Join-Path $pkgCopy "DEPLOYMENT.md"), $originalDeployment, (New-Object System.Text.UTF8Encoding($false)))

# B. Clean install into a directory whose path contains a space.
$clean = Invoke-DeploymentScript -Script $installScript -Dir $installDir
$installedFiles = @(Get-ChildItem -LiteralPath $installDir -Recurse -File)
$installedExes = @($installedFiles | Where-Object { $_.Extension -eq ".exe" })
Add-Result -Name "clean_install" -Passed ($clean.exit -eq 0 -and $installedFiles.Count -eq 15 -and $installedExes.Count -eq 7 -and -not (Test-Path -LiteralPath $backupDir)) -Detail ("exit={0} files={1} exes={2}" -f $clean.exit, $installedFiles.Count, $installedExes.Count)

# C. Upgrade: change a checksummed notice and update its SHA256SUMS entry.
[System.IO.File]::AppendAllText((Join-Path $pkgCopy "DEPLOYMENT.md"), "`nV2 marker`n")
$newHash = (Get-FileHash -LiteralPath (Join-Path $pkgCopy "DEPLOYMENT.md") -Algorithm SHA256).Hash.ToLowerInvariant()
$sumsPath = Join-Path $pkgCopy "SHA256SUMS.txt"
$sums = [System.IO.File]::ReadAllLines($sumsPath)
$replaced = $false
for ($index = 0; $index -lt $sums.Length; $index += 1) {
    if ($sums[$index] -match "^[0-9a-f]{64}  DEPLOYMENT\.md$") {
        $sums[$index] = "$newHash  DEPLOYMENT.md"
        $replaced = $true
    }
}
if (-not $replaced) { throw "SHA256SUMS.txt must list DEPLOYMENT.md" }
[System.IO.File]::WriteAllText($sumsPath, (($sums -join "`n") + "`n"), (New-Object System.Text.UTF8Encoding($false)))
$upgrade = Invoke-DeploymentScript -Script $installScript -Dir $installDir
$backupDeployment = if (Test-Path -LiteralPath (Join-Path $backupDir "DEPLOYMENT.md")) { [System.IO.File]::ReadAllText((Join-Path $backupDir "DEPLOYMENT.md")) } else { "" }
$upgradedDeployment = if (Test-Path -LiteralPath (Join-Path $installDir "DEPLOYMENT.md")) { [System.IO.File]::ReadAllText((Join-Path $installDir "DEPLOYMENT.md")) } else { "" }
$upgradedFiles = @(Get-ChildItem -LiteralPath $installDir -Recurse -File)
Add-Result -Name "upgrade_backs_up_previous" -Passed ($upgrade.exit -eq 0 -and (Test-Path -LiteralPath (Join-Path $backupDir "autov.exe")) -and $backupDeployment -eq $originalDeployment -and $upgradedDeployment -match "V2 marker" -and $upgradedFiles.Count -eq 15) -Detail ("exit={0} upgraded_files={1}" -f $upgrade.exit, $upgradedFiles.Count)

# D. Rollback restores the previous notice, binaries and removes the backup.
$rollback = Invoke-DeploymentScript -Script $rollbackScript -Dir $installDir
$rolledBackDeployment = [System.IO.File]::ReadAllText((Join-Path $installDir "DEPLOYMENT.md"))
$help = & (Join-Path $installDir "autov.exe") --help 2>&1 | Out-String
Add-Result -Name "rollback_restores_previous" -Passed ($rollback.exit -eq 0 -and -not (Test-Path -LiteralPath $backupDir) -and $rolledBackDeployment -eq $originalDeployment -and (Test-Path -LiteralPath (Join-Path $installDir "autov.exe")) -and $LASTEXITCODE -eq 0 -and $help -match "autov") -Detail ("exit={0}" -f $rollback.exit)

# E. Rollback refuses a backup that lacks the expected binaries and leaves the install intact.
New-Item -ItemType Directory -Path $backupDir -Force | Out-Null
[System.IO.File]::WriteAllText((Join-Path $backupDir "only-a-note.txt"), "not a backup")
$fakeRollback = Invoke-DeploymentScript -Script $rollbackScript -Dir $installDir
$stillInstalled = Test-Path -LiteralPath (Join-Path $installDir "autov.exe")
Add-Result -Name "rollback_rejects_incomplete_backup" -Passed ($fakeRollback.exit -ne 0 -and $fakeRollback.output -match "Refusing to roll back" -and $stillInstalled) -Detail ("exit={0}" -f $fakeRollback.exit)
Remove-Item -LiteralPath $backupDir -Recurse -Force

# F. Uninstall refuses a directory that is not an Autov installation.
[System.IO.File]::WriteAllText((Join-Path $foreignDir "keep.txt"), "user data")
$foreign = Invoke-DeploymentScript -Script $uninstallScript -Dir $foreignDir
Add-Result -Name "uninstall_rejects_foreign_directory" -Passed ($foreign.exit -ne 0 -and $foreign.output -match "Refusing to remove" -and (Test-Path -LiteralPath (Join-Path $foreignDir "keep.txt"))) -Detail ("exit={0}" -f $foreign.exit)

# G. Normal uninstall removes only the install directory, not nearby workspaces.
[System.IO.File]::WriteAllText($workspaceMarker, "workspace data")
$uninstall = Invoke-DeploymentScript -Script $uninstallScript -Dir $installDir
Add-Result -Name "uninstall_keeps_workspace_data" -Passed ($uninstall.exit -eq 0 -and -not (Test-Path -LiteralPath $installDir) -and (Test-Path -LiteralPath $workspaceMarker)) -Detail ("exit={0}" -f $uninstall.exit)

[pscustomobject]@{ package_dir = $stage; scenarios = $results } | ConvertTo-Json -Depth 5
Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
