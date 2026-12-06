# Collects what's needed to bring the desktop icons back. Changes nothing.
$ErrorActionPreference = 'Continue'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$out = Join-Path $here 'desktop-report.txt'
$r = New-Object System.Collections.Generic.List[string]
function Add($s) { $r.Add([string]$s) }

Add "=== time: $(Get-Date -Format o)"
Add "=== os: $([Environment]::OSVersion.VersionString)"

Add '=== screens (bounds / work area)'
Add-Type -AssemblyName System.Windows.Forms
foreach ($s in [System.Windows.Forms.Screen]::AllScreens) {
  Add "$($s.DeviceName) primary=$($s.Primary) bounds=$($s.Bounds) work=$($s.WorkingArea)"
}

Add '=== windows taskbar auto-hide (StuckRects3 byte 8: 3=on 2=off)'
try {
  $v = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3' -Name Settings).Settings
  Add ("settings=" + (($v | ForEach-Object { $_.ToString('x2') }) -join ' '))
  Add "byte8=$($v[8])"
} catch { Add "error: $_" }

Add '=== taskbar running'
Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -like '*Taskbar*' } | ForEach-Object { Add "$($_.Id) $($_.Path) started=$($_.StartTime)" }

Add '=== desktop bags (names, sizes)'
$bags = Get-ChildItem 'HKCU:\Software\Microsoft\Windows\Shell\Bags' -ErrorAction SilentlyContinue
foreach ($bag in $bags) {
  $desk = Join-Path $bag.PSPath 'Desktop'
  if (Test-Path $desk) {
    $item = Get-Item $desk
    Add "-- $($bag.PSChildName)\Desktop"
    foreach ($name in $item.GetValueNames()) {
      $val = $item.GetValue($name)
      $len = if ($val -is [byte[]]) { $val.Length } else { "$val" }
      Add "   $name = $len"
    }
  }
}
reg export 'HKCU\Software\Microsoft\Windows\Shell\Bags' (Join-Path $here 'desktop-bags.reg') /y | Out-Null
Add "exported desktop-bags.reg: $(Test-Path (Join-Path $here 'desktop-bags.reg'))"

Add '=== restore points (may need admin)'
try { Get-ComputerRestorePoint -ErrorAction Stop | ForEach-Object { Add "$($_.SequenceNumber) $($_.CreationTime) $($_.Description)" } } catch { Add "not available: $($_.Exception.Message)" }

Add '=== previous versions of the user registry (shadow copies)'
try {
  Get-CimInstance Win32_ShadowCopy -ErrorAction Stop | ForEach-Object { Add "$($_.ID) $($_.InstallDate) $($_.VolumeName)" }
} catch { Add "not available: $($_.Exception.Message)" }

Add '=== our logs'
$app = Join-Path $env:APPDATA 'com.tal.taskbar'
foreach ($f in 'desktop-icons.log','config.json','desktop-layouts.txt') {
  $p = Join-Path $app $f
  if (Test-Path $p) { Copy-Item $p (Join-Path $here ("report-" + $f)) -Force; Add "copied $f" } else { Add "missing $f" }
}

$r | Set-Content -Path $out -Encoding UTF8
