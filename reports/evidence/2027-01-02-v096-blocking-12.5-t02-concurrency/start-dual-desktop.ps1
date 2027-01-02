param(
    [string]$Name = "a",
    [int]$Port = 9336,
    [string]$Workspace = "target\desktop-cdp-t02duo-ws",
    [string]$Profile = "target\desktop-cdp-t02duo-profile-a",
    [string]$Binary = "dist\autov-0.1.0-x86_64-pc-windows-msvc\bin\autov-desktop.exe"
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$workspacePath = Join-Path $root $Workspace
$profilePath = Join-Path $root $Profile
$binaryPath = Join-Path $root $Binary
if (-not (Test-Path $workspacePath)) { throw "workspace does not exist: $workspacePath" }
if (Test-Path $profilePath) { Remove-Item -Recurse -Force $profilePath }
New-Item -ItemType Directory -Path $profilePath -Force | Out-Null
$ffdir = 'C:\Users\32791\AppData\Local\Microsoft\WinGet\Packages\BtbN.FFmpeg.LGPL.Shared.8.1_Microsoft.Winget.Source_8wekyb3d8bbwe\ffmpeg-n8.1.3-27-g8dca1586f4-win64-lgpl-shared-8.1\bin'
$releaseDir = Join-Path $root 'target\x86_64-pc-windows-msvc\release'
$env:AUTOV_WORKSPACE = $workspacePath
$env:AUTOV_ACTOR = 'local-user'
$env:AUTOV_WORKER = Join-Path $releaseDir 'autov-worker.exe'
$env:AUTOV_FFMPEG = Join-Path $ffdir 'ffmpeg.exe'
$env:AUTOV_FFPROBE = Join-Path $ffdir 'ffprobe.exe'
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$Port"
$env:WEBVIEW2_USER_DATA_FOLDER = $profilePath
$out = Join-Path $root "target\desktop-cdp-duo-$Name.out.log"
$err = Join-Path $root "target\desktop-cdp-duo-$Name.err.log"
$process = Start-Process -FilePath $binaryPath -PassThru -RedirectStandardOutput $out -RedirectStandardError $err
Set-Content -Path (Join-Path $root "target\desktop-cdp-duo-$Name.pid") -Value $process.Id -Encoding ASCII
Set-Content -Path (Join-Path $root "target\desktop-cdp-duo-$Name.port") -Value $Port -Encoding ASCII
Start-Sleep -Seconds 8
Write-Output ("NAME=" + $Name + " PID=" + $process.Id + " EXITED=" + $process.HasExited + " PORT=" + $Port)
try {
    $targets = Invoke-RestMethod -Uri "http://127.0.0.1:$Port/json/list" -TimeoutSec 5
    Write-Output ("CDP_TARGETS=" + @($targets).Count)
} catch {
    Write-Output ("CDP_ERROR=" + $_.Exception.Message)
}
if (Test-Path $err) {
    Get-Content $err -Encoding UTF8 | Select-Object -Last 8
}
