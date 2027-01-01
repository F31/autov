param(
    [string]$ModelDir = "E:\models",
    [string]$PythonPath = ""
)

$ErrorActionPreference = "Stop"

$pythonExe = $null
if ($PythonPath) {
    if (Test-Path -LiteralPath $PythonPath) {
        $pythonExe = (Resolve-Path -LiteralPath $PythonPath).Path
    }
} else {
    $python = Get-Command python -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -ne $python) {
        $pythonExe = $python.Source
    }
}

$runtime = [ordered]@{}
foreach ($name in @("llama-server", "llama-cli", "ollama", "main.exe")) {
    $command = Get-Command $name -ErrorAction SilentlyContinue | Select-Object -First 1
    $runtime[$name] = if ($null -eq $command) { $null } else { $command.Source }
}

$models = @()
if (Test-Path -LiteralPath $ModelDir) {
    $models = @(Get-ChildItem -LiteralPath $ModelDir -File -ErrorAction SilentlyContinue |
        Where-Object { $_.Extension -in ".gguf", ".ggml" } |
        ForEach-Object {
            [pscustomobject]@{
                name = $_.Name
                bytes = $_.Length
            }
        })
}

$packages = @()
if ($pythonExe) {
    $packages = @(& $pythonExe -m pip list 2>$null |
        Where-Object { $_ -match "^(llama|ollama|transformers|torch|onnx|openai)" } |
        ForEach-Object { $_.Trim() })
}

[pscustomobject]@{
    generated_at = [DateTime]::UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ")
    model_dir = $ModelDir
    model_files = $models
    runtime_commands = [pscustomobject]$runtime
    python = [pscustomobject]@{
        path = $pythonExe
        matching_packages = $packages
    }
} | ConvertTo-Json -Depth 6
