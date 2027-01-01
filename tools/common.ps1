# Shared by the on-screen checks: starts Kelpline with stand-ins for Spotify and
# Soloist in a data folder of its own, drives it and looks at the result.
# Dot-source it, call Start-Checked, and call Stop-Checked in a finally block.
Add-Type -Path "$PSScriptRoot\window.cs" -ReferencedAssemblies System.Drawing
[void][KelpWindow]::SetProcessDPIAware()
$script:failed = 0
$script:started = @()
$script:realData = $env:LOCALAPPDATA

function Test-That([string] $name, [bool] $ok) {
    if ($ok) { "PASS  $name" } else { "FAIL  $name"; $script:failed++ }
}
function Wait-Until([scriptblock] $test, [int] $ms = 5000) {
    $end = (Get-Date).AddMilliseconds($ms)
    while ((Get-Date) -lt $end) { if (& $test) { return $true }; Start-Sleep -Milliseconds 80 }
    return $false
}
function Read-Log([string] $file) {
    if (-not (Test-Path $file)) { return '' }
    $s = [IO.File]::Open($file, 'Open', 'Read', 'ReadWrite, Delete')
    try { (New-Object IO.StreamReader $s).ReadToEnd() } finally { $s.Dispose() }
}
function Test-Asked([string] $pattern) { Wait-Until { (Read-Log "$WorkDir\requests.log") -match $pattern } }
function Measure-Asked([string] $pattern) { ([regex]::Matches((Read-Log "$WorkDir\requests.log"), $pattern)).Count }
function Test-Told([string] $pattern) { Wait-Until { (Read-Log "$script:data\commands.log") -match $pattern } }
function Read-Settings { Read-Log "$WorkDir\Kelpline\settings.json" | ConvertFrom-Json }
function Save-Shot([string] $name) { [void][KelpWindow]::Save($script:h, "$OutDir\$name.png") }
function Push-Click([int] $x, [int] $y, [int] $wait = 350) { [KelpWindow]::Click($script:h, $x, $y); Start-Sleep -Milliseconds $wait }
function Push-Wheel([int] $steps, [int] $x = 800, [int] $y = 450) {
    for ($i = 0; $i -lt [Math]::Abs($steps); $i++) { [KelpWindow]::Wheel($script:h, $x, $y, [Math]::Sign($steps)); Start-Sleep -Milliseconds 20 }
    Start-Sleep -Milliseconds 500
}

# Whether the app ends by itself and says all is well. Windows can take seconds
# more to clean up after it when the graphics card is busy, so that isn't timed.
function Test-Ended([int] $ms = 5000) { (Wait-Until { $script:app.HasExited } $ms) -and $script:app.ExitCode -eq 0 }
# `$Settings` is what settings.json holds, besides where the player is.
function Start-Checked([hashtable] $Settings = @{}, [string] $Size = '1280x720', [switch] $OwnPlayer, [hashtable] $Environment = @{}, [string] $Log = '', [string] $LeftOver = '') {
    $script:data = "$WorkDir\soloist\data"
    New-Item -ItemType Directory -Force $script:data, "$WorkDir\Kelpline", $OutDir | Out-Null
    # The suggestions of the last time have covers from a made-up service that is gone.
    Remove-Item "$WorkDir\Kelpline\picks.json" -ErrorAction SilentlyContinue
    Remove-Item "$WorkDir\api.port", "$script:data\ws.port", "$script:data\commands.log", "$script:data\started.log" -ErrorAction SilentlyContinue
    $script:started += Start-Process "$StandIns\stand_in_api.exe" -ArgumentList "`"$WorkDir`"" -PassThru -WindowStyle Hidden
    if (-not (Wait-Until { Test-Path "$WorkDir\api.port" })) { throw 'the stand-in for Spotify did not start' }
    Start-Sleep -Milliseconds 200
    $site = "http://127.0.0.1:$([IO.File]::ReadAllText("$WorkDir\api.port"))"
    $player = "$StandIns\stand_in_player.exe"
    # A player that an earlier Kelpline has left running, so nobody is its parent any more.
    if ($LeftOver) {
        $env:STAND_IN_LINKED = $site
        # `-Wait` would also wait for the player.
        (Start-Process cmd -ArgumentList '/c', "start `"`" /b `"$LeftOver`" --data-dir `"$script:data`"" -WindowStyle Hidden -PassThru).WaitForExit()
        if (-not (Wait-Until { Test-Path "$script:data\ws.port" })) { throw 'the player that was left behind did not start' }
        Start-Sleep -Milliseconds 200
    } elseif (-not $OwnPlayer) {
        $script:started += Start-Process $player -ArgumentList "`"$script:data`"", $site -PassThru -WindowStyle Hidden
        if (-not (Wait-Until { Test-Path "$script:data\ws.port" })) { throw 'the stand-in player did not start' }
        Start-Sleep -Milliseconds 200
    }
    $all = @{ soloist = $player; welcomed = $true }
    foreach ($name in $Settings.Keys) { $all[$name] = $Settings[$name] }
    [IO.File]::WriteAllText("$WorkDir\Kelpline\settings.json", ($all | ConvertTo-Json -Depth 6))
    $env:LOCALAPPDATA = $WorkDir
    $env:KELPLINE_CHECK_API = "$site/v1/"
    $env:STAND_IN_LINKED = $site
    $env:KELPLINE_CHECK_LYRICS = "$site/lyrics"
    $env:KELPLINE_CHECK_OPEN = $site
    foreach ($name in $Environment.Keys) { Set-Item "Env:\$name" $Environment[$name].Replace('{site}', $site) }
    $script:checkNames = @('KELPLINE_CHECK_API', 'KELPLINE_CHECK_LYRICS', 'KELPLINE_CHECK_OPEN', 'STAND_IN_LINKED') + $Environment.Keys
    $arguments = if ($Size) { @('--size', $Size) } else { @('--') }
    # What it prints, such as how long each frame took, can be kept in a file.
    $keep = if ($Log) { @{ RedirectStandardError = $Log } } else { @{ NoNewWindow = $true } }
    $script:app = Start-Process $Exe -ArgumentList $arguments -PassThru @keep
    [void]$script:app.Handle
    $script:started += $script:app
    if (-not (Wait-Until { [KelpWindow]::Find($script:app.Id) -ne [IntPtr]::Zero } 10000)) { throw 'no window appeared' }
    $script:h = [KelpWindow]::Find($script:app.Id)
    # It is told that it is the window in front, but stays behind the user's own.
    [KelpWindow]::SendBack($script:h)
    [KelpWindow]::Activate($script:h, $true)
    Start-Sleep -Milliseconds 1500
}
function Stop-Checked {
    $env:LOCALAPPDATA = $script:realData
    foreach ($name in $script:checkNames) { Remove-Item "Env:\$name" -ErrorAction SilentlyContinue }
    foreach ($p in $script:started) {
        # A player that the app started itself goes with it.
        Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id)" -ErrorAction SilentlyContinue | Where-Object { $_.ExecutablePath -like "$StandIns*" -or $_.ExecutablePath -like "$WorkDir*" } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -Confirm:$false -ErrorAction SilentlyContinue }
        if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -Confirm:$false }
    }
    $script:started = @()
}
