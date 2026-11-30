# Measures what built pets cost while idle: CPU (share of one core) and private memory
# of the pet and its WebView2 processes, after they have settled. Runs each exe in turn,
# with the chat off and on, for a few rounds, and reports the medians as annotations.
#
#   pwsh tools/windows/idle.ps1 -Exe @{ before = 'a.exe'; after = 'b.exe' }
#
# Writes ~/.clawd-pet/config.json for every run: not for a dev machine.
param(
  [Parameter(Mandatory)] [hashtable] $Exe,
  [int] $Settle = 20,
  [int] $Seconds = 40,
  [int] $Rounds = 2
)
$ErrorActionPreference = 'Stop'
$base = 'http://127.0.0.1:23490/clawd-pet'
$dir = Join-Path $env:USERPROFILE '.clawd-pet'

function Up {
  try { Invoke-RestMethod "$base/ping" -TimeoutSec 2 | Out-Null; $true } catch { $false }
}

# The pet and everything under it (WebView2's browser process and its children).
function Tree([int] $root) {
  $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId
  $ids = [System.Collections.Generic.HashSet[int]]::new()
  [void]$ids.Add($root)
  do {
    $grew = $false
    foreach ($p in $all) {
      if ($ids.Contains([int]$p.ParentProcessId) -and $ids.Add([int]$p.ProcessId)) { $grew = $true }
    }
  } while ($grew)
  $ids | ForEach-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }
}

function Cpu($procs) {
  $t = @{}
  foreach ($p in $procs) { try { $t[$p.Id] = $p.TotalProcessorTime.TotalMilliseconds } catch {} }
  $t
}

function Measure-Once([string] $exe, [bool] $chat) {
  if (Up) { throw 'a clawd-pet is already running on 127.0.0.1:23490' }
  New-Item -ItemType Directory -Force $dir | Out-Null
  $cfg = if ($chat) { '{"ai":{"enabled":true}}' } else { '{}' }
  Set-Content -Path (Join-Path $dir 'config.json') -Value $cfg -Encoding utf8NoBOM
  $pet = Start-Process -FilePath (Resolve-Path $exe) -PassThru
  try {
    foreach ($i in 1..60) { if (Up) { break }; if ($pet.HasExited) { throw "exited with $($pet.ExitCode)" }; Start-Sleep 1 }
    Start-Sleep $Settle
    $a = Cpu (Tree $pet.Id)
    $sw = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep $Seconds
    $procs = @(Tree $pet.Id)
    $b = Cpu $procs
    $ms = $sw.Elapsed.TotalMilliseconds
    $used = 0.0
    foreach ($id in $b.Keys) { $used += $b[$id] - ($(if ($a.ContainsKey($id)) { $a[$id] } else { 0 })) }
    $mem = 0
    foreach ($p in $procs) { $p.Refresh(); $mem += $p.PrivateMemorySize64 }
    [pscustomobject]@{ cpu = 100 * $used / $ms; mb = $mem / 1MB; n = $procs.Count }
  } finally {
    if (-not $pet.HasExited) { Stop-Process -Id $pet.Id -Force }
    # Its WebView2 processes go with it; wait so the next run starts clean.
    Start-Sleep 5
  }
}

function Median([double[]] $v) {
  $s = $v | Sort-Object
  if ($s.Count % 2) { $s[[int][Math]::Floor($s.Count / 2)] } else { ($s[$s.Count / 2 - 1] + $s[$s.Count / 2]) / 2 }
}

$results = @{}
foreach ($round in 1..$Rounds) {
  foreach ($chat in $false, $true) {
    foreach ($name in $Exe.Keys | Sort-Object) {
      $r = Measure-Once $Exe[$name] $chat
      $key = "$name, chat $(if ($chat) { 'on' } else { 'off' })"
      if (-not $results.ContainsKey($key)) { $results[$key] = @() }
      $results[$key] += $r
      Write-Host ('{0} (round {1}): cpu {2:N2}% of a core, private {3:N1} MB, {4} processes' -f $key, $round, $r.cpu, $r.mb, $r.n)
    }
  }
}
foreach ($key in $results.Keys | Sort-Object) {
  $rs = $results[$key]
  $line = 'cpu {0:N2}% of a core, private {1:N1} MB, {2} processes (median of {3}; cpu {4})' -f `
    (Median ($rs | ForEach-Object cpu)), (Median ($rs | ForEach-Object mb)), $rs[-1].n, $rs.Count, (($rs | ForEach-Object { '{0:N2}' -f $_.cpu }) -join ' / ')
  Write-Host "::notice title=idle $key::$line"
}
