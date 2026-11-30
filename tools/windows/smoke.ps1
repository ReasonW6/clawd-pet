# Starts a built clawd-pet.exe, sends it a few Claude Code hook events over its real
# HTTP endpoint and takes a screenshot of the desktop after each.
#
#   pwsh tools/windows/smoke.ps1 -Exe src-tauri/target/release/clawd-pet.exe -Out shots
#
# Fails when the pet doesn't answer on 127.0.0.1:23490 or exits on the way. Quit any
# pet already running first: the port doubles as the single-instance lock.
param(
  [Parameter(Mandatory)] [string] $Exe,
  [Parameter(Mandatory)] [string] $Out
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
New-Item -ItemType Directory -Force $Out | Out-Null
$base = 'http://127.0.0.1:23490/clawd-pet'

function Shot([string] $name) {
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

function Hook([string] $event, [hashtable] $extra = @{}) {
  $h = @{ session_id = '11111111-2222-3333-4444-555555555555'; cwd = 'C:\code\clawd-pet'; hook_event_name = $event }
  foreach ($k in $extra.Keys) { $h[$k] = $extra[$k] }
  $h
}

function Alive {
  if ($pet.HasExited) { throw "clawd-pet exited with code $($pet.ExitCode)" }
}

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
  $job = Start-Job -ScriptBlock {
    param($uri, $json, $headers)
    try {
      Invoke-RestMethod -Method Post -Uri $uri -ContentType 'application/json; charset=utf-8' `
        -Headers $headers -Body ([Text.Encoding]::UTF8.GetBytes($json)) -TimeoutSec 60 | Out-Null
    } catch {}
  } -ArgumentList "$base/permission", ($req | ConvertTo-Json -Depth 6 -Compress), $headers
  Start-Sleep 4
  Alive
  Shot '03-permission'

  Post 'event' (Hook 'Stop')
  Start-Sleep 3
  Alive
  Shot '04-done'
  Wait-Job $job -Timeout 20 | Out-Null
  Remove-Job $job -Force
  Alive
  Write-Host 'smoke ok'
} finally {
  if (-not $pet.HasExited) { Stop-Process -Id $pet.Id -Force }
}
