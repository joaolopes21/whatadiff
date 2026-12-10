param([string]$ExeList, [int]$Runs = 5, [int]$Settle = 5000)
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$Exes = $ExeList -split ","
"gpu=" + ((Get-CimInstance Win32_VideoController | ForEach-Object { $_.Name }) -join ' | ')
"cpu_load_pct=" + (Get-CimInstance Win32_Processor | Measure-Object -Property LoadPercentage -Average).Average
for ($i = 1; $i -le $Runs; $i++) {
  foreach ($e in $Exes) {
    $out = Join-Path $here "first-frame.txt"
    Remove-Item $out -ErrorAction SilentlyContinue
    $env:WAD_OUT = $out
    $env:WAD_T0 = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $p = Start-Process -FilePath (Join-Path $here $e) -PassThru
    Start-Sleep -Milliseconds $Settle
    $all = Get-CimInstance Win32_Process
    function Kids($id) { $all | Where-Object { $_.ParentProcessId -eq $id } | ForEach-Object { $_; Kids $_.ProcessId } }
    $tree = @($all | Where-Object { $_.ProcessId -eq $p.Id }) + @(Kids $p.Id)
    $ids = $tree | ForEach-Object { $_.ProcessId }
    $perf = Get-CimInstance Win32_PerfRawData_PerfProc_Process | Where-Object { $ids -contains $_.IDProcess }
    $wsp = ($perf | Measure-Object -Property WorkingSetPrivate -Sum).Sum
    $ws = ($perf | Measure-Object -Property WorkingSet -Sum).Sum
    $pv = ($perf | Measure-Object -Property PrivateBytes -Sum).Sum
    $ff = if (Test-Path $out) { Get-Content $out } else { "none" }
    "run={0} exe={1} first_frame_ms={2} procs={3} private_ws_mb={4:N1} ws_mb={5:N1} private_bytes_mb={6:N1} alive={7}" -f $i, $e, $ff, $tree.Count, ($wsp/1MB), ($ws/1MB), ($pv/1MB), (-not $p.HasExited)
    Stop-Process -Id $p.Id -Force
    Start-Sleep -Milliseconds 1200
  }
}
foreach ($e in $Exes) { "size {0} mb={1:N2}" -f $e, ((Get-Item (Join-Path $here $e)).Length/1MB) }
