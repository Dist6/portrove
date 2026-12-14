param(
    [Parameter(Mandatory=$true)][int]$OwnerId,
    [Parameter(Mandatory=$true)][ValidateSet('resize','show','capture','close')][string]$Action,
    [int]$Width=1200, [int]$Height=780, [string]$File
)
$ErrorActionPreference='Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class PortroveProbe {
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public int L,T,R,B; }
    [StructLayout(LayoutKind.Sequential)]
    public struct Point { public int X,Y; }
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hwnd, out Rect bounds);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out Rect bounds);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int w, int h, uint flags);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hwnd, ref Point point);
    [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(Point point);
    [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr hwnd, uint kind);
    public static Rect Client(IntPtr hwnd) { Rect bounds; GetClientRect(hwnd,out bounds); return bounds; }
    public static Rect Outer(IntPtr hwnd) { Rect bounds; GetWindowRect(hwnd,out bounds); return bounds; }
    public static Point Origin(IntPtr hwnd) { Point point = new Point(); ClientToScreen(hwnd,ref point); return point; }
    public static bool IsVisibleAt(IntPtr hwnd, int x, int y) {
        return GetAncestor(WindowFromPoint(new Point { X=x, Y=y }), 2) == hwnd;
    }
}
'@
[void][PortroveProbe]::SetProcessDPIAware()
$app=Get-Process -Id $OwnerId
$hwnd=$app.MainWindowHandle
if (!$hwnd) {throw 'The test process has no window.'}
if ($Action -eq 'close') {
    if (!$app.CloseMainWindow()) {throw 'Could not close the test window.'}
    return
}
$client=[PortroveProbe]::Client($hwnd)
if ($Action -eq 'resize') {
    $outer=[PortroveProbe]::Outer($hwnd)
    $outerWidth=$Width + ($outer.R - $outer.L) - $client.R
    $outerHeight=$Height + ($outer.B - $outer.T) - $client.B
    if (![PortroveProbe]::SetWindowPos($hwnd,[IntPtr]::Zero,0,0,$outerWidth,$outerHeight,0x16)) {
        throw 'Could not resize the test window.'
    }
    Start-Sleep -Milliseconds 180
    $client=[PortroveProbe]::Client($hwnd)
    [pscustomobject]@{ width=$client.R; height=$client.B } | ConvertTo-Json -Compress
    return
}
if (![PortroveProbe]::SetWindowPos($hwnd,[IntPtr](-1),16,16,0,0,0x51)) {
    throw 'Could not bring the test window above the other windows.'
}
Start-Sleep -Milliseconds 400
if ($Action -eq 'show') { return }
$origin=[PortroveProbe]::Origin($hwnd)
foreach ($point in @(@(8,8), @(($client.R-9),8), @(8,($client.B-9)), @(($client.R-9),($client.B-9)), @([int]($client.R/2),[int]($client.B/2)))) {
    if (![PortroveProbe]::IsVisibleAt($hwnd,($origin.X+$point[0]),($origin.Y+$point[1]))) {
        throw 'The test window is covered or extends beyond the display.'
    }
}
if (!$File) {throw 'Specify where to save the test screenshot.'}
Add-Type -AssemblyName System.Drawing
$bitmap=[Drawing.Bitmap]::new($client.R,$client.B)
$surface=[Drawing.Graphics]::FromImage($bitmap)
try {
    $surface.CopyFromScreen($origin.X,$origin.Y,0,0,$bitmap.Size)
    $bitmap.Save($File,[Drawing.Imaging.ImageFormat]::Png)
} finally {
    [void][PortroveProbe]::SetWindowPos($hwnd,[IntPtr](-2),0,0,0,0,0x13)
    $surface.Dispose()
    $bitmap.Dispose()
}
