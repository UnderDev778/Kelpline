using System; using System.Collections.Generic; using System.Runtime.InteropServices;
// Sorts the memory a program has in use into private, picture files of programs, and shared.
public static class Mem {
    [StructLayout(LayoutKind.Sequential)] struct MBI { public IntPtr Base, AllocBase; public uint AllocProt; public ushort Part; public IntPtr Size; public uint State, Protect, Type; }
    [StructLayout(LayoutKind.Sequential)] struct WSX { public IntPtr Va; public IntPtr Attr; }
    [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint a, bool i, int p);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    [DllImport("kernel32.dll")] static extern IntPtr VirtualQueryEx(IntPtr h, IntPtr a, out MBI m, IntPtr l);
    [DllImport("psapi.dll")] static extern bool QueryWorkingSetEx(IntPtr h, [In, Out] WSX[] v, int cb);
    [DllImport("psapi.dll", CharSet = CharSet.Unicode)] static extern uint GetMappedFileNameW(IntPtr h, IntPtr a, System.Text.StringBuilder s, uint n);
    public static string[] Read(int pid, int top) {
        var h = OpenProcess(0x0410, false, pid); var o = new List<string>(); if (h == IntPtr.Zero) return new[] { "cannot open" };
        long at = 0, priv = 0, image = 0, mapped = 0, committed = 0; MBI m; var images = new Dictionary<string, long>();
        var byAlloc = new Dictionary<long, long>();
        while (VirtualQueryEx(h, (IntPtr)at, out m, (IntPtr)Marshal.SizeOf(typeof(MBI))) != IntPtr.Zero) {
            long size = (long)m.Size; if (size <= 0) break;
            if (m.State == 0x1000) {
                int pages = (int)(size / 4096); long inUse = 0;
                for (int s = 0; s < pages; s += 4096) { int n = Math.Min(4096, pages - s); var w = new WSX[n]; for (int i = 0; i < n; i++) w[i].Va = (IntPtr)((long)m.Base + (s + (long)i) * 4096); QueryWorkingSetEx(h, w, n * Marshal.SizeOf(typeof(WSX))); foreach (var x in w) { long a = (long)x.Attr; if ((a & 1) != 0 && ((a >> 15) & 1) == 0) inUse += 4096; } }
                if (m.Type == 0x20000) { priv += inUse; committed += size; long k = (long)m.AllocBase; long v; byAlloc.TryGetValue(k, out v); byAlloc[k] = v + inUse; }
                else if (m.Type == 0x1000000) { image += inUse; var s = new System.Text.StringBuilder(260); GetMappedFileNameW(h, m.Base, s, 260); var f = s.ToString(); f = f.Substring(f.LastIndexOf('\\') + 1); long v; images.TryGetValue(f, out v); images[f] = v + inUse; }
                else mapped += inUse;
            }
            at = (long)m.Base + size;
        }
        o.Add(string.Format("private in use {0:n1} MB of {1:n1} reserved for it; written parts of program files {2:n1}; mapped {3:n1}", priv / 1048576.0, committed / 1048576.0, image / 1048576.0, mapped / 1048576.0));
        var l = new List<KeyValuePair<long, long>>(byAlloc); l.Sort((a, b) => b.Value.CompareTo(a.Value));
        var t = new List<string>(); for (int i = 0; i < Math.Min(top, l.Count); i++) t.Add((l[i].Value / 1048576.0).ToString("0.0")); o.Add("largest blocks: " + string.Join(", ", t) + " MB (" + l.Count + " blocks)");
        var g = new List<KeyValuePair<string, long>>(images); g.Sort((a, b) => b.Value.CompareTo(a.Value)); t.Clear(); for (int i = 0; i < Math.Min(8, g.Count); i++) t.Add(g[i].Key + " " + (g[i].Value / 1048576.0).ToString("0.0")); o.Add("program files: " + string.Join(", ", t));
        CloseHandle(h); return o.ToArray();
    }
}
