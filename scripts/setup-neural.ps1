<#
.SYNOPSIS
    Installs optional offline Neural English voice dependencies (sherpa-onnx-node + ONNX models).
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\scripts\setup-neural.ps1
#>
$ErrorActionPreference = 'Stop'
$RepoRoot  = Split-Path -Parent $PSScriptRoot
$NeuralDir = Join-Path $RepoRoot "neural"

Write-Host "=== R.A.V.E.N Optional Local Neural Voice Setup ===" -ForegroundColor Cyan

if (-not (Get-Command node -ErrorAction SilentlyContinue) -or -not (Get-Command npm -ErrorAction SilentlyContinue)) {
    throw "Node.js 18+ and npm are required on PATH for Neural English mode."
}

Push-Location $NeuralDir
try {
    Write-Host "[1/4] Installing sherpa-onnx-node runtime..." -ForegroundColor Yellow
    npm ci
    if ($LASTEXITCODE -ne 0) { throw "npm ci failed" }

    $noisePath = Join-Path $NeuralDir "noise.onnx"
    if (-not (Test-Path $noisePath)) {
        Write-Host "[2/4] Downloading GTCRN noise suppression model..." -ForegroundColor Yellow
        Invoke-WebRequest -UseBasicParsing `
            -Uri "https://github.com/k2-fsa/sherpa-onnx/releases/download/speech-enhancement-models/gtcrn_simple.onnx" `
            -OutFile $noisePath
    }

    $speakerPath = Join-Path $NeuralDir "speaker.onnx"
    if (-not (Test-Path $speakerPath)) {
        Write-Host "[3/4] Downloading CAMPPlus speaker embedding model..." -ForegroundColor Yellow
        Invoke-WebRequest -UseBasicParsing `
            -Uri "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx" `
            -OutFile $speakerPath
    }

    $asrDir = Join-Path $NeuralDir "sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06"
    if (-not (Test-Path $asrDir)) {
        Write-Host "[4/4] Downloading & extracting Streaming Zipformer English ASR model..." -ForegroundColor Yellow
        $archive = Join-Path $NeuralDir "asr.tar.bz2"
        Invoke-WebRequest -UseBasicParsing `
            -Uri "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06.tar.bz2" `
            -OutFile $archive
        tar -xjf $archive
        Remove-Item -Force $archive -ErrorAction SilentlyContinue
    }

    Write-Host ""
    Write-Host "Neural English voice setup complete! Running protocol self-test..." -ForegroundColor Green
    node protocol.test.cjs
} finally {
    Pop-Location
}
