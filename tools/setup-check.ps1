# Installs Kelpline with its setup, over itself while it is open, and takes it out again.
# Everything goes to a folder and an entry in Windows' list of apps that are only for this,
# so the user's own Kelpline, its shortcuts and its settings aren't touched. Needs a build
# with screen-check, the stand-ins, Inno Setup 7 and what setup\third-party\README.md lists.
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $StandIns,
    [Parameter(Mandatory)] [string] $WorkDir,
    [Parameter(Mandatory)] [string] $OutDir
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\common.ps1"
$entry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\KelplineCheck_is1'
if (Test-Path $entry) { throw 'An earlier check left KelplineCheck in the list of apps. Remove it there first.' }
$place = "$WorkDir\Programs\Kelpline"
if (Test-Path $WorkDir) { throw "$WorkDir has to be a new folder." }
New-Item -ItemType Directory -Force "$WorkDir\home\Desktop", $OutDir | Out-Null

$own = @{ LOCALAPPDATA = $env:LOCALAPPDATA; APPDATA = $env:APPDATA; USERPROFILE = $env:USERPROFILE }
# The setup's own program, which waits for the one that it starts from the temporary folder.
# With `-Wait` PowerShell would also wait for the Kelpline that an update opens.
function Start-Silent([string] $program, [string[]] $with, [switch] $Alone) {
    $wait = if ($Alone) { @{} } else { @{ Wait = $true } }
    $run = Start-Process $program -ArgumentList ($with + '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART') -PassThru @wait
    [void]$run.Handle
    if (-not $run.WaitForExit(90000)) { return -1 }
    $run.ExitCode
}
$kept = "$WorkDir\Kelpline"
$places = @("/DIR=`"$place`"", "/LOG=`"$OutDir\setup.log`"")
try {
    & "$PSScriptRoot\..\setup\build.ps1" -Check -Program $Exe -Out "$WorkDir\out" | Out-Null
    $setup = (Get-ChildItem "$WorkDir\out\*-setup.exe").FullName
    Test-That 'the setup is built' ([bool]$setup)

    # Kelpline finds its folders by these names. The setup asks Windows, so it is told.
    $env:LOCALAPPDATA = $WorkDir; $env:APPDATA = "$WorkDir\roaming"; $env:USERPROFILE = "$WorkDir\home"
    Test-That 'it installs without a question' ((Start-Silent $setup $places) -eq 0)
    foreach ($file in 'Kelpline.exe', 'unins000.exe', 'Licence.txt', 'extras\EqualizerAPO-x64-1.4.2.exe', 'extras\Equalizer APO - GPL 2.txt', 'extras\About Equalizer APO.txt') {
        Test-That "it brings $file" (Test-Path "$place\$file")
    }
    $listed = Get-ItemProperty $entry -ErrorAction SilentlyContinue
    Test-That 'Windows lists it, for this person only' ($listed.DisplayName -eq 'Kelpline' -and $listed.InstallLocation.TrimEnd('\') -eq $place)

    # The installed one is open while a newer one comes.
    $env:LOCALAPPDATA = $own.LOCALAPPDATA
    $Exe = "$place\Kelpline.exe"
    Start-Checked
    Save-Shot 'installed'
    $env:APPDATA = "$WorkDir\roaming"
    Test-That 'it installs over one that is open' ((Start-Silent $setup $places) -eq 0)
    Test-That 'the open one closed first' (Wait-Until { $script:app.HasExited } 3000)
    Test-That 'its settings are still there' (Test-Path "$kept\settings.json")
    Stop-Checked

    # The way that Kelpline updates itself: it starts the setup, which opens it again.
    $running = { Get-Process Kelpline -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $Exe } }
    Test-That 'a setup by hand opens nothing' (-not (& $running))
    $env:LOCALAPPDATA = $WorkDir
    Test-That 'an update installs without a question' ((Start-Silent $setup ($places + '/SP-', '/UPDATE=1') -Alone) -eq 0)
    Test-That 'and opens the new version' (Wait-Until { & $running } 10000)
    & $running | ForEach-Object { Start-Sleep -Milliseconds 1500; [KelpWindow]::Close([KelpWindow]::Find($_.Id)); if (-not $_.WaitForExit(8000)) { Stop-Process -Id $_.Id -Force -Confirm:$false } }

    $env:LOCALAPPDATA = $WorkDir
    [IO.File]::WriteAllText("$kept\library.json", '{"liked":[],"lists":[]}')
    Test-That 'it uninstalls without a question' ((Start-Silent "$place\unins000.exe" @()) -eq 0)
    Test-That 'the program is gone' (Wait-Until { -not (Test-Path $place) } 8000)
    Test-That 'so are the settings' (-not (Test-Path $kept))
    Test-That 'and the line in the list of apps' (-not (Test-Path $entry))

    # Music that is nowhere else is only removed when somebody says so.
    Test-That 'it installs once more' ((Start-Silent $setup $places) -eq 0)
    New-Item -ItemType Directory -Force $kept | Out-Null
    [IO.File]::WriteAllText("$kept\settings.json", '{"welcomed":true}')
    [IO.File]::WriteAllText("$kept\library.json", '{"liked":[{"uri":"a"}],"lists":[]}')
    [void](Start-Silent "$place\unins000.exe" @())
    Test-That 'a silent uninstall keeps songs that are only here' ((Test-Path "$kept\library.json") -and -not (Test-Path "$kept\settings.json"))
} finally {
    Stop-Checked
    $env:LOCALAPPDATA = $WorkDir; $env:APPDATA = "$WorkDir\roaming"; $env:USERPROFILE = "$WorkDir\home"
    if (Test-Path "$place\unins000.exe") { [void](Start-Silent "$place\unins000.exe" @()) }
    foreach ($name in $own.Keys) { Set-Item "Env:\$name" $own[$name] }
}
if ($script:failed) { "$script:failed failed"; exit 1 }
'all passed'
