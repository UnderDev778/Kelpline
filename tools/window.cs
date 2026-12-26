// Finds, drives and photographs one Kelpline window for the on-screen checks.
// Input is posted to that window only, so the user's pointer and keys are left alone.
using System;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Text;

public static class KelpWindow {
    [StructLayout(LayoutKind.Sequential)] struct Rect { public int L, T, R, B; }
    [StructLayout(LayoutKind.Sequential)] struct Pt { public int X, Y; }
    delegate bool EnumProc(IntPtr h, IntPtr p);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr p);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref Pt p);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out Rect r);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);

    static IntPtr At(int x, int y) { return (IntPtr)((y << 16) | (x & 0xFFFF)); }
    static int Px(IntPtr h, int v) { return (int)(v * GetDpiForWindow(h) / 96.0); }

    public static IntPtr Find(uint pid) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, p) => {
            uint owner; GetWindowThreadProcessId(h, out owner);
            if (owner != pid || !IsWindowVisible(h)) return true;
            var s = new StringBuilder(64); GetWindowText(h, s, 64);
            if (s.ToString() != "Kelpline") return true;
            found = h; return false;
        }, IntPtr.Zero);
        return found;
    }
    public static int Count(uint pid) {
        int n = 0;
        EnumWindows((h, p) => { uint owner; GetWindowThreadProcessId(h, out owner); Rect r; GetWindowRect(h, out r); if (owner == pid && IsWindowVisible(h) && r.R - r.L > 50) n++; return true; }, IntPtr.Zero);
        return n;
    }
    public static IntPtr[] All(uint pid) {
        var all = new System.Collections.Generic.List<IntPtr>();
        EnumWindows((h, p) => { uint owner; GetWindowThreadProcessId(h, out owner); if (owner == pid && IsWindowVisible(h)) all.Add(h); return true; }, IntPtr.Zero);
        return all.ToArray();
    }
    public static int[] Where(IntPtr h) { Rect r; GetWindowRect(h, out r); return new[] { r.L, r.T, r.R - r.L, r.B - r.T }; }
    public static void Click(IntPtr h, int x, int y) {
        IntPtr at = At(Px(h, x), Px(h, y));
        PostMessage(h, 0x0200, IntPtr.Zero, at);
        PostMessage(h, 0x0201, (IntPtr)1, at);
        PostMessage(h, 0x0202, IntPtr.Zero, at);
    }
    public static void RightClick(IntPtr h, int x, int y) {
        IntPtr at = At(Px(h, x), Px(h, y));
        PostMessage(h, 0x0200, IntPtr.Zero, at);
        PostMessage(h, 0x0204, (IntPtr)2, at);
        PostMessage(h, 0x0205, IntPtr.Zero, at);
    }
    // Holds the left button from one place to another, in steps.
    public static void MiddleClick(IntPtr h, int x, int y) {
        IntPtr at = At(Px(h, x), Px(h, y));
        PostMessage(h, 0x0200, IntPtr.Zero, at);
        PostMessage(h, 0x0207, (IntPtr)16, at);
        PostMessage(h, 0x0208, IntPtr.Zero, at);
    }
    public static void Drag(IntPtr h, int x, int y, int toX, int toY) {
        PostMessage(h, 0x0200, IntPtr.Zero, At(Px(h, x), Px(h, y)));
        PostMessage(h, 0x0201, (IntPtr)1, At(Px(h, x), Px(h, y)));
        for (int i = 1; i <= 8; i++) {
            PostMessage(h, 0x0200, (IntPtr)1, At(Px(h, x + (toX - x) * i / 8), Px(h, y + (toY - y) * i / 8)));
            System.Threading.Thread.Sleep(25);
        }
        PostMessage(h, 0x0202, IntPtr.Zero, At(Px(h, toX), Px(h, toY)));
    }
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a, uint b, bool on);
    [DllImport("user32.dll")] static extern bool GetKeyboardState(byte[] s);
    [DllImport("user32.dll")] static extern bool SetKeyboardState(byte[] s);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] static extern uint MapVirtualKey(uint code, uint type);
    // Presses a key, with Ctrl or Shift held as this window alone sees it.
    public static void Key(IntPtr h, int key, bool ctrl = false, bool shift = false) {
        uint pid; uint to = GetWindowThreadProcessId(h, out pid), me = GetCurrentThreadId();
        AttachThreadInput(me, to, true);
        var before = new byte[256]; GetKeyboardState(before);
        var held = (byte[])before.Clone();
        foreach (int k in new[] { 0x11, 0xA2 }) held[k] = (byte)(ctrl ? 0x80 : 0);
        foreach (int k in new[] { 0x10, 0xA0 }) held[k] = (byte)(shift ? 0x80 : 0);
        SetKeyboardState(held);
        IntPtr info = (IntPtr)(1 | (int)(MapVirtualKey((uint)key, 0) << 16));
        // The app takes keys from its queue, so they have to be posted.
        PostMessage(h, 0x0100, (IntPtr)key, info);
        System.Threading.Thread.Sleep(60);
        PostMessage(h, 0x0101, (IntPtr)key, (IntPtr)((long)info | 0xC0000000L));
        System.Threading.Thread.Sleep(30);
        SetKeyboardState(before);
        AttachThreadInput(me, to, false);
    }
    public static void Type(IntPtr h, string text) {
        foreach (char c in text) PostMessage(h, 0x0102, (IntPtr)c, (IntPtr)1);
    }
    public static void Wheel(IntPtr h, int x, int y, int notches) {
        var p = new Pt { X = Px(h, x), Y = Px(h, y) };
        PostMessage(h, 0x0200, IntPtr.Zero, At(p.X, p.Y));
        ClientToScreen(h, ref p);
        PostMessage(h, 0x020A, (IntPtr)((notches * 120) << 16), At(p.X, p.Y));
    }
    // Only the window itself hears this, so the user's window stays in front.
    public static void Activate(IntPtr h, bool on) { PostMessage(h, 0x0006, (IntPtr)(on ? 1 : 0), IntPtr.Zero); }
    // Which part of a window Windows sees at a point, such as 2 for its title bar.
    [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    public static int PartAt(IntPtr h, int x, int y) {
        var p = new Pt { X = Px(h, x), Y = Px(h, y) };
        // Unlike a posted message, this returns once the window has handled it.
        SendMessage(h, 0x0200, IntPtr.Zero, At(p.X, p.Y));
        ClientToScreen(h, ref p);
        return (int)SendMessage(h, 0x0084, IntPtr.Zero, At(p.X, p.Y));
    }
    // Exact, unlike processor time, which miscounts work done in step with the screen.
    [DllImport("kernel32.dll")] static extern bool QueryProcessCycleTime(IntPtr process, out ulong cycles);
    public static double Cycles(IntPtr process) { ulong c; QueryProcessCycleTime(process, out c); return c; }
    static byte[] Strip(IntPtr h, Bitmap bmp, Rectangle part) {
        using (var g = Graphics.FromImage(bmp)) {
            IntPtr dc = g.GetHdc();
            PrintWindow(h, dc, 2);
            g.ReleaseHdc(dc);
        }
        var bits = bmp.LockBits(part, System.Drawing.Imaging.ImageLockMode.ReadOnly, System.Drawing.Imaging.PixelFormat.Format32bppArgb);
        var row = new byte[part.Width * 4 * part.Height];
        for (int y = 0; y < part.Height; y++) Marshal.Copy(bits.Scan0 + y * bits.Stride, row, y * part.Width * 4, part.Width * 4);
        bmp.UnlockBits(bits);
        return row;
    }
    // Turns the wheel, then takes pictures as fast as it can. Returns how many
    // pixels up the picture's strip has moved in each, compared with before.
    public static int[] Moves(IntPtr h, int notches, int x, int y, int w, int tall, int ms) {
        Rect r; GetWindowRect(h, out r);
        var part = new Rectangle(x, y, w, tall);
        var shots = new System.Collections.Generic.List<byte[]>();
        using (var bmp = new Bitmap(r.R - r.L, r.B - r.T)) {
            byte[] first = Strip(h, bmp, part);
            Wheel(h, x, y + tall / 2, notches);
            var clock = System.Diagnostics.Stopwatch.StartNew();
            while (clock.ElapsedMilliseconds < ms) shots.Add(Strip(h, bmp, part));
            var moves = new int[shots.Count];
            for (int i = 0; i < moves.Length; i++) {
                double best = double.MaxValue;
                for (int by = 0; by < tall / 2; by++) {
                    long off = 0; int n = (tall - by) * w * 4;
                    for (int j = 0; j < n; j += 4) off += Math.Abs(first[j + by * w * 4] - shots[i][j]);
                    if ((double)off / n < best) { best = (double)off / n; moves[i] = by; }
                }
            }
            return moves;
        }
    }
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int t, uint flags);
    // Puts a window behind all others, so that a check doesn't get in anyone's way.
    public static void SendBack(IntPtr h) { SetWindowPos(h, (IntPtr)1, 0, 0, 0, 0, 0x0013); }
    // Clicks at x, y, and for a while notes where the first light pixels are in a strip
    // that starts at left, top: how far down, or how far across.
    public static int[] Slides(IntPtr h, int x, int y, int left, int top, int wide, int tall, int ms, bool across = false) {
        Rect r; GetWindowRect(h, out r);
        var origin = new Pt(); ClientToScreen(h, ref origin);
        var part = new Rectangle(Px(h, left) + origin.X - r.L, Px(h, top) + origin.Y - r.T, Px(h, wide), Px(h, tall));
        var found = new System.Collections.Generic.List<int>();
        Click(h, x, y);
        var clock = System.Diagnostics.Stopwatch.StartNew();
        using (var bmp = new Bitmap(r.R - r.L, r.B - r.T)) {
            while (clock.ElapsedMilliseconds < ms) {
                byte[] shot = Strip(h, bmp, part);
                int row = part.Width * 4, last = -1;
                int outer = across ? part.Width : part.Height, inner = across ? part.Height : part.Width;
                for (int j = 0; j < outer && last < 0; j++) for (int i = 0; i < inner; i++) {
                    int at = across ? i * row + j * 4 : j * row + i * 4;
                    if (shot[at + 1] > (across ? 200 : 120)) { last = j; break; }
                }
                found.Add(last);
            }
        }
        return found.ToArray();
    }
    public static void Close(IntPtr h) { PostMessage(h, 0x0010, IntPtr.Zero, IntPtr.Zero); }
    public static bool Save(IntPtr h, string file) {
        Rect r; GetWindowRect(h, out r);
        using (var bmp = new Bitmap(r.R - r.L, r.B - r.T)) {
            bool ok;
            using (var g = Graphics.FromImage(bmp)) {
                IntPtr dc = g.GetHdc();
                ok = PrintWindow(h, dc, 2);
                g.ReleaseHdc(dc);
            }
            bmp.Save(file, System.Drawing.Imaging.ImageFormat.Png);
            return ok;
        }
    }
}
