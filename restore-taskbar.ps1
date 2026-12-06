# Emergency: bring back the normal Windows taskbar.
# Normally not needed: the bar restores it on exit, and a watchdog
# restores it even if the bar crashes.

Stop-Process -Name "Dockline" -ErrorAction SilentlyContinue
Stop-Process -Name "taskbar" -ErrorAction SilentlyContinue

Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class NativeTaskbar {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [StructLayout(LayoutKind.Sequential)] public struct APPBARDATA {
    public uint cbSize; public IntPtr hWnd; public uint uCallbackMessage; public uint uEdge; public RECT rc; public IntPtr lParam;
  }
  [DllImport("shell32.dll")] public static extern UIntPtr SHAppBarMessage(uint msg, ref APPBARDATA data);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd, int cmd);
}
"@

$SW_SHOWNOACTIVATE = 4
$ABM_SETSTATE = 0xA
$ABS_ALWAYSONTOP = 2

$tray = [NativeTaskbar]::FindWindow("Shell_TrayWnd", $null)
[NativeTaskbar]::ShowWindow($tray, $SW_SHOWNOACTIVATE) | Out-Null

$secondary = [IntPtr]::Zero
while (($secondary = [NativeTaskbar]::FindWindowEx([IntPtr]::Zero, $secondary, "Shell_SecondaryTrayWnd", $null)) -ne [IntPtr]::Zero) {
  [NativeTaskbar]::ShowWindow($secondary, $SW_SHOWNOACTIVATE) | Out-Null
}

$data = New-Object NativeTaskbar+APPBARDATA
$data.cbSize = [uint32][Runtime.InteropServices.Marshal]::SizeOf($data)
$data.hWnd = $tray
$data.lParam = [IntPtr]$ABS_ALWAYSONTOP
[NativeTaskbar]::SHAppBarMessage($ABM_SETSTATE, [ref]$data) | Out-Null

Write-Host "הרזח Windows לש תומישמה תרוש"
