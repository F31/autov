param(
    [Parameter(Mandatory = $true)][string]$InputPath,
    [Parameter(Mandatory = $true)][string]$OutputDir,
    [Parameter(Mandatory = $true)][string]$ResultJson
)

# G03 experiment-only PPTX render probe.
# - Opens the fixture read-only and untitled (Workbook/Presentation clone semantics).
# - Forces VBA automation security off (msoAutomationSecurityForceDisable = 3).
# - Exports the deck to PDF and per-slide PNGs via locally installed PowerPoint.
# - Never saves over the input fixture.
# This is a local reference baseline only; it is not a distributable renderer.

$ErrorActionPreference = 'Stop'
$result = [ordered]@{
    status = 'failed'
    input = $InputPath
    output_dir = $OutputDir
    powerpoint_version = $null
    automation_security = 'msoAutomationSecurityForceDisable (3)'
    opened_read_only = $true
    with_window = $false
    slide_count = 0
    hidden_slides = @()
    pdf_path = $null
    png_dir = $null
    error = $null
}

$app = $null
$pres = $null
try {
    New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
    $app = New-Object -ComObject PowerPoint.Application
    $result.powerpoint_version = [string]$app.Version
    $app.AutomationSecurity = 3
    $app.DisplayAlerts = 1
    $pres = $app.Presentations.Open($InputPath, $true, $true, $false)
    $result.slide_count = [int]$pres.Slides.Count
    $hidden = @()
    for ($index = 1; $index -le $pres.Slides.Count; $index++) {
        if ($pres.Slides.Item($index).SlideShowTransition.Hidden -eq -1) {
            $hidden += $index
        }
    }
    $result.hidden_slides = $hidden

    $pdfPath = Join-Path $OutputDir 'powerpoint-export.pdf'
    $pres.SaveAs($pdfPath, 32)
    $result.pdf_path = $pdfPath

    $pngDir = Join-Path $OutputDir 'png'
    New-Item -ItemType Directory -Force -Path $pngDir | Out-Null
    $pres.Export($pngDir, 'PNG', 1280, 720)
    $result.png_dir = $pngDir
    $result.status = 'rendered'
}
catch {
    $result.error = "$($_.Exception.GetType().FullName): $($_.Exception.Message)"
}
finally {
    if ($pres -ne $null) {
        try { $pres.Close() } catch { }
    }
    if ($app -ne $null) {
        try {
            $app.Quit()
            [System.Runtime.InteropServices.Marshal]::ReleaseComObject($app) | Out-Null
        }
        catch { }
    }
}

$result | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $ResultJson -Encoding UTF8
