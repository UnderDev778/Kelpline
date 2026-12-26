# Measures the blur test window with blur on and off, moving and still.
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $OutDir,
    [int] $Seconds = 8
)
$ErrorActionPreference = 'Stop'
Add-Type -Path "$PSScriptRoot\window.cs" -ReferencedAssemblies System.Drawing
[void][KelpWindow]::SetProcessDPIAware()
New-Item -ItemType Directory -Force $OutDir | Out-Null

function Read-Counter([string] $path, [string] $how) {
    try {
        $v = (Get-Counter $path -ErrorAction Stop).CounterSamples.CookedValue | Measure-Object -Sum -Maximum
        if ($how -eq 'max') { $v.Maximum } else { $v.Sum }
    } catch { $null }
}
$failed = 0
$runs = @(
    @{ Name = 'moving-blur'; Args = @('--') }, @{ Name = 'moving-plain'; Args = @('--no-blur') },
    @{ Name = 'still-blur'; Args = @('--still') }, @{ Name = 'still-plain'; Args = @('--still', '--no-blur') }
)
foreach ($run in $runs) {
    $p = Start-Process $Exe -ArgumentList $run.Args -PassThru
    try {
        $end = (Get-Date).AddSeconds(10)
        do { Start-Sleep -Milliseconds 100; $h = [KelpWindow]::Find($p.Id) } while (-not $p.HasExited -and $h -eq [IntPtr]::Zero -and (Get-Date) -lt $end)
        if ($h -eq [IntPtr]::Zero) { throw 'no window appeared' }
        Start-Sleep -Seconds 3
        $p.Refresh(); $c0 = $p.TotalProcessorTime.TotalMilliseconds; $t0 = Get-Date
        Start-Sleep -Seconds $Seconds
        $p.Refresh(); $cpu = ($p.TotalProcessorTime.TotalMilliseconds - $c0) / ((Get-Date) - $t0).TotalMilliseconds * 100
        $gpu = Read-Counter "\GPU Engine(pid_$($p.Id)_*engtype_3D)\Utilization Percentage" 'sum'
        $video = Read-Counter "\GPU Process Memory(pid_$($p.Id)_*)\Dedicated Usage" 'sum'
        [void][KelpWindow]::Save($h, "$OutDir\$($run.Name).png")
        '{0,-13} CPU {1,5:n1}% of one core | GPU {2} | private RAM {3:n0} MB | video memory {4}' -f $run.Name, $cpu,
            $(if ($null -ne $gpu) { '{0:n1}%' -f $gpu } else { 'not available' }), ($p.PrivateMemorySize64 / 1MB),
            $(if ($null -ne $video) { '{0:n1} MB' -f ($video / 1MB) } else { 'not available' })
    } catch {
        $failed++; "$($run.Name): FAILED - $_"
    } finally {
        if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -Confirm:$false }
    }
}
exit $failed
