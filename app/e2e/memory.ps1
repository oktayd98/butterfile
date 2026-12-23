# Total memory of a process and all its child processes (WebView2 included), as JSON.
# private_mb: the "Memory" column in Task Manager (private working set).
# committed_mb: all private memory committed by the system (including what can be paged out).
param([Parameter(Mandatory)][int]$Root)
$all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, CommandLine
$chosen = @{}
$queue = [System.Collections.Queue]::new(); $queue.Enqueue($Root)
while ($queue.Count) {
  $id = $queue.Dequeue()
  $process = $all | Where-Object ProcessId -eq $id
  if (-not $process -or $chosen.ContainsKey([int]$id)) { continue }
  $type = if ($process.CommandLine -match '--type=([\w-]+)') { $Matches[1] } elseif ($process.Name -match 'webview') { 'browser' } else { 'app' }
  if ($process.CommandLine -match '--utility-sub-type=([\w.]+)') { $type = "$type/" + ($Matches[1] -split '\.')[0] }
  $chosen[[int]$id] = $type
  $all | Where-Object ParentProcessId -eq $id | ForEach-Object { $queue.Enqueue($_.ProcessId) }
}
$rows = Get-CimInstance Win32_PerfRawData_PerfProc_Process -Property IDProcess, WorkingSetPrivate, PrivateBytes |
  Where-Object { $chosen.ContainsKey([int]$_.IDProcess) } |
  ForEach-Object { [pscustomobject]@{ type = $chosen[[int]$_.IDProcess]; private_mb = [math]::Round($_.WorkingSetPrivate / 1MB, 1); committed_mb = [math]::Round($_.PrivateBytes / 1MB, 1) } }
[pscustomobject]@{
  private_mb   = [math]::Round(($rows | Measure-Object private_mb -Sum).Sum, 1)
  committed_mb = [math]::Round(($rows | Measure-Object committed_mb -Sum).Sum, 1)
  processes    = @($rows | Sort-Object private_mb -Descending)
} | ConvertTo-Json -Depth 4 -Compress
