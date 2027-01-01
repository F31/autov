param(
    [string]$PackageDir = "dist\autov-0.1.0-x86_64-pc-windows-msvc",
    [string]$SourcePath = "examples\golden-b\lesson.mp4"
)

$ErrorActionPreference = "Stop"
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent $scriptDir
$stage = (Resolve-Path -LiteralPath (Join-Path $repoRoot $PackageDir)).Path
$source = (Resolve-Path -LiteralPath (Join-Path $repoRoot $SourcePath)).Path
$zipPath = "$stage.zip"
$root = Join-Path $env:TEMP ("autov-resource-" + [guid]::NewGuid().ToString("N").Substring(0, 8))
$installDir = Join-Path $root "install"
$workspace = Join-Path $root "workspace"
$logs = Join-Path $root "logs"
New-Item -ItemType Directory -Path $workspace -Force | Out-Null
New-Item -ItemType Directory -Path $logs -Force | Out-Null

$stageFiles = @(Get-ChildItem -LiteralPath $stage -Recurse -File)
$stageBytes = [long](($stageFiles | Measure-Object Length -Sum).Sum)

& (Join-Path $stage "install.ps1") -InstallDir $installDir 2>&1 | Out-Null
$installedFiles = @(Get-ChildItem -LiteralPath $installDir -Recurse -File)
$installedBytes = [long](($installedFiles | Measure-Object Length -Sum).Sum)

$cli = Join-Path $installDir "autov.exe"
$env:AUTOV_WORKER = Join-Path $installDir "autov-worker.exe"
$env:AUTOV_FFMPEG = (Get-Command ffmpeg).Source
$env:AUTOV_FFPROBE = (Get-Command ffprobe).Source
$env:AUTOV_WORKSPACE = $workspace

function Get-StageProcs {
    Get-Process -Name "autov", "autov-core-host", "autov-worker" -ErrorAction SilentlyContinue |
        Where-Object {
            $_.Path -and $_.Path.StartsWith($installDir, [System.StringComparison]::OrdinalIgnoreCase)
        }
}

function Get-ProcessTreeSample {
    param([int[]]$RootIds)
    $snapshot = @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue |
        Select-Object ProcessId, ParentProcessId, Name, WorkingSetSize, PrivatePageCount)
    $byId = @{}
    $children = @{}
    foreach ($item in $snapshot) {
        $processId = [int]$item.ProcessId
        $parentId = [int]$item.ParentProcessId
        $byId[$processId] = $item
        if (-not $children.ContainsKey($parentId)) {
            $children[$parentId] = @()
        }
        $children[$parentId] += $item
    }
    $seen = @{}
    $queue = New-Object 'System.Collections.Generic.Queue[int]'
    foreach ($rootId in $RootIds) {
        if ($byId.ContainsKey($rootId) -and -not $seen.ContainsKey($rootId)) {
            $seen[$rootId] = $true
            $queue.Enqueue($rootId)
        }
    }
    $sample = @()
    while ($queue.Count -gt 0) {
        $currentId = $queue.Dequeue()
        $sample += $byId[$currentId]
        if ($children.ContainsKey($currentId)) {
            foreach ($child in @($children[$currentId])) {
                $childId = [int]$child.ProcessId
                if (-not $seen.ContainsKey($childId)) {
                    $seen[$childId] = $true
                    $queue.Enqueue($childId)
                }
            }
        }
    }
    $sample
}

function Invoke-Measured {
    param([string]$Name, [string[]]$Arguments)
    $outFile = Join-Path $logs "$Name.out.txt"
    $errFile = Join-Path $logs "$Name.err.txt"
    $peak = @{
        cli = 0.0
        cliPrivate = 0.0
        host = 0.0
        hostPrivate = 0.0
        worker = 0.0
        workerPrivate = 0.0
        child = 0.0
        childPrivate = 0.0
        tree = 0.0
        treePrivate = 0.0
        observed = @{}
    }
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    $process = Start-Process -FilePath $cli -ArgumentList $Arguments -PassThru `
        -RedirectStandardOutput $outFile -RedirectStandardError $errFile -WindowStyle Hidden
    $null = $process.Handle
    while (-not $process.HasExited) {
        try {
            $rootIds = @([int]$process.Id)
            foreach ($stageProcess in @(Get-StageProcs)) {
                $rootIds += [int]$stageProcess.Id
            }
            $treeSample = @(Get-ProcessTreeSample -RootIds $rootIds)
            $treeWsBytes = 0.0
            $treePrivateBytes = 0.0
            foreach ($candidate in $treeSample) {
                $wsBytes = [double]$candidate.WorkingSetSize
                $privateBytes = [double]$candidate.PrivatePageCount
                $treeWsBytes += $wsBytes
                $treePrivateBytes += $privateBytes
                $processName = [string]$candidate.Name
                if ($processName -ieq "autov.exe") {
                    if ($wsBytes -gt $peak.cli) { $peak.cli = $wsBytes }
                    if ($privateBytes -gt $peak.cliPrivate) { $peak.cliPrivate = $privateBytes }
                } elseif ($processName -ieq "autov-core-host.exe") {
                    if ($wsBytes -gt $peak.host) { $peak.host = $wsBytes }
                    if ($privateBytes -gt $peak.hostPrivate) { $peak.hostPrivate = $privateBytes }
                } elseif ($processName -ieq "autov-worker.exe") {
                    if ($wsBytes -gt $peak.worker) { $peak.worker = $wsBytes }
                    if ($privateBytes -gt $peak.workerPrivate) { $peak.workerPrivate = $privateBytes }
                } else {
                    $peak.observed[$processName] = $true
                    if ($processName -ine "conhost.exe") {
                        if ($wsBytes -gt $peak.child) { $peak.child = $wsBytes }
                        if ($privateBytes -gt $peak.childPrivate) { $peak.childPrivate = $privateBytes }
                    }
                }
            }
            if ($treeWsBytes -gt $peak.tree) { $peak.tree = $treeWsBytes }
            if ($treePrivateBytes -gt $peak.treePrivate) { $peak.treePrivate = $treePrivateBytes }
        } catch {
        }
        Start-Sleep -Milliseconds 5
    }
    $watch.Stop()
    $process.WaitForExit()
    [pscustomobject]@{
        name = $Name
        exit_code = $process.ExitCode
        elapsed_ms = $watch.ElapsedMilliseconds
        cli_peak_ws_mb = [math]::Round($peak.cli / 1MB, 2)
        cli_peak_private_mb = [math]::Round($peak.cliPrivate / 1MB, 2)
        host_peak_ws_mb = [math]::Round($peak.host / 1MB, 2)
        host_peak_private_mb = [math]::Round($peak.hostPrivate / 1MB, 2)
        worker_peak_ws_mb = [math]::Round($peak.worker / 1MB, 2)
        worker_peak_private_mb = [math]::Round($peak.workerPrivate / 1MB, 2)
        child_peak_ws_mb = [math]::Round($peak.child / 1MB, 2)
        child_peak_private_mb = [math]::Round($peak.childPrivate / 1MB, 2)
        tree_peak_ws_mb = [math]::Round($peak.tree / 1MB, 2)
        tree_peak_private_mb = [math]::Round($peak.treePrivate / 1MB, 2)
        observed_descendants = @($peak.observed.Keys | Sort-Object)
        out_file = $outFile
    }
}

function Get-IdleHostSample {
    param([string]$Label)
    $hostProc = Get-StageProcs | Where-Object { $_.ProcessName -eq "autov-core-host" } | Select-Object -First 1
    if ($null -eq $hostProc) {
        return [pscustomobject]@{ label = $Label; host_id = $null; host_ws_mb = $null; host_private_mb = $null }
    }
    [pscustomobject]@{
        label = $Label
        host_id = $hostProc.Id
        host_ws_mb = [math]::Round($hostProc.WorkingSet64 / 1MB, 2)
        host_private_mb = [math]::Round($hostProc.PrivateMemorySize64 / 1MB, 2)
    }
}

$fresh = Invoke-Measured -Name "fresh-info" -Arguments @("--workspace", $workspace, "info")
$wsAfterFresh = @(Get-ChildItem -LiteralPath $workspace -Recurse -File)
$freshWorkspaceBytes = [long](($wsAfterFresh | Measure-Object Length -Sum).Sum)
$idleAfterFresh = Get-IdleHostSample -Label "idle-after-fresh"

$warmOne = Invoke-Measured -Name "warm-info-1" -Arguments @("--workspace", $workspace, "info")
$warmTwo = Invoke-Measured -Name "warm-info-2" -Arguments @("--workspace", $workspace, "info")
$warmThree = Invoke-Measured -Name "warm-info-3" -Arguments @("--workspace", $workspace, "info")

$idleSamples = @()
for ($index = 0; $index -lt 3; $index += 1) {
    Start-Sleep -Seconds 1
    $idleSamples += Get-IdleHostSample -Label "idle-$index"
}

$hostProcs = @(Get-StageProcs | Where-Object { $_.ProcessName -eq "autov-core-host" })
foreach ($hostProc in $hostProcs) {
    Stop-Process -Id $hostProc.Id -Force -ErrorAction SilentlyContinue
}
Start-Sleep -Milliseconds 800
$restart = Invoke-Measured -Name "restart-info" -Arguments @("--workspace", $workspace, "info")
$idleAfterRestart = Get-IdleHostSample -Label "idle-after-restart"

$probe = Invoke-Measured -Name "probe" -Arguments @("--workspace", $workspace, "probe", "--source", $source)
$wsAfterProbe = @(Get-ChildItem -LiteralPath $workspace -Recurse -File)
$probeWorkspaceBytes = [long](($wsAfterProbe | Measure-Object Length -Sum).Sum)

Start-Sleep -Seconds 2
$idleAfterProbe = Get-IdleHostSample -Label "idle-after-probe"

$renderProjectId = "resource-render"
$renderProjectCreate = Invoke-Measured -Name "render-project-create" -Arguments @("--workspace", $workspace, "project", "create", "--name", "resource-render", "--id", $renderProjectId, "--title", "ResourceRender", "--actor", "measure")
$renderProjectCreateJson = Get-Content -LiteralPath $renderProjectCreate.out_file -Raw -ErrorAction SilentlyContinue | ConvertFrom-Json
$renderInitialRevision = $renderProjectCreateJson.content.initial_revision.revision_id
$renderCommandsPath = Join-Path $logs "render-commands.json"
$renderCommandsJson = @'
[
  {"command":"add_scene","scene_id":"scene-1","duration":{"ticks":1,"timebase_num":1,"timebase_den":1}},
  {"command":"set_primary_placement","placement":{"mode":"sequential","ordered_refs":["scene-1"],"constraints":[]}}
]
'@
[System.IO.File]::WriteAllText($renderCommandsPath, $renderCommandsJson, (New-Object System.Text.UTF8Encoding($false)))
$renderApply = Invoke-Measured -Name "render-apply-scene" -Arguments @("--workspace", $workspace, "apply", "--project", $renderProjectId, "--commands", $renderCommandsPath, "--base", $renderInitialRevision, "--key", "measure-scene", "--actor", "measure")
$render = Invoke-Measured -Name "render" -Arguments @("--workspace", $workspace, "render", "--project", $renderProjectId, "--fps", "30", "--font", "Noto=C:/Windows/Fonts/NotoSansSC-VF.ttf")
$renderStdout = Get-Content -LiteralPath $render.out_file -Raw -ErrorAction SilentlyContinue
$renderJson = $null
try {
    $renderJson = $renderStdout | ConvertFrom-Json
} catch {
}
$renderJob = $null
if ($null -ne $renderJson) {
    $renderArtifact = @($renderJson.content.artifacts) | Select-Object -First 1
    $renderJob = [pscustomobject]@{
        response = $renderJson.response
        state = $renderJson.content.job.state
        kind = $renderJson.content.job.kind
        completed_nodes = $renderJson.content.job.progress.completed_nodes
        total_nodes = $renderJson.content.job.progress.total_nodes
        artifact_kind = $renderArtifact.artifact.kind
        artifact_media_type = $renderArtifact.artifact.media_type
        artifact_byte_len = $renderArtifact.artifact.byte_len
    }
}
$wsAfterRender = @(Get-ChildItem -LiteralPath $workspace -Recurse -File)
$renderWorkspaceBytes = [long](($wsAfterRender | Measure-Object Length -Sum).Sum)
Start-Sleep -Seconds 2
$idleAfterRender = Get-IdleHostSample -Label "idle-after-render"

$hostProcsToStop = @(Get-StageProcs | Where-Object { $_.ProcessName -eq "autov-core-host" })
foreach ($hostProc in $hostProcsToStop) {
    Stop-Process -Id $hostProc.Id -Force -ErrorAction SilentlyContinue
}
Start-Sleep -Milliseconds 500

$probeStdout = Get-Content -LiteralPath $probe.out_file -Raw -ErrorAction SilentlyContinue
$probeStderr = Get-Content -LiteralPath (Join-Path $logs "probe.err.txt") -Raw -ErrorAction SilentlyContinue
$freshStdout = Get-Content -LiteralPath $fresh.out_file -Raw -ErrorAction SilentlyContinue

$manifest = Get-Content -LiteralPath (Join-Path $stage "manifest.json") -Raw -Encoding UTF8 | ConvertFrom-Json
$zipHash = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
$ffmpegPath = (Get-Command ffmpeg).Source
$ffprobePath = (Get-Command ffprobe).Source
$ffmpegVersion = (& ffmpeg -version 2>&1 | Select-Object -First 1)
$ffmpegDir = Split-Path -Parent $ffmpegPath
$ffmpegDirBytes = [long](@(Get-ChildItem -LiteralPath $ffmpegDir -File) | Measure-Object Length -Sum).Sum
$webview2Version = $null
try {
    $webview2Version = (Get-ItemProperty -Path "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" -ErrorAction Stop).pv
} catch {
}

$result = [pscustomobject]@{
    generated_at = [DateTime]::UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ")
    package = [pscustomobject]@{
        zip_bytes = (Get-Item -LiteralPath $zipPath).Length
        zip_sha256 = $zipHash
        extracted_files = $stageFiles.Count
        extracted_bytes = $stageBytes
        manifest_git_commit = $manifest.git_commit
        manifest_git_tracked_dirty = $manifest.git_tracked_dirty
        binary_files = @($stageFiles | Where-Object { $_.Directory.Name -eq "bin" -and $_.Extension -eq ".exe" }).Count
    }
    installed = [pscustomobject]@{
        files = $installedFiles.Count
        bytes = $installedBytes
        include = @($installedFiles | ForEach-Object {
            [pscustomobject]@{ relative = $_.FullName.Substring($installDir.Length + 1); bytes = $_.Length }
        })
    }
    executable_sizes = @($installedFiles | Where-Object { $_.Extension -eq ".exe" } | Sort-Object Name | ForEach-Object {
        [pscustomobject]@{ name = $_.Name; bytes = $_.Length }
    })
    external_runtime = [pscustomobject]@{
        ffmpeg_path = $ffmpegPath
        ffmpeg_bytes = (Get-Item -LiteralPath $ffmpegPath).Length
        ffprobe_path = $ffprobePath
        ffprobe_bytes = (Get-Item -LiteralPath $ffprobePath).Length
        ffmpeg_version = $ffmpegVersion
        ffmpeg_directory_bytes = $ffmpegDirBytes
        webview2_installed_version = $webview2Version
        bundled = $false
    }
    workspace_after_fresh = [pscustomobject]@{ files = $wsAfterFresh.Count; bytes = $freshWorkspaceBytes }
    workspace_after_probe = [pscustomobject]@{ files = $wsAfterProbe.Count; bytes = $probeWorkspaceBytes }
    workspace_after_render = [pscustomobject]@{ files = $wsAfterRender.Count; bytes = $renderWorkspaceBytes }
    fresh_info = $fresh
    warm_info_1 = $warmOne
    warm_info_2 = $warmTwo
    warm_info_3 = $warmThree
    restart_info = $restart
    probe = $probe
    idle_after_fresh = $idleAfterFresh
    idle_samples = $idleSamples
    idle_after_restart = $idleAfterRestart
    idle_after_probe = $idleAfterProbe
    idle_after_render = $idleAfterRender
    render_project_create = $renderProjectCreate
    render_apply = $renderApply
    render = $render
    render_job = $renderJob
    render_stdout_head = ($renderStdout -split "`n" | Select-Object -First 24) -join "`n"
    probe_stdout_head = ($probeStdout -split "`n" | Select-Object -First 12) -join "`n"
    probe_stderr = $probeStderr
    fresh_stdout_head = ($freshStdout -split "`n" | Select-Object -First 12) -join "`n"
}

$result | ConvertTo-Json -Depth 8
Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
exit 0
