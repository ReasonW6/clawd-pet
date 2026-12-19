# Starts a built clawd-pet.exe, sends it a few Claude Code hook events over its real
# HTTP endpoint and takes a screenshot of the desktop after each.
#
#   pwsh tools/windows/smoke.ps1 -Exe src-tauri/target/release/clawd-pet.exe -Out shots
#
# Fails when the pet doesn't answer on 127.0.0.1:23490, exits on the way, isn't on screen
# when a shot is taken, or holds the permission request past the turn's Stop. Refuses to start while another pet answers on
# the port (it doubles as the single-instance lock, so the events would go to that one).
# Run on a dev machine, it records a session and a finished task in ~/.clawd-pet like a
# real one would (recap, collection).
param(
  [Parameter(Mandatory)] [string] $Exe,
  [Parameter(Mandatory)] [string] $Out
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
# Whether a process has a window titled so that is shown: the pet's answers on the port
# don't tell whether it is on screen.
Add-Type -Namespace Smoke -Name Win -MemberDefinition @'
[DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr p);
[DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
[DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
delegate bool EnumProc(IntPtr h, IntPtr p);
public static bool Shown(int pid, string title) {
  bool found = false;
  EnumWindows((h, p) => {
    uint owner;
    GetWindowThreadProcessId(h, out owner);
    if (owner != pid || !IsWindowVisible(h)) return true;
    var s = new System.Text.StringBuilder(256);
    GetWindowText(h, s, 256);
    if (s.ToString() == title) { found = true; return false; }
    return true;
  }, IntPtr.Zero);
  return found;
}
'@
New-Item -ItemType Directory -Force $Out | Out-Null
$base = 'http://127.0.0.1:23490/clawd-pet'

function Shot([string] $name) {
  Alive
  # Hidden again by something, it would answer every request and show in no picture.
  if (-not [Smoke.Win]::Shown($pet.Id, 'Clawd Pet')) { throw "the pet isn't on screen at $name" }
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bmp = [System.Drawing.Bitmap]::new($b.Width, $b.Height)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
  $bmp.Save((Join-Path $Out "$name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bmp.Dispose()
  Write-Host "shot $name"
}

# Sent with every POST once the pet keeps a hook token (it writes the file at start);
# older builds have none and take requests without it.
$headers = @{}

function Post([string] $path, [hashtable] $body) {
  $json = $body | ConvertTo-Json -Depth 6 -Compress
  Invoke-RestMethod -Method Post -Uri "$base/$path" -ContentType 'application/json; charset=utf-8' `
    -Headers $headers -Body ([Text.Encoding]::UTF8.GetBytes($json)) | Out-Null
}

function Hook([string] $name, [hashtable] $extra = @{}) {
  $h = @{ session_id = '11111111-2222-3333-4444-555555555555'; cwd = 'C:\code\clawd-pet'; hook_event_name = $name }
  foreach ($k in $extra.Keys) { $h[$k] = $extra[$k] }
  $h
}

function Alive {
  if ($pet.HasExited) { throw "clawd-pet exited with code $($pet.ExitCode)" }
}

# A pet already running would answer the pings and get the events, and the new one
# would quietly exit.
$running = $true
try { Invoke-RestMethod "$base/ping" -TimeoutSec 2 | Out-Null } catch { $running = $false }
if ($running) { throw 'a clawd-pet is already running on 127.0.0.1:23490: quit it first' }

$pet = Start-Process -FilePath (Resolve-Path $Exe) -PassThru
try {
  $up = $false
  foreach ($i in 1..60) {
    Alive
    try { Invoke-RestMethod "$base/ping" -TimeoutSec 2 | Out-Null; $up = $true; break } catch { Start-Sleep 1 }
  }
  if (-not $up) { throw 'clawd-pet never answered on 127.0.0.1:23490' }
  Write-Host 'pet is up'
  $tokenFile = Join-Path $env:USERPROFILE '.clawd-pet\hook-token'
  if (Test-Path $tokenFile) { $headers['X-Clawd-Token'] = (Get-Content -Raw $tokenFile).Trim() }

  Start-Sleep 8
  Shot '01-idle'

  Post 'event' (Hook 'SessionStart' @{ source = 'startup' })
  Post 'event' (Hook 'UserPromptSubmit')
  Post 'event' (Hook 'PreToolUse' @{ tool_name = 'Bash'; tool_use_id = 'toolu_smoke_1'; tool_input = @{ command = 'cargo test --release' } })
  Start-Sleep 3
  Alive
  Shot '02-working'

  # A permission request is held open until it is answered; the turn's Stop lets it go.
  $req = Hook 'PermissionRequest' @{ tool_name = 'Bash'; tool_input = @{ command = 'npm run build'; description = 'Build the release' } }
  # The job says whether the request got its answer, or what went wrong.
  $job = Start-Job -ScriptBlock {
    param($uri, $json, $headers)
    try {
      Invoke-RestMethod -Method Post -Uri $uri -ContentType 'application/json; charset=utf-8' `
        -Headers $headers -Body ([Text.Encoding]::UTF8.GetBytes($json)) -TimeoutSec 60 | Out-Null
      'answered'
    } catch { "failed: $($_.Exception.Message)" }
  } -ArgumentList "$base/permission", ($req | ConvertTo-Json -Depth 6 -Compress), $headers
  Start-Sleep 4
  Alive
  Shot '03-permission'

  Post 'event' (Hook 'Stop')
  Start-Sleep 3
  Alive
  Shot '04-done'
  # Stop ends the turn, which lets its held request go; a pet that keeps it holds the
  # connection for the full minute.
  if (-not (Wait-Job $job -Timeout 15)) { Remove-Job $job -Force; throw 'the permission request was still held 15 s after Stop' }
  $answer = Receive-Job $job
  Remove-Job $job -Force
  if ($answer -ne 'answered') { throw "the permission request didn't get its answer: $answer" }
  Write-Host 'permission request let go on Stop'
  Alive
  Write-Host 'smoke ok'
} catch {
  # What the pet itself wrote down, for why.
  $log = Join-Path $env:USERPROFILE '.clawd-pet\clawd-pet.log'
  if (Test-Path $log) { Write-Host '--- clawd-pet.log'; Get-Content -Tail 40 $log | Write-Host }
  throw
} finally {
  if (-not $pet.HasExited) { Stop-Process -Id $pet.Id -Force }
}
