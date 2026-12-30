# Clicks pause and the line in a real window, then checks what the stand-in
# player received and that the window closes cleanly. Uses its own data folder.
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $StandIn,
    [Parameter(Mandatory)] [string] $WorkDir
)
$ErrorActionPreference = 'Stop'
# A released build knows the real Equalizer APO, so what is set there is put back.
$apo = (Get-ItemProperty 'HKLM:\SOFTWARE\EqualizerAPO' -ErrorAction SilentlyContinue).ConfigPath
$sound = if ($apo -and (Test-Path "$apo\kelpline.txt")) { [IO.File]::ReadAllText("$apo\kelpline.txt") }
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class KelpClick {
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr p);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
    delegate bool EnumProc(IntPtr h, IntPtr p);
    public static IntPtr Find(uint pid, string title) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, p) => {
            uint owner; GetWindowThreadProcessId(h, out owner);
            if (owner != pid || !IsWindowVisible(h)) return true;
            var s = new StringBuilder(256); GetWindowText(h, s, 256);
            if (s.ToString() != title) return true;
            found = h; return false;
        }, IntPtr.Zero);
        return found;
    }
    // Messages go straight to this window, so the user's pointer never moves.
    public static void Click(IntPtr h, int x, int y) {
        IntPtr at = (IntPtr)((y << 16) | (x & 0xFFFF));
        PostMessage(h, 0x0200, IntPtr.Zero, at);
        PostMessage(h, 0x0201, (IntPtr)1, at);
        PostMessage(h, 0x0202, IntPtr.Zero, at);
    }
    public static void Close(IntPtr h) { PostMessage(h, 0x0010, IntPtr.Zero, IntPtr.Zero); }
}
'@
$data = "$WorkDir\soloist\data"
New-Item -ItemType Directory -Force $data, "$WorkDir\Kelpline" | Out-Null
[IO.File]::WriteAllText("$WorkDir\Kelpline\settings.json", '{"welcomed":true,"soloist":"C:\\none\\soloist.exe"}')
$real = $env:LOCALAPPDATA
$server = Start-Process -FilePath $StandIn -ArgumentList "`"$data`"" -PassThru -WindowStyle Hidden
Start-Sleep -Milliseconds 600
$app = $null
$failed = 0
function Test-That([string] $name, [bool] $ok) {
    if ($ok) { "PASS  $name" } else { "FAIL  $name"; $script:failed++ }
}
try {
    $env:LOCALAPPDATA = $WorkDir
    $app = Start-Process -FilePath $Exe -ArgumentList '--size', '1280x720' -PassThru
    [void]$app.Handle
    $deadline = (Get-Date).AddSeconds(10)
    do { Start-Sleep -Milliseconds 100; $h = [KelpClick]::Find($app.Id, 'Kelpline') } while ($h -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline)
    if ($h -eq [IntPtr]::Zero) { throw 'no window appeared' }
    Start-Sleep -Milliseconds 1200
    $scale = [KelpClick]::GetDpiForWindow($h) / 96
    [KelpClick]::Click($h, [int](96 * $scale), [int](675 * $scale))
    Start-Sleep -Milliseconds 700
    [KelpClick]::Click($h, [int](640 * $scale), [int](639 * $scale))
    Start-Sleep -Milliseconds 700
    [KelpClick]::Close($h)
    $closed = $app.WaitForExit(5000)
    $sent = @(Get-Content "$data\commands.log" | ForEach-Object { $_ | ConvertFrom-Json })
    $sent | ForEach-Object { "      sent: $($_ | ConvertTo-Json -Compress)" }
    Test-That 'pause click reaches the player' (@($sent | Where-Object command -eq 'pause').Count -eq 1)
    $seek = @($sent | Where-Object command -eq 'seek')
    Test-That 'clicking mid-line seeks to the middle' ($seek.Count -eq 1 -and [Math]::Abs($seek[0].position_ms - 100000) -lt 2500)
    Test-That 'closing the window ends the program' $closed
    if ($closed) { Test-That 'exit code is 0' ($app.ExitCode -eq 0) }

    # A player that Kelpline started itself has to stop with it.
    Remove-Item "$data\ws.port" -ErrorAction SilentlyContinue
    [IO.File]::WriteAllText("$WorkDir\Kelpline\settings.json", (@{ soloist = $StandIn; welcomed = $true } | ConvertTo-Json))
    $app = Start-Process -FilePath $Exe -ArgumentList '--size', '1280x720' -PassThru
    [void]$app.Handle
    $deadline = (Get-Date).AddSeconds(10)
    do { Start-Sleep -Milliseconds 100; $own = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id)" | Where-Object ExecutablePath -eq $StandIn } while (-not $own -and (Get-Date) -lt $deadline)
    Test-That 'Kelpline starts its player' ([bool]$own)
    if ($own) { $server = Get-Process -Id $own.ProcessId }
    Start-Sleep -Milliseconds 1500
    [KelpClick]::Close([KelpClick]::Find($app.Id, 'Kelpline'))
    [void]$app.WaitForExit(5000)
    Test-That 'closing Kelpline stops the player it started' ($server.WaitForExit(2000))
} finally {
    $env:LOCALAPPDATA = $real
    foreach ($p in $app, $server) {
        if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force -Confirm:$false }
    }
}
if ($sound) { [IO.File]::WriteAllText("$apo\kelpline.txt", $sound) }
exit $failed
