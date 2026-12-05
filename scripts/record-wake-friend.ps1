# Records 500 takes of "nexus", "hey nexus" and "okay nexus" for testing the NEXUS wake word.
# Nothing is uploaded. Stop with Ctrl+C and run again to carry on where you left off.
# Guide: docs/testing/record-wake-words.md
param([string]$Speaker = 'friend1', [int]$Target = 500)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
if ($Speaker -notmatch '^[a-z0-9]+$') { throw 'Speaker is a short id such as friend1: small letters and digits, no real names.' }

$py = '.\.venv-record\Scripts\python.exe'
if (-not (Test-Path $py)) {
    $base = if (Get-Command py -ErrorAction SilentlyContinue) { 'py' } else { 'python' }
    Write-Host 'First run: setting up a small Python environment (downloads sounddevice and numpy).'
    if ($base -eq 'py') { & py -3 -m venv .venv-record } else { & python -m venv .venv-record }
    if (-not (Test-Path $py)) { throw 'Install Python 3.10 or newer from python.org, then run this again.' }
}
& $py -c "import sounddevice, numpy" 2>$null
if ($LASTEXITCODE -ne 0) {
    & $py -m pip install --quiet sounddevice numpy
    if ($LASTEXITCODE -ne 0) { throw 'Could not install sounddevice and numpy. Check the internet connection and run again.' }
}

$env:PYTHONIOENCODING = 'utf-8'
Write-Host "`nEach take: press Enter, say the words straight away (2.5 seconds), then press Enter again."
& $py scripts\voice_eval_set.py --dir friend_recordings record --speaker $Speaker --session set1 --device laptop-mic --section wake --target $Target --like-app

$done = @(Get-Content friend_recordings\manifest.jsonl -ErrorAction SilentlyContinue).Count
Write-Host "`n$done of $Target recorded."
if ($done -gt 0) {
    $zip = "wake-$Speaker.zip"
    Compress-Archive -Path friend_recordings\* -DestinationPath $zip -Force
    Write-Host "Send this file to the person who asked you (not through git): $((Resolve-Path $zip).Path)"
}
