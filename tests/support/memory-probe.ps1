param(
    [Parameter(Mandatory=$true)][int]$OwnerId,
    [Parameter(Mandatory=$true)][int]$ServerId,
    [Parameter(Mandatory=$true)][string]$ProfilePath
)
$ErrorActionPreference='Stop'

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class PortroveMemory {
    [StructLayout(LayoutKind.Sequential)]
    struct Counters {
        public uint Size, PageFaults;
        public UIntPtr PeakWorkingSet, WorkingSet, PeakPagedPool, PagedPool,
            PeakNonPagedPool, NonPagedPool, Committed, PeakCommitted,
            PrivateCommitted, PrivateWorkingSet;
        public ulong SharedCommit;
    }
    [DllImport("kernel32.dll", SetLastError=true)]
    static extern bool K32GetProcessMemoryInfo(IntPtr process, ref Counters counters, uint size);
    public static ulong? PrivateWorkingSet(IntPtr process) {
        var counters = new Counters { Size = (uint) Marshal.SizeOf(typeof(Counters)) };
        if (!K32GetProcessMemoryInfo(process, ref counters, counters.Size)) return null;
        return counters.PrivateWorkingSet.ToUInt64();
    }
}
'@

$known=[Collections.Generic.HashSet[int]]::new()
[void]$known.Add($OwnerId)
$webviews=@(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'")
foreach ($item in $webviews) {
    if ($item.CommandLine -and $item.CommandLine.IndexOf($ProfilePath,[StringComparison]::OrdinalIgnoreCase) -ge 0) {
        [void]$known.Add([int]$item.ProcessId)
    }
}
do {
    $count=$known.Count
    foreach ($item in $webviews) {
        if ($known.Contains([int]$item.ParentProcessId)) { [void]$known.Add([int]$item.ProcessId) }
    }
} while ($known.Count -ne $count)

$view=@(Get-Process -Id @($known) -ErrorAction SilentlyContinue)
$window=$view | Where-Object Id -eq $OwnerId
if (!$window) { throw 'The desktop process exited.' }
$server=Get-Process -Id $ServerId
$privateBytes=($view | Measure-Object PrivateMemorySize64 -Sum).Sum
$resident=$null
try {
    $residentBytes=@(foreach ($process in $view) { [PortroveMemory]::PrivateWorkingSet($process.Handle) })
    if ($residentBytes.Count -eq $view.Count -and $residentBytes -notcontains $null) {
        $resident=[math]::Round(($residentBytes | Measure-Object -Sum).Sum/1MB,2)
    }
} catch {}

$dedicated=$shared=$null
try {
    $gpuRows=@(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory | Where-Object {
        $_.Name -match '^pid_(\d+)_' -and $known.Contains([int]$Matches[1])
    })
    if ($gpuRows.Count) {
        $dedicated=[math]::Round(($gpuRows | Measure-Object DedicatedUsage -Sum).Sum/1MB,2)
        $shared=[math]::Round(($gpuRows | Measure-Object SharedUsage -Sum).Sum/1MB,2)
    }
} catch {}

[ordered]@{
    uiProcesses=$view.Count
    webView2Processes=@($view | Where-Object ProcessName -eq 'msedgewebview2').Count
    windowPrivateMiB=[math]::Round($window.PrivateMemorySize64/1MB,2)
    uiGroupPrivateMiB=[math]::Round($privateBytes/1MB,2)
    uiGroupResidentPrivateMiB=$resident
    supervisorPrivateMiB=[math]::Round($server.PrivateMemorySize64/1MB,2)
    uiPrivatePlusSupervisorMiB=[math]::Round(($privateBytes+$server.PrivateMemorySize64)/1MB,2)
    gpuDedicatedMiB=$dedicated
    gpuSharedMiB=$shared
} | ConvertTo-Json -Compress
