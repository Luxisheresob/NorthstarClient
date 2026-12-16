# Opens the real app and drives it through UI Automation. Start it with quiet-run.ps1, which puts it on a hidden
# desktop: the window does take the focus when it opens, so it must not run on the desktop somebody is using.
# No mouse or keyboard input is simulated.
param([string]$Exe, [string]$Data, [string]$Out, [string]$StepsFile)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing
Add-Type -TypeDefinition @"
using System; using System.Runtime.InteropServices; using System.Threading;
public static class Fg {
  [DllImport("user32")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32")] public static extern uint GetWindowThreadProcessId(IntPtr h, out int pid);
  delegate bool Cb(IntPtr h, IntPtr l); [DllImport("user32")] static extern bool EnumWindows(Cb c, IntPtr l); [DllImport("user32", CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, System.Text.StringBuilder s, int n); [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
  public static IntPtr Find(int pid, string title) { IntPtr f=IntPtr.Zero; EnumWindows((h,l)=>{ int p; GetWindowThreadProcessId(h,out p); var s=new System.Text.StringBuilder(99); GetWindowTextW(h,s,99); if(p==pid && IsWindowVisible(h) && s.ToString()==title) f=h; return true; }, IntPtr.Zero); return f; }
  [DllImport("user32")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct R { public int l,t,r,b; }
  [DllImport("user32")] public static extern bool GetWindowRect(IntPtr h, out R r);
}
"@
$env:NORTHSTAR_DATA_DIR = $Data; $env:NORTHSTAR_TEST_WINDOW = '40,40'
$keep = $env:PATH; $env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
$script:p = Start-Process $Exe -PassThru -WorkingDirectory $env:SystemRoot; $env:PATH = $keep
for ($i = 0; $i -lt 60 -and [Fg]::Find($p.Id, "NorthstarClient") -eq 0; $i++) { Start-Sleep -Milliseconds 250 }
$script:h = [Fg]::Find($p.Id, "NorthstarClient"); $r = New-Object Fg+R; [void][Fg]::GetWindowRect($h, [ref]$r); "window $($r.l),$($r.t) to $($r.r),$($r.b)"
$script:root = [Windows.Automation.AutomationElement]::FromHandle($h)
function All { $root.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) }
function Node($like, $type) { All | Where-Object { $_.Current.Name -like $like -and (-not $type -or $_.Current.ControlType.ProgrammaticName -eq "ControlType.$type") } | Select-Object -First 1 }
function Await($like, $sec = 20) { $t = Get-Date; while (((Get-Date) - $t).TotalSeconds -lt $sec) { if (Node $like) { return "found '$like'" }; Start-Sleep -Milliseconds 300 }; "NOT FOUND '$like'" }
function Press($like, $type) { $n = Node $like $type; if (-not $n) { "NO CONTROL '$like'"; return }; $o = $null
  foreach ($k in [Windows.Automation.InvokePattern], [Windows.Automation.TogglePattern], [Windows.Automation.SelectionItemPattern]) { if ($n.TryGetCurrentPattern($k::Pattern, [ref]$o)) { if ($o -is [Windows.Automation.InvokePattern]) { $o.Invoke() } elseif ($o -is [Windows.Automation.TogglePattern]) { $o.Toggle() } else { $o.Select() }; Start-Sleep -Milliseconds 500; return } }
  "NO ACTION ON '$like'" }
function Shot($name) { $r = New-Object Fg+R; [void][Fg]::GetWindowRect($h, [ref]$r); $b = New-Object Drawing.Bitmap ($r.r - $r.l), ($r.b - $r.t); $g = [Drawing.Graphics]::FromImage($b); $dc = $g.GetHdc(); [void][Fg]::PrintWindow($h, $dc, 2); $g.ReleaseHdc($dc); $b.Save("$Out\$name.png"); $g.Dispose(); $b.Dispose() }
try { . $StepsFile } finally { [void][Fg]::PostMessageW($h, 0x10, 0, 0); if (-not $p.WaitForExit(8000)) { 'did not close by itself'; $p.Kill() } else { "closed, exit code $($p.ExitCode)" } }