param([ValidateSet('settings','execution','shortcuts','editor','tiles','capture')][string]$Scenario='capture', [int]$X=-1, [int]$Y=-1, [int]$DragX=-1, [int]$DragY=-1, [switch]$Hover, [int[]]$Keys=@(), [int]$Scroll=0, [int]$Frames=0)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class MbsSmoke {
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint key,uint mode);
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left,Top,Right,Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct Point { public int X,Y; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window,out Rect rect);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr window,ref Point point);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window,int mode);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
    [DllImport("user32.dll")] public static extern void keybd_event(byte key,byte scan,uint flags,UIntPtr extra);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags,uint dx,uint dy,uint data,UIntPtr extra);
    public static void Record(IntPtr window, string folder, int count) {
        Rect r; GetWindowRect(window,out r);
        var frames = new System.Collections.Generic.List<System.Drawing.Bitmap>();
        var times = new System.Collections.Generic.List<string>();
        var clock = System.Diagnostics.Stopwatch.StartNew();
        try {
            for (int i=0;i<count;i++) {
                var bitmap = new System.Drawing.Bitmap(r.Right-r.Left,r.Bottom-r.Top);
                using(var g=System.Drawing.Graphics.FromImage(bitmap)) { g.CopyFromScreen(r.Left,r.Top,0,0,bitmap.Size); }
                frames.Add(bitmap); times.Add(clock.ElapsedMilliseconds.ToString());
                System.Threading.Thread.Sleep(16);
            }
            System.IO.Directory.CreateDirectory(folder);
            for (int i=0;i<frames.Count;i++) frames[i].Save(System.IO.Path.Combine(folder,"frame-"+i.ToString("D2")+".png"));
            System.IO.File.WriteAllLines(System.IO.Path.Combine(folder,"times.txt"),times);
        } finally { foreach(var frame in frames) frame.Dispose(); }
    }
}
'@ -ReferencedAssemblies System.Drawing
[void][MbsSmoke]::SetProcessDpiAwarenessContext([IntPtr](-4))
$app=Get-Process escritorio_sim | Select-Object -First 1
$handle=$app.MainWindowHandle
$scale=[MbsSmoke]::GetDpiForWindow($handle)/96.0
if ($handle -eq 0) { throw 'La app no tiene una ventana disponible.' }
[void][MbsSmoke]::ShowWindow($handle,9)
[void][MbsSmoke]::SetForegroundWindow($handle)
Start-Sleep -Milliseconds 250
function Assert-Focus {
    if ([MbsSmoke]::GetForegroundWindow() -ne $handle) { throw 'La app no tiene el foco; no se enviaron entradas.' }
}
function Send-Chord([byte[]]$Keys) {
    Assert-Focus
    foreach($key in $Keys) { [MbsSmoke]::keybd_event($key,[byte][MbsSmoke]::MapVirtualKey($key,0),$(if($key -ge 37 -and $key -le 40){1}else{0}),[UIntPtr]::Zero) }
    Start-Sleep -Milliseconds 80
    for($i=$Keys.Length-1;$i -ge 0;$i--) { $key=$Keys[$i]; [MbsSmoke]::keybd_event($key,[byte][MbsSmoke]::MapVirtualKey($key,0),$(if($key -ge 37 -and $key -le 40){3}else{2}),[UIntPtr]::Zero) }
    if ($Frames -gt 0) { [MbsSmoke]::Record($handle,(Join-Path $PSScriptRoot '../target/mbs-smoke/animation'),[Math]::Min($Frames,20)) }
    Start-Sleep -Milliseconds 650
}
function Click-Client([int]$X,[int]$Y) {
    Assert-Focus
    $point=[MbsSmoke+Point]::new();$point.X=[int]($X*$scale);$point.Y=[int]($Y*$scale)
    [void][MbsSmoke]::ClientToScreen($handle,[ref]$point)
    [void][MbsSmoke]::SetCursorPos($point.X,$point.Y)
    if (!$Hover) {
        [MbsSmoke]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
        [MbsSmoke]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
    }
    Start-Sleep -Milliseconds 450
}
if ($X -ge 0) {
    Click-Client $X $Y
    if ($DragX -ge 0 -or $DragY -ge 0) {
        if ($DragX -lt 0) { $DragX=$X }
        if ($DragY -lt 0) { $DragY=$Y }
        [MbsSmoke]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
        for ($step=1; $step -le 20; $step++) {
            $point=[MbsSmoke+Point]::new();$point.X=[int](($X+($DragX-$X)*$step/20.0)*$scale);$point.Y=[int](($Y+($DragY-$Y)*$step/20.0)*$scale)
            [void][MbsSmoke]::ClientToScreen($handle,[ref]$point)
            [void][MbsSmoke]::SetCursorPos($point.X,$point.Y)
            Start-Sleep -Milliseconds 20
        }
        [MbsSmoke]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
        Start-Sleep -Milliseconds 500
    }
}
if ($Keys.Length -gt 0) { Send-Chord $Keys }
if ($Scroll -ne 0) {
    Assert-Focus
    [MbsSmoke]::mouse_event(0x0800,0,0,[uint32]([int64]$Scroll -band 0xffffffffL),[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 400
}
if ($Scenario -in @('settings','execution','shortcuts','editor')) {
    Send-Chord @(17,18,83)
}
if ($Scenario -in @('execution','shortcuts','editor')) {
    # Coordinates for the default 1280x760 client, Settings centered at 920x560.
    Click-Client 275 550
}
if ($Scenario -in @('shortcuts','editor')) { Click-Client 700 270 }
if ($Scenario -eq 'editor') { Click-Client 975 260 }
if ($Scenario -eq 'tiles') {
    Send-Chord @(17,18,83)
    Send-Chord @(17,18,16,39)
    Send-Chord @(17,18,69)
    Send-Chord @(17,18,16,37)
}
$bounds=[MbsSmoke+Rect]::new()
[void][MbsSmoke]::GetWindowRect($handle,[ref]$bounds)
$bitmap=[System.Drawing.Bitmap]::new($bounds.Right-$bounds.Left,$bounds.Bottom-$bounds.Top)
$graphics=[System.Drawing.Graphics]::FromImage($bitmap)
try {
    $graphics.CopyFromScreen($bounds.Left,$bounds.Top,0,0,$bitmap.Size)
    $folder=Join-Path $PSScriptRoot '../target/mbs-smoke'
    [void][System.IO.Directory]::CreateDirectory($folder)
    $output=Join-Path $folder ($Scenario+'.png')
    $bitmap.Save($output,[System.Drawing.Imaging.ImageFormat]::Png)
    Write-Output ([System.IO.Path]::GetFullPath($output))
    $app.Refresh()
    Write-Output ('Responding: '+$app.Responding)
} finally { $graphics.Dispose();$bitmap.Dispose() }
