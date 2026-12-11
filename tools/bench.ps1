# Launches each variant in turn, several times, and prints what it costs.
#   -Variants  "name=file.exe|extra WebView2 arguments;other=file.exe|"
#   -Arguments what every variant is started with, as the Launcher would:
#              "--distro Ubuntu --repo /home/me/repo --agent /home/me/.local/bin/whatadiff"
# The exe files are looked for beside this script. The extra arguments reach
# WebView2 through WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS, so browser flags can
# be compared without a rebuild.
param([string]$Variants, [string]$Arguments = "", [int]$Runs = 5, [int]$Settle = 5000, [switch]$Detail)
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$list = $Variants -split ";" | Where-Object { $_ } | ForEach-Object {
  $name, $rest = $_ -split "=", 2
  $exe, $extra = $rest -split "\|", 2
  [pscustomobject]@{ Name = $name; Exe = $exe; Extra = $extra }
}
"cpu_load_pct=" + (Get-CimInstance Win32_Processor | Measure-Object -Property LoadPercentage -Average).Average
for ($i = 1; $i -le $Runs; $i++) {
  foreach ($v in $list) {
    $out = Join-Path $here "first-frame.txt"
    Remove-Item $out -ErrorAction SilentlyContinue
    $env:WAD_OUT = $out
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = $v.Extra
    $env:WAD_T0 = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $start = @{ FilePath = (Join-Path $here $v.Exe); PassThru = $true }
    if ($Arguments) { $start.ArgumentList = $Arguments }
    $p = Start-Process @start
    Start-Sleep -Milliseconds $Settle
    $all = Get-CimInstance Win32_Process
    function Kids($id) { $all | Where-Object { $_.ParentProcessId -eq $id } | ForEach-Object { $_; Kids $_.ProcessId } }
    $tree = @($all | Where-Object { $_.ProcessId -eq $p.Id }) + @(Kids $p.Id)
    $ids = $tree | ForEach-Object { $_.ProcessId }
    $perf = Get-CimInstance Win32_PerfRawData_PerfProc_Process | Where-Object { $ids -contains $_.IDProcess }
    $wsp = ($perf | Measure-Object -Property WorkingSetPrivate -Sum).Sum
    $pv = ($perf | Measure-Object -Property PrivateBytes -Sum).Sum
    $ff = if (Test-Path $out) { Get-Content $out } else { "none" }
    "run={0} variant={1} {2} procs={3} private_ws_mb={4:N1} private_bytes_mb={5:N1} alive={6}" -f $i, $v.Name, $ff, $tree.Count, ($wsp/1MB), ($pv/1MB), (-not $p.HasExited)
    if ($Detail -and $i -eq 1) {
      foreach ($t in $tree) {
        $kind = if ($t.CommandLine -match '--type=([\w-]+)') { $Matches[1] } elseif ($t.Name -like 'msedge*') { 'browser' } else { 'host' }
        if ($t.CommandLine -match '--utility-sub-type=([\w\.]+)') { $kind += ':' + $Matches[1] }
        $one = $perf | Where-Object { $_.IDProcess -eq $t.ProcessId }
        "  {0,-44} private_ws_mb={1,6:N1}" -f $kind, ($one.WorkingSetPrivate/1MB)
      }
    }
    Stop-Process -Id $p.Id -Force
    Start-Sleep -Milliseconds 1500
  }
}
foreach ($e in ($list.Exe | Select-Object -Unique)) { "size {0} mb={1:N2}" -f $e, ((Get-Item (Join-Path $here $e)).Length/1MB) }
