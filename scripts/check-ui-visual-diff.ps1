[CmdletBinding()]
param(
  [int]$Port = 9333,
  [string]$Out = "target/ui32-visual-diff",
  [string]$BaselineStamp = "2026-12-23-r4",
  [switch]$SkipCapture,
  [string]$Python = "python"
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$outRoot = Join-Path $repo $Out
$baselineRoot = Join-Path $repo "reports/ui-baselines"
$node = (Get-Command node -ErrorAction Stop).Source
$pythonScript = Join-Path $repo "scripts/check-ui-baseline-diff.py"
$allowlist = Join-Path $repo "scripts/ui-visual-diff-allowlist.json"

$sets = @(
  @{ name = "workbench"; baseline = "$BaselineStamp-workbench"; current = "workbench"; kind = "baseline"; state = "current" },
  @{ name = "matrix"; baseline = "$BaselineStamp-desktop-matrix"; current = "matrix"; kind = "baseline"; state = "all" },
  @{ name = "variants"; baseline = "$BaselineStamp-desktop-variants"; current = "variants"; kind = "baseline"; state = "variants" },
  @{ name = "overlays"; baseline = "$BaselineStamp-desktop-overlays"; current = "overlays"; kind = "baseline"; state = "overlays" },
  @{ name = "faults"; baseline = "$BaselineStamp-desktop-faults"; current = "faults"; kind = "fault-bridge" },
  @{ name = "fault-export"; baseline = "$BaselineStamp-desktop-fault-export"; current = "fault-export"; kind = "fault-export" }
)

if (-not $SkipCapture) {
  New-Item -ItemType Directory -Force -Path $outRoot | Out-Null
  foreach ($item in $sets) {
    $currentDir = Join-Path $outRoot $item.current
    $log = Join-Path $outRoot ("capture-" + $item.name + ".log")
    if ($item.kind -eq "baseline") {
      & $node (Join-Path $repo "scripts/capture-ui-baseline.mjs") --port $Port --preset desktop --states $item.state --out $currentDir *> $log
    } elseif ($item.kind -eq "fault-bridge") {
      & $node (Join-Path $repo "scripts/capture-ui-fault-bridge.mjs") --port $Port --out $currentDir *> $log
    } else {
      & $node (Join-Path $repo "scripts/capture-ui-fault-export.mjs") --port $Port --out $currentDir *> $log
    }
    if ($LASTEXITCODE -ne 0) {
      throw "UI capture failed for $($item.name); see $log"
    }
  }
}

$diffArgs = @(
  $pythonScript,
  "--out", (Join-Path $outRoot "diff"),
  "--allowlist", $allowlist
)
foreach ($item in $sets) {
  $diffArgs += @(
    "--set", $item.name,
    (Join-Path $baselineRoot $item.baseline),
    (Join-Path $outRoot $item.current)
  )
}
& $Python @diffArgs
exit $LASTEXITCODE
