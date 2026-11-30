<#
.SYNOPSIS
  Downloads the speech models Familiar needs into the models folder.

.DESCRIPTION
  All files come from the official sherpa-onnx GitHub releases
  (https://github.com/k2-fsa/sherpa-onnx/releases). About 435 MB to download,
  514 MB on disk. Anything already present is skipped.

.EXAMPLE
  .\scripts\fetch-models.ps1
#>
param(
    [string]$Destination = (Join-Path $PSScriptRoot '..\models')
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'  # Invoke-WebRequest is far slower with the progress bar
$releases = 'https://github.com/k2-fsa/sherpa-onnx/releases/download'

# Archives unpack into a folder with the same name as the archive.
$archives = @(
    'tts-models/kokoro-en-v0_19.tar.bz2',                                         # voice
    'kws-models/sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01.tar.bz2',    # wake phrase
    'asr-models/sherpa-onnx-moonshine-base-en-quantized-2026-02-27.tar.bz2'       # transcription
)
$files = @(
    'asr-models/silero_vad.onnx',    # voice activity detection
    'tts-models/lexicon-en-us.txt'   # pronunciation dictionary, used only by the spike's comparison
)

New-Item -ItemType Directory -Force $Destination | Out-Null
$Destination = (Resolve-Path $Destination).Path

foreach ($item in $archives) {
    $archive = Split-Path $item -Leaf
    $folder = Join-Path $Destination ($archive -replace '\.tar\.bz2$', '')
    if (Test-Path $folder) { Write-Host "have  $archive"; continue }
    Write-Host "fetch $archive"
    $download = Join-Path $Destination $archive
    Invoke-WebRequest "$releases/$item" -OutFile $download
    tar -xf $download -C $Destination
    if ($LASTEXITCODE -ne 0) { throw "could not unpack $archive" }
    Remove-Item $download
}

foreach ($item in $files) {
    $target = Join-Path $Destination (Split-Path $item -Leaf)
    if (Test-Path $target) { Write-Host "have  $(Split-Path $item -Leaf)"; continue }
    Write-Host "fetch $(Split-Path $item -Leaf)"
    Invoke-WebRequest "$releases/$item" -OutFile $target
}

Write-Host "models are in $Destination"
