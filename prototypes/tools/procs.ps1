# Prints the private working set of one process and of everything it started,
# in MB. `commit` is the memory the processes reserved, in RAM or paged out.
param([int]$Id)
$all = Get-CimInstance Win32_Process
function Kids($id) { $all | Where-Object { $_.ParentProcessId -eq $id } | ForEach-Object { $_; Kids $_.ProcessId } }
$tree = @($all | Where-Object { $_.ProcessId -eq $Id }) + @(Kids $Id)
$ids = $tree | ForEach-Object { $_.ProcessId }
$perf = Get-CimInstance Win32_PerfRawData_PerfProc_Process | Where-Object { $ids -contains $_.IDProcess }
$line = foreach ($t in $tree) {
  $kind = if ($t.CommandLine -match '--type=([\w-]+)') { $Matches[1] } elseif ($t.Name -like 'msedge*') { 'browser' } else { 'host' }
  if ($t.CommandLine -match '--utility-sub-type=\w+\.mojom\.(\w+)') { $kind = $Matches[1] }
  "{0}={1:N1}" -f $kind, (($perf | Where-Object { $_.IDProcess -eq $t.ProcessId }).WorkingSetPrivate/1MB)
}
"total={0:N1} commit={1:N1} {2}" -f (($perf | Measure-Object WorkingSetPrivate -Sum).Sum/1MB), (($perf | Measure-Object PrivateBytes -Sum).Sum/1MB), ($line -join ' ')
