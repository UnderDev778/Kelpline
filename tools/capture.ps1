# Launches Kelpline at each size and saves a picture of its own window only.
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $OutDir,
    [string[]] $Sizes = @('1280x720')
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class KelpWin {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int L, T, R, B; }
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr p);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    delegate bool EnumProc(IntPtr h, IntPtr p);
    // Debug builds also own a console window, so match the title as well.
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
}
'@
[void][KelpWin]::SetProcessDPIAware()
New-Item -ItemType Directory -Force $OutDir | Out-Null
$failed = $false

foreach ($size in $Sizes) {
    $p = Start-Process -FilePath $Exe -ArgumentList '--size', $size -PassThru
    try {
        $deadline = (Get-Date).AddSeconds(10)
        do {
            Start-Sleep -Milliseconds 100
            $h = [KelpWin]::Find($p.Id, 'Kelpline')
        } while (-not $p.HasExited -and $h -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline)
        if ($p.HasExited) { throw "exited with code $($p.ExitCode)" }
        if ($h -eq [IntPtr]::Zero) { throw 'no window appeared' }
        Start-Sleep -Milliseconds 900

        $r = New-Object KelpWin+Rect
        [void][KelpWin]::GetWindowRect($h, [ref]$r)
        $dpi = [KelpWin]::GetDpiForWindow($h)
        $want = $size.Split('x') | ForEach-Object { [double]$_ * $dpi / 96 }
        # The outer frame may add invisible resize borders.
        if ([Math]::Abs($r.R - $r.L - $want[0]) -gt 40 -or [Math]::Abs($r.B - $r.T - $want[1]) -gt 60) {
            throw "window is $($r.R - $r.L)x$($r.B - $r.T) at $dpi dpi"
        }
        $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $dc = $g.GetHdc()
        # 2 = PW_RENDERFULLCONTENT, needed for GPU-drawn windows.
        $ok = [KelpWin]::PrintWindow($h, $dc, 2)
        $g.ReleaseHdc($dc); $g.Dispose()

        $colours = New-Object 'System.Collections.Generic.HashSet[int]'
        for ($y = 0; $y -lt $bmp.Height; $y += 9) {
            for ($x = 0; $x -lt $bmp.Width; $x += 9) { [void]$colours.Add($bmp.GetPixel($x, $y).ToArgb()) }
        }
        $bmp.Save((Join-Path $OutDir "$size.png"), [System.Drawing.Imaging.ImageFormat]::Png)
        $blank = $colours.Count -lt 8
        if ($blank -or -not $ok) { $failed = $true }
        $p.Refresh()
        "{0}: captured {1}x{2}, dpi {3}, colours {4}, blank {5}, private MB {6:n0}" -f $size, $bmp.Width, $bmp.Height,
            $dpi, $colours.Count, $blank, ($p.PrivateMemorySize64 / 1MB)
        $bmp.Dispose()
    } catch {
        $failed = $true
        "${size}: FAILED - $_"
    } finally {
        if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -Confirm:$false }
    }
}
if ($failed) { exit 1 }
