# Clicks through the real app on Windows. Controls are found with UI Automation,
# the same way a screen reader finds them, then clicked with the mouse.
param([string]$Exe = "dist\USBscape.exe", [string]$Out = "ui")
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

function Shot($name) {
  # Live glass leaves itself out of screen captures. Ask it to show up for once.
  $tray = [Native]::FindWindow("USBscape.Tray.1", [NullString]::Value)
  [void][Native]::PostMessage($tray, 0x800D, [IntPtr]::Zero, [IntPtr]::Zero)
  Start-Sleep -Milliseconds 700
  $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $image = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  $g = [System.Drawing.Graphics]::FromImage($image)
  $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
  $image.Save((Join-Path $Out "$name.png"))
  $script:Middle = $image.GetPixel($b.Width / 2, $b.Height / 2)
  $g.Dispose(); $image.Dispose()
}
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
  Shot "failed"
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

# 1. Tray only, then the panel, the window, and back to the tray.
$p = Launch "--demo --en --tray --background --effects glass"
Start-Sleep 4
Alive $p
if (Windows $p) { throw "A window opened although only the tray was requested" }
Memory $p "Tray after start"
Hotkey
[void](Find $p "Open the full app")
Start-Sleep 2
Shot "1-panel"
Hotkey
Until "panel closes" 10 { -not (Windows $p) } | Out-Null
Start-Sleep 1
# What changes under an open panel must show through it.
$form = New-Object System.Windows.Forms.Form
$form.FormBorderStyle = "None"
$form.BackColor = "White"
$form.WindowState = "Maximized"
$form.TopMost = $true
$form.Show()
function Pump { foreach ($i in 1..15) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 100 } }
Pump
Hotkey
Click $p "Keep open"
$form.BackColor = "Magenta"
Pump
Shot "1-panel-live"
Write-Host "Under the glass: $Middle"
$form.Close()
if ($Middle.R -lt $Middle.G + 40) { throw "The glass did not follow the desktop" }
Hotkey
Until "pinned panel closes" 10 { -not (Windows $p) } | Out-Null
Start-Sleep 1
Hotkey
Click $p "Show port"
[void](Find $p "Speed test")
Start-Sleep 2
Shot "2-map"
Memory $p "Window open"
# The picture under the glass stands still for 12 s after a screenshot.
Start-Sleep 14
$p.Refresh()
$before = $p.TotalProcessorTime
Start-Sleep 10
$p.Refresh()
Write-Host ("Open window at rest: {0:N1}% of one processor" -f (($p.TotalProcessorTime - $before).TotalSeconds * 10))

# 2. A test with consent, then the other pages.
Click $p "Test speed"
Click $p "Test again"
[void](Find $p "This is the right drive")
Start-Sleep 1
Shot "3-consent"
Click $p "This is the right drive"
Click $p "Start test"
[void](Find $p "Save as image")
Start-Sleep 1
Shot "4-result"
Click $p "Compare cables"
Shot "5-cables"
Click $p "History"
Click $p "Connections"
Shot "6-connections"
Click $p "Settings"
Click $p "Dark"
Click $p "Polski"
Shot "7-settings"
Click $p "Zamknij"
Until "window closes" 10 { -not (Windows $p) } | Out-Null
Alive $p
Memory $p "Tray after closing"
Start-Sleep 33
Memory $p "Tray 33 s later"
Alive $p
# Opening again and again must not pile up memory.
foreach ($i in 1..6) {
  Hotkey
  [void](Find $p "Uruchamiaj z systemem")
  Start-Sleep 1
  Hotkey
  Until "panel closes again" 10 { -not (Windows $p) } | Out-Null
  Start-Sleep 1
}
Start-Sleep 33
Memory $p "Tray after 6 more panels"
# An installer closes the app the same way before it replaces the file.
taskkill /PID $p.Id | Out-Host
if (-not $p.WaitForExit(15000)) { throw "USBscape ignored the request to close" }

# 3. The first start asks how clear the glass should be.
$p = Launch "--demo --pl --tray --welcome --effects glass"
[void](Find $p "Gotowe")
Start-Sleep 2
Shot "8-welcome"
Click $p "Gotowe"
# Then the tour goes through the pages. Seven steps with the tray.
foreach ($i in 1..6) {
  Shot "8-tour-$i"
  Click $p "Dalej"
}
Shot "8-tour-7"
Click $p "Gotowe"
Click $p "Historia"
taskkill /F /PID $p.Id | Out-Host

# After an update there is a list of changes instead.
$p = Launch "--demo --pl --tray --news --effects glass"
[void](Find $p "Rozumiem")
Start-Sleep 2
Shot "8-news"
Click $p "Zamknij"
Until "window closes over the news" 10 { -not (Windows $p) } | Out-Null
taskkill /F /PID $p.Id | Out-Host

# 4. The notification closes by itself.
$p = Launch "--demo --pl --tray --toast --effects glass"
Until "toast" 15 { Windows $p } | Out-Null
Start-Sleep 3
Shot "9-toast"
Until "toast closes" 20 { -not (Windows $p) } | Out-Null
taskkill /F /PID $p.Id | Out-Host
Write-Host "All steps passed"
