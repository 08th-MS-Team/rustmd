# Measures mdview.exe startup and memory for one document (design doc 6.4). Used by CI.
#   pwsh tools/perf-probe.ps1 -Exe target/x86_64-pc-windows-msvc/release/mdview.exe -Doc tests/fixtures/basic.md -Label basic -Out perf/basic.json
# The exe is copied into a scratch folder with [General] Log=1 so its perf marks (log::mark) are
# written to mdview.data/mdview.log. Memory is the sum over mdview.exe and all of its descendants
# (the WebView2 browser, renderer, GPU and utility processes), sampled after the page settles.
# The window is shown without activation (it never takes the focus) and, when there is more than one
# display, placed on a secondary one so a local run does not cover the desktop (-Display picks another).
param(
  [Parameter(Mandatory)] [string]$Exe,
  [Parameter(Mandatory)] [string]$Doc,
  [Parameter(Mandatory)] [string]$Label,
  [Parameter(Mandatory)] [string]$Out,
  [int]$TimeoutSec = 60,
  [int]$SettleSec = 5,
  # Extra [General] lines such as "HardwareAcceleration=0".
  [string[]]$General = @(),
  # [Preview] lines such as "MaxChars=0" (measure the full render pipeline of a huge document).
  [string[]]$Preview = @(),
  # Display for the window: 0 = the first secondary display if there is one (else where the app puts it),
  # 1 = the primary display, 2.. = secondary displays from left to right.
  [int]$Display = 0
)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

namespace MdviewPerf {
  public static class Win {
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);

    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] struct MONITORINFO { public int cbSize; public RECT rcMonitor; public RECT rcWork; public uint dwFlags; }
    delegate bool MonitorEnumProc(IntPtr monitor, IntPtr hdc, IntPtr rect, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumDisplayMonitors(IntPtr hdc, IntPtr clip, MonitorEnumProc proc, IntPtr data);
    [DllImport("user32.dll")] static extern bool GetMonitorInfoW(IntPtr monitor, ref MONITORINFO info);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);

    // Work areas in physical pixels (the coordinates mdview saves in [Window]): primary first, then left to right.
    public static RECT[] WorkAreas() {
      IntPtr old = SetThreadDpiAwarenessContext(new IntPtr(-4));  // PER_MONITOR_AWARE_V2
      var primary = new List<RECT>();
      var others = new List<RECT>();
      try {
        EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, (m, dc, r, d) => {
          var info = new MONITORINFO();
          info.cbSize = Marshal.SizeOf(info);
          if (GetMonitorInfoW(m, ref info)) ((info.dwFlags & 1) != 0 ? primary : others).Add(info.rcWork);
          return true;
        }, IntPtr.Zero);
      } finally {
        SetThreadDpiAwarenessContext(old);
      }
      others.Sort((a, b) => a.Left != b.Left ? a.Left.CompareTo(b.Left) : a.Top.CompareTo(b.Top));
      primary.AddRange(others);
      return primary.ToArray();
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct STARTUPINFO {
      public int cb; public string lpReserved, lpDesktop, lpTitle;
      public int dwX, dwY, dwXSize, dwYSize, dwXCountChars, dwYCountChars, dwFillAttribute, dwFlags;
      public short wShowWindow, cbReserved2; public IntPtr lpReserved2, hStdInput, hStdOutput, hStdError;
    }
    [StructLayout(LayoutKind.Sequential)] struct PROCESS_INFORMATION { public IntPtr hProcess, hThread; public int dwProcessId, dwThreadId; }
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool CreateProcessW(string app, StringBuilder cmd, IntPtr pa, IntPtr ta, bool inherit, uint flags,
                                      IntPtr env, string cwd, ref STARTUPINFO si, out PROCESS_INFORMATION pi);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);

    // Starts exe with the given show command (it reaches wWinMain as nCmdShow); returns the process id.
    public static int Start(string exe, string args, short show) {
      var si = new STARTUPINFO();
      si.cb = Marshal.SizeOf(si);
      si.dwFlags = 1;  // STARTF_USESHOWWINDOW
      si.wShowWindow = show;
      PROCESS_INFORMATION pi;
      var cmd = new StringBuilder("\"" + exe + "\" " + args);
      if (!CreateProcessW(exe, cmd, IntPtr.Zero, IntPtr.Zero, false, 0, IntPtr.Zero, null, ref si, out pi))
        throw new System.ComponentModel.Win32Exception();
      CloseHandle(pi.hThread);
      CloseHandle(pi.hProcess);
      return pi.dwProcessId;
    }
  }
}
'@

function Get-ProcessTree([int]$RootId) {
  $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, PrivatePageCount, WorkingSetSize
  $ids = [System.Collections.Generic.HashSet[int]]::new()
  [void]$ids.Add($RootId)
  do {
    $added = 0
    foreach ($p in $all) {
      if ($ids.Contains([int]$p.ParentProcessId) -and $ids.Add([int]$p.ProcessId)) { $added++ }
    }
  } while ($added -gt 0)
  return @($all | Where-Object { $ids.Contains([int]$_.ProcessId) })
}

function Read-Mark([string]$LogPath, [string]$Name) {
  if (-not (Test-Path $LogPath)) { return $null }
  $line = Select-String -Path $LogPath -Pattern "perf: $([regex]::Escape($Name)) (\d+) ms" | Select-Object -First 1
  if ($line) { return [int]$line.Matches[0].Groups[1].Value }
  return $null
}

$work = Join-Path ([IO.Path]::GetTempPath()) "mdview-perf-$Label-$PID"
Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$exeCopy = Join-Path $work 'mdview.exe'
Copy-Item $Exe $exeCopy
$extra = ($General | ForEach-Object { "$_`r`n" }) -join ''
if ($Preview) { $extra += "[Preview]`r`n" + (($Preview | ForEach-Object { "$_`r`n" }) -join '') }
$areas = [MdviewPerf.Win]::WorkAreas()
$index = if ($Display -gt 0) { $Display - 1 } elseif ($areas.Count -gt 1) { 1 } else { -1 }
if ($index -ge $areas.Count) { throw "no display $Display (found $($areas.Count))" }
if ($index -ge 0) {
  # Same window size on every display (the size changes how much of the preview is laid out).
  $a = $areas[$index]
  $w = [math]::Min(1280, $a.Right - $a.Left)
  $h = [math]::Min(900, $a.Bottom - $a.Top)
  $extra += "[Window]`r`nX=$($a.Left)`r`nY=$($a.Top)`r`nWidth=$w`r`nHeight=$h`r`nMaximized=0`r`n"
  Write-Host "window: display $($index + 1) of $($areas.Count) at ($($a.Left), $($a.Top)), ${w}x${h}"
}
Set-Content -Path (Join-Path $work 'mdview.ini') -Value "[General]`r`nLog=1`r`nSingleInstance=0`r`n$extra" -Encoding utf8
$log = Join-Path $work 'mdview.data\mdview.log'
$docPath = (Resolve-Path $Doc).Path

# SW_SHOWNOACTIVATE: the window appears behind the active one and never takes the focus.
$proc = Get-Process -Id ([MdviewPerf.Win]::Start($exeCopy, "`"$docPath`"", 4))
$null = $proc.Handle  # keeps a handle so that ExitCode can be read after an early exit
try {
  $deadline = (Get-Date).AddSeconds($TimeoutSec)
  while ($null -eq (Read-Mark $log 'first.render')) {
    if ($proc.HasExited) {
      if (Test-Path $log) { Get-Content $log | Write-Host }
      throw "mdview.exe exited early (code $($proc.ExitCode))"
    }
    if ((Get-Date) -gt $deadline) {
      if (Test-Path $log) { Get-Content $log | Write-Host }
      throw "no first.render mark within $TimeoutSec s"
    }
    Start-Sleep -Milliseconds 100
  }
  Start-Sleep -Seconds $SettleSec
  $tree = Get-ProcessTree $proc.Id
  # Minimized: the app hides the page and asks WebView2 for MemoryUsageTargetLevel LOW.
  $proc.Refresh()
  [void][MdviewPerf.Win]::ShowWindow($proc.MainWindowHandle, 7)  # SW_SHOWMINNOACTIVE (SW_MINIMIZE activates another window)
  Start-Sleep -Seconds $SettleSec
  $minimized = Get-ProcessTree $proc.Id
  $result = [ordered]@{
    label         = $Label
    docKB         = [math]::Round((Get-Item $docPath).Length / 1KB, 1)
    exeMB         = [math]::Round((Get-Item $Exe).Length / 1MB, 2)
    appReadyMs    = Read-Mark $log 'app.ready'
    firstRenderMs = Read-Mark $log 'first.render'
    # Measured by the page from doc.open: editor shows the text / whole preview applied / longest frame gap.
    editableMs    = Read-Mark $log 'load.editableMs'
    previewMs     = Read-Mark $log 'load.previewMs'
    maxStallMs    = Read-Mark $log 'load.maxStallMs'
    privateMB     = [math]::Round(($tree | Measure-Object PrivatePageCount -Sum).Sum / 1MB, 1)
    workingSetMB  = [math]::Round(($tree | Measure-Object WorkingSetSize -Sum).Sum / 1MB, 1)
    minimizedPrivateMB = [math]::Round(($minimized | Measure-Object PrivatePageCount -Sum).Sum / 1MB, 1)
    minimizedWorkingSetMB = [math]::Round(($minimized | Measure-Object WorkingSetSize -Sum).Sum / 1MB, 1)
    processes     = $tree.Count
  }
  New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null
  $result | ConvertTo-Json | Set-Content -Path $Out -Encoding utf8
  $result | Format-Table -AutoSize | Out-String | Write-Host
} finally {
  if (-not $proc.HasExited) {
    Get-ProcessTree $proc.Id | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
  }
  Start-Sleep -Milliseconds 500
  Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}
