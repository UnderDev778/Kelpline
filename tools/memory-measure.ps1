# Goes through the same steps each time and prints how much memory Kelpline uses after
# each, as Task Manager counts it. Uses stand-ins with covers as large as Spotify's.
# Build with --release --features screen-check, because a debug build uses more.
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $StandIns,
    [Parameter(Mandatory)] [string] $WorkDir,
    [string] $Theme = 'kelp',
    [switch] $Details
)
$ErrorActionPreference = 'Stop'
$OutDir = "$WorkDir\shots"
. "$PSScriptRoot\common.ps1"
Add-Type -Path "$PSScriptRoot\memory.cs"
function Write-Memory([string] $after) {
    $use = (Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$($app.Id)").WorkingSetPrivate / 1MB
    $app.Refresh()
    '{0,-34} {1,5:n1} MB in use, {2,5:n1} MB reserved' -f $after, $use, ($app.PrivateMemorySize64 / 1MB)
    if ($Details) { [Mem]::Read($app.Id, 12) | ForEach-Object { "      $_" } }
}
try {
    Start-Checked -Size '1280x800' -Settings @{ linked = $true; look = @{ skin = $Theme } }
    Start-Sleep -Seconds 4; Write-Memory 'opened, a song plays'
    foreach ($y in 295, 349, 403, 457) { Push-Click 140 $y 900; Push-Wheel -14 600 450 }
    Write-Memory 'four playlists scrolled'
    foreach ($i in 1..6) { [KelpWindow]::Key($h, 0x27, $true); Start-Sleep -Milliseconds 700 }
    [KelpWindow]::Key($h, 0xBC, $true); Start-Sleep -Milliseconds 900; Push-Wheel -40 600 450
    [KelpWindow]::Key($h, 0x24, $false); Push-Click 140 106 1200
    Write-Memory 'six songs on, settings, home'
    Start-Sleep -Seconds 20; Write-Memory 'twenty seconds later'
    [KelpWindow]::Activate($h, $false); Start-Sleep -Seconds 8; Write-Memory 'another window is in front'
    [KelpWindow]::Activate($h, $true); Start-Sleep -Seconds 3; Write-Memory 'and back again'
    Save-Shot 'back'
} finally { Stop-Checked }
