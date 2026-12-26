# Runs test tones through Equalizer APO's own test tool with the settings that Kelpline
# has in place right now, and prints how much each pitch is raised or lowered. It
# plays nothing and changes no settings. Needs Python and Equalizer APO.
param([string] $WorkDir = "$env:TEMP\kelpline-tones")
$ErrorActionPreference = 'Stop'
$folder = (Get-ItemProperty 'HKLM:\SOFTWARE\EqualizerAPO').InstallPath
New-Item -ItemType Directory -Force $WorkDir | Out-Null
python "$PSScriptRoot\tones.py" make "$WorkDir\in.wav"
$run = Start-Process "$folder\Benchmark.exe" -ArgumentList '-i', "`"$WorkDir\in.wav`"", '-o', "`"$WorkDir\out.wav`"", '--nopause' -NoNewWindow -Wait -PassThru -RedirectStandardOutput "$WorkDir\log.txt"
if ($run.ExitCode -ne 0) { throw "Benchmark.exe ended with $($run.ExitCode)" }
python "$PSScriptRoot\tones.py" compare "$WorkDir\in.wav" "$WorkDir\out.wav"
