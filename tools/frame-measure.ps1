# Counts real frames and their cost with a stand-in player: playing in front,
# playing behind other windows, and paused. The window is told it is in front, so
# the user's own window keeps the focus. Takes about 40 seconds.
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $StandIn,
    [Parameter(Mandatory)] [string] $WorkDir,
    [string] $Size = '1280x720',
    [int] $Seconds = 8,
    # Leaves out the background and paused states.
    [switch] $FrontOnly
)
$ErrorActionPreference = 'Stop'
Add-Type -Path "$PSScriptRoot\window.cs" -ReferencedAssemblies System.Drawing
[void][KelpWindow]::SetProcessDPIAware()
$data = "$WorkDir\soloist\data"
New-Item -ItemType Directory -Force $data, "$WorkDir\Kelpline" | Out-Null
[IO.File]::WriteAllText("$WorkDir\Kelpline\settings.json", '{"welcomed":true,"soloist":"C:\\none\\soloist.exe"}')
Remove-Item "$data\ws.port" -ErrorAction SilentlyContinue
$log = "$WorkDir\frames.log"
$perMs = (Get-CimInstance Win32_Processor | Select-Object -First 1).MaxClockSpeed * 1000


function Read-Frames([long] $from) {
    $s = [IO.File]::Open($log, 'Open', 'Read', 'ReadWrite')
    try { [void]$s.Seek($from, 'Begin'); $text = (New-Object IO.StreamReader $s).ReadToEnd() } finally { $s.Dispose() }
    foreach ($m in [regex]::Matches($text, 'frame duration: ([\d.]+)(ns|.s|ms|s)\r?\n')) {
        $v = [double]::Parse($m.Groups[1].Value, [Globalization.CultureInfo]::InvariantCulture)
        switch ($m.Groups[2].Value) { 'ns' { $v / 1e6 } 'ms' { $v } 's' { $v * 1000 } default { $v / 1000 } }
    }
}
function Measure-State([string] $name, [bool] $front) {
    Start-Sleep -Milliseconds 1500
    # Said again, in case a real change of focus arrived in the meantime.
    [KelpWindow]::Activate($h, $front)
    Start-Sleep -Milliseconds 1000
    $fs = [IO.File]::Open($log, 'Open', 'Read', 'ReadWrite'); $from = $fs.Length; $fs.Dispose()
    $cpu = [KelpWindow]::Cycles($app.Handle); $clock = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds $Seconds
    $ms = $clock.Elapsed.TotalMilliseconds; $cpu = ([KelpWindow]::Cycles($app.Handle) - $cpu) / ($ms * $perMs) * 100; $app.Refresh()
    $frames = @(Read-Frames $from | Sort-Object)
    $gpu = try { ((Get-Counter "\GPU Engine(pid_$($app.Id)_*engtype_3D)\Utilization Percentage" -SampleInterval 2 -ErrorAction Stop).CounterSamples.CookedValue | Measure-Object -Sum).Sum } catch { [double]::NaN }
    $cost = if ($frames.Count) { 'median {0:n2} ms, slowest 1% {1:n2} ms' -f $frames[[int]($frames.Count / 2)], $frames[[int](($frames.Count - 1) * 0.99)] } else { '-' }
    '{0,-15} {1,5:n1} frames/s | CPU {2,5:n1}% of one core | GPU {3:n1}% | {4:n0} MB | {5}' -f $name, ($frames.Count / $ms * 1000), $cpu, $gpu, ($app.PrivateMemorySize64 / 1MB), $cost
}
$real = $env:LOCALAPPDATA
$started = @()
try {
    $started += Start-Process $StandIn -ArgumentList "`"$data`"" -PassThru -WindowStyle Hidden
    Start-Sleep -Milliseconds 700
    $env:LOCALAPPDATA = $WorkDir
    $env:GPUI_MEASUREMENTS = '1'
    $app = Start-Process $Exe -ArgumentList '--size', $Size -PassThru -RedirectStandardError $log
    [void]$app.Handle
    $started += $app
    $end = (Get-Date).AddSeconds(10)
    do { Start-Sleep -Milliseconds 100; $h = [KelpWindow]::Find($app.Id) } while ($h -eq [IntPtr]::Zero -and (Get-Date) -lt $end)
    if ($h -eq [IntPtr]::Zero) { throw 'no window appeared' }
    Start-Sleep -Milliseconds 800
    [KelpWindow]::Activate($h, $true)
    Measure-State 'playing, front' $true
    if ($FrontOnly) { return }
    [KelpWindow]::Activate($h, $false)
    Measure-State 'playing, behind' $false
    [KelpWindow]::Activate($h, $true)
    $at = $Size.Split('x')
    [KelpWindow]::Click($h, 96, [int]$at[1] - 45)
    Measure-State 'paused, front' $true
    # Nothing else moves while paused, so these frames are the new song's fade-in.
    $fs = [IO.File]::Open($log, 'Open', 'Read', 'ReadWrite'); $from = $fs.Length; $fs.Dispose()
    [KelpWindow]::Click($h, 144, [int]$at[1] - 45)
    Start-Sleep -Milliseconds 900
    'song change     {0} frames in its 0.42 s fade' -f @(Read-Frames $from).Count
} finally {
    $env:LOCALAPPDATA = $real
    Remove-Item Env:\GPUI_MEASUREMENTS -ErrorAction SilentlyContinue
    foreach ($p in $started) { if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -Confirm:$false } }
}
