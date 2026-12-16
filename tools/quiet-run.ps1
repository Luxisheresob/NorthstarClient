# Runs a program on its own hidden Windows desktop, so test windows can never appear on screen or take focus.
# Usage: quiet-run.ps1 -Log out.txt -Exe program.exe -Arguments a,b,c
param([string]$Log, [string]$Exe, [string[]]$Arguments)
Add-Type -TypeDefinition @"
using System; using System.Runtime.InteropServices; using System.Text; using System.Collections.Generic;
public static class Quiet {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] struct SI { public int cb; public string r, desktop, title; public int x,y,xs,ys,xc,yc,fill,flags; public short show, r2; public IntPtr r3,i,o,e; }
  [StructLayout(LayoutKind.Sequential)] struct PI { public IntPtr p,t; public int pid,tid; }
  [DllImport("user32", CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr CreateDesktopW(string n, IntPtr d, IntPtr m, int f, uint a, IntPtr s);
  [DllImport("user32")] static extern bool CloseDesktop(IntPtr h);
  [DllImport("kernel32", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool CreateProcessW(string a, StringBuilder c, IntPtr p, IntPtr t, bool inh, uint f, IntPtr env, string dir, ref SI si, out PI pi);
  [DllImport("kernel32")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
  [DllImport("kernel32")] static extern bool GetExitCodeProcess(IntPtr h, out int c);
  [DllImport("user32")] static extern bool EnumWindows(Cb cb, IntPtr l); delegate bool Cb(IntPtr h, IntPtr l);
  [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h, out int pid);
  static HashSet<int> Games() { var set = new HashSet<int>(); EnumWindows((h,l)=>{ var s=new StringBuilder(64); GetClassNameW(h,s,64); if(IsWindowVisible(h) && (s.ToString().StartsWith("GLFW")||s.ToString()=="LWJGL")){int p;GetWindowThreadProcessId(h,out p);set.Add(p);} return true;},IntPtr.Zero); return set; }
  // Returns {exit code, number of new game windows seen on the user's own desktop}
  public static int[] Run(string cmd, string dir) {
    string name = "NorthstarTest" + Guid.NewGuid().ToString("N").Substring(0,8);
    IntPtr d = CreateDesktopW(name, IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero);
    if (d == IntPtr.Zero) throw new Exception("CreateDesktop " + Marshal.GetLastWin32Error());
    var before = Games(); int seen = 0;
    var si = new SI(); si.cb = Marshal.SizeOf(typeof(SI)); si.desktop = name; PI pi;
    if (!CreateProcessW(null, new StringBuilder(cmd), IntPtr.Zero, IntPtr.Zero, false, 0x08000000, IntPtr.Zero, dir, ref si, out pi)) { int e = Marshal.GetLastWin32Error(); CloseDesktop(d); throw new Exception("CreateProcess " + e); }
    while (WaitForSingleObject(pi.p, 300) != 0) foreach (var p in Games()) if (before.Add(p)) seen++;
    int c; GetExitCodeProcess(pi.p, out c); CloseDesktop(d); return new[]{c, seen};
  }
}
"@
$quoted = ($Arguments | ForEach-Object { '"' + $_ + '"' }) -join ' '
$r = [Quiet]::Run("cmd.exe /d /s /c `"`"$Exe`" $quoted > `"$Log`" 2>&1`"", (Get-Location).Path)
"exit $($r[0]); new game windows seen on the user's desktop: $($r[1])"