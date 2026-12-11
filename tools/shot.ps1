param([string]$Exe, [string]$Out, [string]$Arguments = "", [int]$Settle = 3000, [switch]$Keep)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public class W {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  public static IntPtr Biggest(uint pid) {
    IntPtr best = IntPtr.Zero; long area = 0;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p);
      if (p == pid && IsWindowVisible(h)) { RECT r; GetWindowRect(h, out r); long a = (long)(r.R - r.L) * (r.B - r.T); if (a > area) { area = a; best = h; } }
      return true; }, IntPtr.Zero);
    return best;
  }
  public struct RECT { public int L, T, R, B; }
}
"@
[W]::SetProcessDPIAware() | Out-Null
$sw = [Diagnostics.Stopwatch]::StartNew()
$start = @{ FilePath = $Exe; PassThru = $true }
if ($Arguments) { $start.ArgumentList = $Arguments }
$p = Start-Process @start
while ($p.MainWindowHandle -eq 0 -and $sw.ElapsedMilliseconds -lt 20000) { Start-Sleep -Milliseconds 10; $p.Refresh() }
"window_ms=" + $sw.ElapsedMilliseconds
Start-Sleep -Milliseconds $Settle
$p.Refresh()
if ($p.HasExited) { "exited code=" + $p.ExitCode; exit 1 }
$h = [W]::Biggest([uint32]$p.Id)
$r = New-Object W+RECT
[W]::GetWindowRect($h, [ref]$r) | Out-Null
$w = $r.R - $r.L; $ht = $r.B - $r.T
"window_px=${w}x${ht} dpi=" + [W]::GetDpiForWindow($h)
$bmp = New-Object Drawing.Bitmap $w, $ht
$g = [Drawing.Graphics]::FromImage($bmp)
$hdc = $g.GetHdc()
[W]::PrintWindow($h, $hdc, 2) | Out-Null
$g.ReleaseHdc($hdc)
$bmp.Save($Out, [Drawing.Imaging.ImageFormat]::Png)
$all = Get-CimInstance Win32_Process
function Kids($id) { $all | Where-Object { $_.ParentProcessId -eq $id } | ForEach-Object { $_; Kids $_.ProcessId } }
$tree = @($all | Where-Object { $_.ProcessId -eq $p.Id }) + @(Kids $p.Id)
$ws = 0; $pv = 0
foreach ($t in $tree) {
  $gp = Get-Process -Id $t.ProcessId -ErrorAction SilentlyContinue
  if ($gp) {
    $ws += $gp.WorkingSet64; $pv += $gp.PrivateMemorySize64
    "proc {0} pid={1} ws_mb={2:N1} private_mb={3:N1}" -f $t.Name, $t.ProcessId, ($gp.WorkingSet64/1MB), ($gp.PrivateMemorySize64/1MB)
  }
}
"total procs={0} ws_mb={1:N1} private_mb={2:N1}" -f $tree.Count, ($ws/1MB), ($pv/1MB)
"exe_mb={0:N2}" -f ((Get-Item $Exe).Length/1MB)
if (-not $Keep) { Stop-Process -Id $p.Id -Force }
