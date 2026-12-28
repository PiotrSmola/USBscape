# Measures what the app costs: processor time, memory, handles and disk writes.
# Run by hand on GitHub or on any Windows computer with nobody at the mouse:
#   ./packaging/measure.ps1 -Exe dist/USBscape.exe -Out ui
param([string]$Exe = "dist\USBscape.exe", [string]$Out = "ui", [string]$Effects = "glass,flat")
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Native {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string n);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
}
"@
[void][Native]::SetProcessDPIAware()
$Exe = (Resolve-Path $Exe).Path
[void](New-Item -ItemType Directory -Force $Out)
$Out = (Resolve-Path $Out).Path
$UIA = [System.Windows.Automation.AutomationElement]
$Children = [System.Windows.Automation.TreeScope]::Children
$All = [System.Windows.Automation.TreeScope]::Descendants

function Windows($p) {
  $own = New-Object System.Windows.Automation.PropertyCondition $UIA::ProcessIdProperty, $p.Id
  # The panel that waits for the next click lies below the screen.
  $floor = [System.Windows.Forms.SystemInformation]::VirtualScreen.Bottom
  @($UIA::RootElement.FindAll($Children, $own) |
    Where-Object { $_.Current.Name -eq "USBscape" -and $_.Current.BoundingRectangle.Top -lt $floor })
}
function Until($what, $seconds, $test) {
  $end = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $end) {
    $r = & $test
    if ($r) { return $r }
    Start-Sleep -Milliseconds 200
  }
  throw "Timed out: $what"
}
function Find($p, $name) {
  Until "control '$name'" 20 {
    foreach ($w in (Windows $p)) {
      $w.FindAll($All, [System.Windows.Automation.Condition]::TrueCondition) |
        Where-Object { $_.Current.Name -like "$name*" -and $_.Current.IsEnabled } |
        Select-Object -First 1
    }
  }
}
function Click($p, $name) {
  $r = (Find $p $name).Current.BoundingRectangle
  [void][Native]::SetCursorPos([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2))
  Start-Sleep -Milliseconds 250
  [Native]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero)
  Start-Sleep -Milliseconds 80
  [Native]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero)
  Start-Sleep -Milliseconds 900
  Write-Host "clicked $name"
}
function Hotkey {
  foreach ($k in 0x5B, 0x10, 0x55) { [Native]::keybd_event($k, 0, 0, [IntPtr]::Zero) }
  foreach ($k in 0x55, 0x10, 0x5B) { [Native]::keybd_event($k, 0, 2, [IntPtr]::Zero) }
}
function Memory($p, $when) {
  $p.Refresh()
  $line = "{0}: {1:N0} MB working set, {2:N0} MB private" -f $when, ($p.WorkingSet64 / 1MB), ($p.PrivateMemorySize64 / 1MB)
  Write-Host $line
  if ($env:GITHUB_STEP_SUMMARY) { $line | Out-File -Append -Encoding utf8 $env:GITHUB_STEP_SUMMARY }
}
function Launch($options) { Start-Process $Exe -ArgumentList $options -PassThru }
function Alive($p) { if ($p.HasExited) { throw "USBscape ended with code $($p.ExitCode)" } }


$rows = New-Object System.Collections.ArrayList
$script:Mode = ""
function Note($what, $cpu, $p) {
  $p.Refresh()
  $w = Get-CimInstance Win32_Process -Filter "ProcessId=$($p.Id)"
  $row = [pscustomobject]@{
    mode = $Mode; what = $what; cpu = $cpu
    working = [math]::Round($p.WorkingSet64 / 1MB, 1); private = [math]::Round($p.PrivateMemorySize64 / 1MB, 1)
    handles = $p.HandleCount; threads = $p.Threads.Count; written = [math]::Round($w.WriteTransferCount / 1KB, 1)
  }
  [void]$rows.Add($row)
  Write-Host ("METRIC " + ($row | ConvertTo-Json -Compress))
}
# Processor time as a share of one core, while $during runs again and again.
function Load($p, $what, $seconds, $during) {
  $p.Refresh(); $a = $p.TotalProcessorTime; $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.Elapsed.TotalSeconds -lt $seconds) {
    if ($during) { & $during } else { Start-Sleep -Milliseconds 200 }
  }
  $p.Refresh(); $used = ($p.TotalProcessorTime - $a).TotalSeconds
  Note $what ([math]::Round($used / $t.Elapsed.TotalSeconds * 100, 2)) $p
}
function Rest($seconds) {
  $end = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $end) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 50 }
}
# A plain window under the app whose colour can change like a playing video.
$form = New-Object System.Windows.Forms.Form
$form.FormBorderStyle = "None"; $form.WindowState = "Maximized"; $form.BackColor = "SteelBlue"
$form.Show(); Rest 1
$script:n = 0
$video = {
  $script:n = ($script:n + 5) % 200
  $form.BackColor = [System.Drawing.Color]::FromArgb(40, 30 + $script:n, 230 - $script:n)
  [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 33
}
$mouse = {
  $script:n = ($script:n + 7) % 500
  [void][Native]::SetCursorPos(150 + $script:n, 200 + $script:n / 2); Start-Sleep -Milliseconds 16
}

# Real devices of this computer, no window.
$Mode = "tray"
$p = Launch "--en --tray --background"
Rest 6
Load $p "Tray, real devices" 40
taskkill /F /PID $p.Id | Out-Null

foreach ($Mode in $Effects.Split(",")) {
  $watch = [Diagnostics.Stopwatch]::StartNew()
  $p = Launch "--demo --en --tray --background --effects $Mode"
  Rest 5
  Load $p "Tray after start" 15
  $watch.Restart(); Hotkey
  [void](Until "panel" 20 { Windows $p })
  Write-Host "METRIC-TIME $Mode panel $($watch.ElapsedMilliseconds) ms"
  Click $p "Keep open"
  Rest 3
  Load $p "Panel, still" 10
  Load $p "Panel, video below" 10 $video
  Click $p "Show port"
  [void](Find $p "Speed test")
  [void][Native]::SetCursorPos(500, 5)
  Rest 9
  Load $p "Map, still" 15
  Load $p "Map, video below" 10 $video
  Load $p "Map, mouse moving" 10 $mouse
  Click $p "Speed test"
  [void][Native]::SetCursorPos(500, 5)
  Rest 3
  Load $p "Speed test page, still" 10
  Click $p "Close"
  Until "window closes" 20 { -not (Windows $p) } | Out-Null
  Note "Tray right after closing" 0 $p
  Rest 33
  Load $p "Tray 33 s after closing" 15
  foreach ($i in 1..15) {
    Hotkey; [void](Until "panel" 20 { Windows $p }); Rest 1
    Hotkey; Until "panel closes" 20 { -not (Windows $p) } | Out-Null; Rest 0.5
  }
  Rest 33
  Load $p "Tray after 15 more panels" 10
  taskkill /F /PID $p.Id | Out-Null
  Rest 1
  $watch.Restart()
  $p = Launch "--demo --en --tray --effects $Mode"
  [void](Find $p "Speed test")
  Write-Host "METRIC-TIME $Mode window $($watch.ElapsedMilliseconds) ms"
  taskkill /F /PID $p.Id | Out-Null
  Rest 1
}
$rows | Export-Csv -NoTypeInformation -Encoding utf8 (Join-Path $Out "measure.csv")
Write-Host ("METRIC-SIZE exe {0:N2} MB" -f ((Get-Item $Exe).Length / 1MB))
