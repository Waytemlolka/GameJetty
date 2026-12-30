# Windows x64 at 100% scaling. Run locally with the demo in front and the mouse idle.
param([string]$File=(Join-Path (Split-Path -Parent $PSScriptRoot) "target/release/GameJetty.exe"),[ValidateRange(1,100)][int]$Runs=3,[ValidateRange(0,10000)][int]$MinFrames=0,[switch]$LocalLibrary,[ValidateSet(0,300,1000)][int]$Games=0)
$ErrorActionPreference="Stop"
Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Diagnostics;
using System.Threading;
using System.Collections.Generic;
public static class MotionCheck {
    [StructLayout(LayoutKind.Sequential)] public struct Point {public int x,y;}
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr w);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr w,IntPtr dc);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr w,ref Point p);
    [DllImport("user32.dll")] public static extern bool GetCursorPos(out Point p);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point p);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr w,int msg,int a,int b);
    [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
    [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleBitmap(IntPtr dc,int w,int h);
    [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc,IntPtr obj);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr obj);
    [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);
    [DllImport("gdi32.dll")] static extern bool BitBlt(IntPtr dest,int x,int y,int w,int h,IntPtr src,int a,int b,uint rop);
    [DllImport("gdi32.dll")] static extern uint GetPixel(IntPtr dc,int x,int y);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr w,IntPtr z,int x,int y,int width,int height,int f);
    static Point Move(IntPtr w,int x,int y){
        var pt=new Point{x=x,y=y};
        ClientToScreen(w,ref pt);
        if(WindowFromPoint(pt)!=w)throw new Exception("Test window obscured at "+pt.x+","+pt.y+" under="+WindowFromPoint(pt)+" expected="+w+"");
        SetCursorPos(pt.x,pt.y);
        Thread.Sleep(150);
        return pt;
    }
    static ulong Sample(IntPtr dc,IntPtr buf,Point stripe){
        if(!BitBlt(buf,0,0,1,440,dc,stripe.x,stripe.y,0xCC0020))throw new Exception("Cannot read display");
        ulong sum=0;
        for(int i=0;i<440;i+=19)sum=unchecked(sum*31+GetPixel(buf,0,i));
        return sum;
    }
    // A changed stripe is evidence of a displayed update, not a GPU frame counter.
    public static double[] Run(IntPtr w,int mode){
        // Open View first. Only the layout change is timed, not the menu.
        bool layout=mode==1||mode==2;
        if(layout){
            Move(w,156,17);
            PostMessage(w,513,1,(17<<16)|156);
            PostMessage(w,514,0,(17<<16)|156);
            Thread.Sleep(180);
        }
        int x=layout?215:800;
        int y=mode==1?88:mode==2?56:400;
        var pt=Move(w,x,y);
        var stripe=new Point{x=346,y=322};
        ClientToScreen(w,ref stripe);
        if(WindowFromPoint(stripe)!=w)throw new Exception("Test window obscured");
        var dc=GetDC(IntPtr.Zero);
        var buf=CreateCompatibleDC(dc);
        var bmp=CreateCompatibleBitmap(dc,1,440);
        var old=SelectObject(buf,bmp);
        try{
            var log=new List<double>();
            var prev=Sample(dc,buf,stripe);
            int sent=0;
            var t=Stopwatch.StartNew();
            while(t.Elapsed.TotalMilliseconds<1200){
                if(mode==0||mode==3){
                    if(sent<10 && t.Elapsed.TotalMilliseconds>=sent*80){
                        PostMessage(w,522,(mode==0?-120:120)<<16,(pt.y<<16)|pt.x);
                        sent++;
                    }
                }else if(sent==0){
                    PostMessage(w,513,1,(y<<16)|x);
                    PostMessage(w,514,0,(y<<16)|x);
                    sent++;
                }
                var cur=Sample(dc,buf,stripe);
                if(cur!=prev){
                    log.Add(t.Elapsed.TotalMilliseconds);
                    prev=cur;
                    if(mode==1||mode==2)break;
                }
                Thread.Sleep(1);
            }
            if(log.Count==0)throw new Exception("No visible updates (mode "+mode+")");
            return log.ToArray();
        }finally{
            SelectObject(buf,old);DeleteObject(bmp);DeleteDC(buf);ReleaseDC(IntPtr.Zero,dc);
        }
    }
}
"@
$opts=@{FilePath=(Resolve-Path $File).Path;WindowStyle="Hidden";PassThru=$true}
if($Games -and $LocalLibrary){ throw "Select a single library" }
if($Games){$opts.ArgumentList=@("--demo","--games=$Games")}elseif(!$LocalLibrary){$opts.ArgumentList="--demo"}else{$opts.ArgumentList="--inspect-library"}
$p=Start-Process @opts
$previous=[MotionCheck+Point]::new()
[void][MotionCheck]::GetCursorPos([ref]$previous)
try{
    for($i=0;$i -lt 100;$i++){
        Start-Sleep -Milliseconds 100
        $p.Refresh()
        if($p.HasExited){throw "App exited with code $($p.ExitCode)"}
        if($p.MainWindowHandle -and $p.MainWindowTitle.StartsWith("GameJetty")){break}
    }
    if(!$p.MainWindowTitle.StartsWith("GameJetty")){throw "Test window not ready"}
    $hw=$p.MainWindowHandle
    [void][MotionCheck]::SetForegroundWindow($hw)
    Start-Sleep -Milliseconds $(if($LocalLibrary){4500}else{1800})
    [void][MotionCheck]::SetWindowPos($hw,-1,50,45,1440,880,16)
    Start-Sleep -Milliseconds 250
    $samples=foreach($i in 1..$Runs){
        $down=[MotionCheck]::Run($hw,0)
        $up=[MotionCheck]::Run($hw,3)
        $list=[MotionCheck]::Run($hw,1)
        Start-Sleep -Milliseconds 350
        $grid=[MotionCheck]::Run($hw,2)
        Start-Sleep -Milliseconds 350
        # Last wheel event is due at 9 x 80 ms. The scroll animation
        # adds 154 ms. The capture continues to 1200 ms and can see other
        # repaints after motion stops. Keep the full maximum for comparison.
        $until=9*80+154
        $gapStart=$maxGap=$activeGap=0
        for ($k=1; $k -lt $down.Length; $k++) {
            $gap=$down[$k]-$down[$k-1]
            if ($gap -gt $maxGap) {
                $gapStart=$down[$k-1]
                $maxGap=$gap
            }
            if ($down[$k-1] -le $until -and $gap -gt $activeGap) { $activeGap=$gap }
        }
        $p.Refresh()
        [pscustomobject]@{
            Run=$i; Down=$down.Length; Up=$up.Length; FirstMs=[int]$down[0]
            MaxGapMs=[int]$maxGap; GapAtMs=[int]$gapStart; ActiveGapMs=[int]$activeGap
            LastMs=[int]$down[-1]; ListMs=[int]$list[0]; GridMs=[int]$grid[0]
            WSMiB=[int]($p.WorkingSet64/1MB)
        }
    }
    $samples|Format-Table -AutoSize
    foreach($direction in 'Down','Up'){
        $frames=@($samples.$direction|Sort-Object)
        $middle=$Runs -shr 1
        $median=($frames[$middle]+$frames[$Runs-1-$middle])/2
        if($median -lt $MinFrames){throw "Scroll regression $direction ($median < $MinFrames)"}
    }
}finally{
    [void][MotionCheck]::SetCursorPos($previous.x,$previous.y)
    if(!$p.HasExited){[void]$p.CloseMainWindow();if(!$p.WaitForExit(7000)){throw "Motion test did not exit"}}
    $p.Dispose()
}
