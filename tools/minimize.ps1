# Measures memory with the window open, minimized and restored.
param([string]$Exe, [int]$Runs = 3)
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Win { [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c); }
"@
$dir = Split-Path $MyInvocation.MyCommand.Path
for ($i = 1; $i -le $Runs; $i++) {
  $p = Start-Process -FilePath (Join-Path $dir $Exe) -PassThru
  Start-Sleep -Milliseconds 5000; $p.Refresh()
  $open = & (Join-Path $dir 'procs.ps1') -Id $p.Id
  [Win]::ShowWindow($p.MainWindowHandle, 6) | Out-Null
  Start-Sleep -Milliseconds 6000
  $min = & (Join-Path $dir 'procs.ps1') -Id $p.Id
  [Win]::ShowWindow($p.MainWindowHandle, 9) | Out-Null
  Start-Sleep -Milliseconds 4000
  $back = & (Join-Path $dir 'procs.ps1') -Id $p.Id
  "run=$i exe=$Exe open: $open"; "run=$i exe=$Exe minimized: $min"; "run=$i exe=$Exe restored: $back"
  Stop-Process -Id $p.Id -Force
}
