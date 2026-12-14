param(
    [switch]$CheckPicker,
    [switch]$FirstRun,
    [ValidateRange(1, 25)][int]$TrayCycles = 1,
    [string]$Binary = (Join-Path $PSScriptRoot '../target/release/portrove.exe')
)

$ErrorActionPreference = 'Stop'
$app = (Resolve-Path -LiteralPath $Binary).Path
$root = Split-Path -Parent $PSScriptRoot
$output = Join-Path $root 'target/portrove-slint-desktop-check'
$session = Join-Path $output ('session-' + [Guid]::NewGuid().ToString('N'))
$profile = Join-Path $session 'data'
$project = Join-Path $session 'project'
$probe = Join-Path $root 'tests/support/window-probe.ps1'
$memory = Join-Path $root 'tests/support/memory-probe.ps1'
$report = [ordered]@{}
$process = $second = $supervisor = $managed = $token = $base = $null
$fixtureAlias = 'slint-desktop-fixture'

New-Item -ItemType Directory -Path $profile, $project -Force | Out-Null
[IO.File]::WriteAllText((Join-Path $project 'fixture-desktop.cjs'), @'
const http = require('node:http');
console.log('Starting test server');
http.createServer((_, response) => response.end('Slint desktop fixture'))
  .listen(Number(process.env.PORT), '127.0.0.1', () => console.log('Ready and listening'));
let line = 0;
setInterval(() => {
  const sample = ['INFO Build cache checked', 'WARN Watch mode active', 'Error sample for the log preview', 'GET /status'];
  console.log(sample[line++ % sample.length]);
}, 400);
'@)
[IO.File]::WriteAllText((Join-Path $project 'package.json'), '{"name":"desktop-fixture","scripts":{"dev":"node fixture-desktop.cjs"},"dependencies":{"react":"^19.2.0","express":"^5.0.0"}}')
[IO.File]::WriteAllText((Join-Path $project 'compose.yaml'), "services:`n  db:`n    image: postgres:17`n")
& git -C $project init -q
& git -C $project -c core.autocrlf=false add .
& git -C $project -c user.name='Portrove Test' -c user.email='fixture@example.invalid' commit -qm 'Initial fixture'
if ($LASTEXITCODE -ne 0) { throw 'Could not prepare the isolated local Git repository.' }
$node = (Get-Command node.exe -ErrorAction Stop).Source
[IO.File]::WriteAllText((Join-Path $project 'start-fixture.cmd'), ('@"{0}" fixture-desktop.cjs' -f $node))
$seed = @(@{ name = 'Desktop fixture'; alias = $fixtureAlias; path = $project; command = 'start-fixture.cmd'; port = $null; avd = $null })
foreach ($name in @('Inventory API', 'Mobile preview', 'Storefront', 'Workspace with a very long project name')) {
    $alias = $name.ToLowerInvariant().Replace(' ', '-')
    $directory = Join-Path $session $alias
    New-Item -ItemType Directory -Path $directory | Out-Null
    $seed += @{ name = $name; alias = $alias; path = $directory; command = 'npm run dev'; port = 5100 + $seed.Count; avd = $null }
}
if (!$FirstRun) { [IO.File]::WriteAllText((Join-Path $profile 'projects.json'), (ConvertTo-Json -InputObject $seed -Compress)) }

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class PortroveDesktopInput {
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr dc, uint flags);
    [DllImport("user32.dll")]
    static extern bool PostMessage(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumWindow callback, IntPtr data);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out int pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int length);
    delegate bool EnumWindow(IntPtr window, IntPtr data);
    public static IntPtr Dashboard(int pid, string caption = "Portrove") {
        IntPtr found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr window, IntPtr data) {
            int owner; GetWindowThreadProcessId(window, out owner);
            if (owner != pid || !IsWindowVisible(window)) return true;
            var title = new StringBuilder(32);
            GetWindowText(window, title, title.Capacity);
            if (title.ToString() != caption) return true;
            found = window;
            return false;
        }, IntPtr.Zero);
        return found;
    }
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, EnumWindow callback, IntPtr data);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr window, StringBuilder name, int length);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr window, uint message, IntPtr param, string text);
    [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr window, int id);
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr window);
    public static bool SelectFolder(int pid, string path) {
        var dialog = Dashboard(pid, "Select project folder");
        if (dialog == IntPtr.Zero) return false;
        var field = IntPtr.Zero;
        EnumChildWindows(dialog, delegate(IntPtr wnd, IntPtr data) {
            var name = new StringBuilder(64);
            GetClassName(wnd, name, name.Capacity);
            if (name.ToString() == "Edit" && IsWindowVisible(wnd) && GetDlgCtrlID(wnd) == 1152) field = wnd;
            return true;
        }, IntPtr.Zero);
        if (field == IntPtr.Zero || SendMessage(field, 12, IntPtr.Zero, path) == IntPtr.Zero) return false;
        System.Threading.Thread.Sleep(250);
        return PostMessage(GetDlgItem(dialog, 1), 0xf5, IntPtr.Zero, IntPtr.Zero);
    }
    public static bool Close(IntPtr window) {
        return PostMessage(window, 0x0010, IntPtr.Zero, IntPtr.Zero);
    }
    public static void Click(IntPtr window, int x, int y) {
        IntPtr point = new IntPtr((y << 16) | x);
        PostMessage(window, 0x0200, IntPtr.Zero, point);
        PostMessage(window, 0x0201, new IntPtr(1), point);
        PostMessage(window, 0x0202, IntPtr.Zero, point);
    }
}
'@

function Await($Condition, [string]$Failure, [int]$Seconds = 12) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        try {
            $result = & $Condition
            if ($result) { return $result }
        } catch {}
        Start-Sleep -Milliseconds 175
    } while ($timer.Elapsed.TotalSeconds -lt $Seconds)
    throw $Failure
}

function Api([string]$Route, [string]$Method = 'GET') {
    Invoke-RestMethod -DisableKeepAlive -Method $Method -Uri ($base + $Route) -Headers @{ Authorization = 'Bearer ' + $token } -TimeoutSec 4
}

function Click([int]$X, [int]$Y) {
    $handle = [PortroveDesktopInput]::Dashboard($process.Id)
    if ($handle -eq [IntPtr]::Zero) { throw 'Slint dashboard window is unavailable.' }
    [PortroveDesktopInput]::Click($handle, $X, $Y)
    Start-Sleep -Milliseconds 300
}

function Photo([string]$Name, [int]$Width = 498, [int]$Height = 538) {
    Add-Type -AssemblyName System.Drawing
    $bitmap = [Drawing.Bitmap]::new($Width, $Height)
    $surface = [Drawing.Graphics]::FromImage($bitmap)
    try {
        $dc = $surface.GetHdc()
        try {
            if (![PortroveDesktopInput]::PrintWindow([PortroveDesktopInput]::Dashboard($process.Id), $dc, 3)) {
                throw 'Unable to capture the dashboard.'
            }
        } finally { $surface.ReleaseHdc($dc) }
        $bitmap.Save((Join-Path $output ($Name + '.png')), [Drawing.Imaging.ImageFormat]::Png)
    } finally {
        $surface.Dispose()
        $bitmap.Dispose()
    }
}

function Find-Picker {
    Await {
        $child = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($process.Id) AND Name='portrove.exe'" |
            Where-Object { $_.CommandLine -match ' --picker ' } | Select-Object -First 1
        if ($child) { Get-Process -Id $child.ProcessId }
    } 'The temporary folder picker did not open.'
}

function Get-DesktopMemory {
    (& $memory -OwnerId $process.Id -ServerId $supervisor.Id -ProfilePath $profile) | ConvertFrom-Json
}

function ElapsedCpu([double]$Seconds) {
    $process.Refresh()
    $start = $process.TotalProcessorTime.TotalMilliseconds
    $clock = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Milliseconds ([int]($Seconds * 1000))
    $process.Refresh()
    [Math]::Round(($process.TotalProcessorTime.TotalMilliseconds - $start) / $clock.Elapsed.TotalMilliseconds * 100, 2)
}

$launch = @{
    FilePath = $app
    ArgumentList = 'dashboard --data-dir "' + $profile + '" --port 0'
    WindowStyle = 'Normal'
    PassThru = $true
}

try {
    $process = Start-Process @launch -RedirectStandardError (Join-Path $session 'window.stderr.txt')
    $endpoint = Await {
        Get-Content -LiteralPath (Join-Path $profile 'server.json') -Raw | ConvertFrom-Json
    } 'The Slint dashboard did not start its supervisor.'
    $token = $endpoint.token
    $base = 'http://127.0.0.1:' + $endpoint.port
    Await { Api '/api/ping' } 'The test supervisor did not respond.' | Out-Null
    $supervisor = Await {
        $item = Get-CimInstance Win32_Process -Filter "Name='portrove.exe'" | Where-Object {
            $_.CommandLine -and $_.CommandLine.Contains($profile) -and $_.CommandLine -match '\bserve\b'
        } | Select-Object -First 1
        if ($item) { Get-Process -Id $item.ProcessId }
    } 'Could not identify the isolated supervisor.'
    Await { [PortroveDesktopInput]::Dashboard($process.Id) -ne [IntPtr]::Zero } 'Slint did not open a dashboard window.' | Out-Null
    $viewport = (& $probe -OwnerId $process.Id -Action resize -Width 498 -Height 538) | ConvertFrom-Json
    if ($viewport.width -ne 498 -or $viewport.height -ne 538) { throw 'Unexpected desktop viewport.' }
    & $probe -OwnerId $process.Id -Action show
    Start-Sleep -Milliseconds 2000
    $report.initial = Get-DesktopMemory
    if ($FirstRun) { Photo 'first-run' } else { Photo 'projects' }
    if ($CheckPicker -or $FirstRun) {
        $folder = Join-Path $session 'Quick import'
        New-Item -ItemType Directory -Path $folder | Out-Null
        [IO.File]::WriteAllText((Join-Path $folder 'package.json'), '{"scripts":{"dev":"vite"}}')
        if ($FirstRun) { Click 249 322 } else { Click 415 90 }
        Start-Sleep -Milliseconds 1200
        $picker = Find-Picker
        if ($FirstRun) {
            $dialog = Await { [PortroveDesktopInput]::Dashboard($picker.Id, 'Select project folder').ToInt64() } 'The picker dialog is missing.'
            if (![PortroveDesktopInput]::Close([IntPtr]$dialog) -or !$picker.WaitForExit(5000)) { throw 'Cancel left the picker running.' }
            Start-Sleep -Milliseconds 500
            if ((Api '/api/overview').projects) { throw 'Cancel imported a project.' }
            Click 249 322
            Start-Sleep -Milliseconds 1200
            $picker = Find-Picker
        }
        $report.pickerPrivateMiB = [math]::Round($picker.PrivateMemorySize64 / 1MB, 2)
        Await { [PortroveDesktopInput]::SelectFolder($picker.Id, $folder) } 'Could not select a project folder.' | Out-Null
        if (!$picker.WaitForExit(5000)) { throw 'The picker remained open after selection.' }
        $imported = Await { (Api '/api/overview').projects | Where-Object path -EQ $folder } 'The folder was not imported.'
        if ($imported.command -ne 'npm run dev -- --port %PORT%' -or (Api '/api/overview').runs) { throw 'Unexpected command or automatic launch.' }
        Start-Sleep -Milliseconds 550
        Photo 'imported'
        if ($FirstRun) { Write-Output 'First folder added without launching.'; return }
        Click 29 100
        $report.picker = $true
    }
    Click 112 180
    Click 42 163
    Start-Sleep -Milliseconds 1000
    Photo 'detected-command'
    foreach ($size in @(@(360,420), @(900,720))) {
        $bounds = (& $probe -OwnerId $process.Id -Action resize -Width $size[0] -Height $size[1]) | ConvertFrom-Json
        Photo ("editor-" + $bounds.width) $bounds.width $bounds.height
    }
    & $probe -OwnerId $process.Id -Action resize -Width 498 -Height 538 | Out-Null
    Click 89 230
    Photo 'selected-command'
    Click 440 48
    Click 29 100
    $afterCancel = Await { Api '/api/overview' } 'No response after cancel.'
    if ($afterCancel.runs) { throw 'Previewing a command started a process.' }
    $original = $afterCancel.projects | Where-Object alias -EQ $fixtureAlias
    if ($original.command -ne 'start-fixture.cmd') { throw 'Cancel changed the saved command.' }
    Click 459 178
    $managed = Await {
        (Api '/api/overview').runs | Where-Object { $_.alias -eq $fixtureAlias -and $_.port }
    } 'The Start button did not produce a listening run.'
    Start-Sleep -Milliseconds 3000
    $report.open = Get-DesktopMemory
    if ($report.open.webView2Processes -ne 0) { throw 'The dashboard opened WebView2.' }
    Photo 'running'
    Click 52 515
    Start-Sleep -Milliseconds 750
    Photo 'review'
    Click 455 42
    Click 459 178
    Photo 'stop-project'
    Click 314 318
    if (!(Api '/api/overview').runs.id.Contains($managed.id)) { throw 'Cancel stopped the project.' }
    & $probe -OwnerId $process.Id -Action resize -Width 360 -Height 538 | Out-Null
    Photo 'compact-projects' 360 538
    & $probe -OwnerId $process.Id -Action resize -Width 498 -Height 538 | Out-Null
    Click 115 128
    Photo 'filtered'
    Click 43 128
    Click 112 180
    Photo 'overview'
    Click 258 164
    Photo 'tools'
    Click 417 148
    Start-Sleep -Milliseconds 600
    Photo 'diagnose'
    Click 417 223
    Start-Sleep -Milliseconds 900
    Photo 'http-check'
    Click 35 42
    Click 417 297
    Photo 'services'
    Click 35 42
    Click 417 370
    Start-Sleep -Milliseconds 600
    Photo 'requirements'
    Click 35 42
    Click 417 444
    Start-Sleep -Milliseconds 600
    Photo 'storage'
    Click 455 42
    Click 226 212
    Start-Sleep -Milliseconds 3000
    Photo 'stack'
    Click 135 212
    Photo 'repository'
    Click 290 212
    Start-Sleep -Milliseconds 1400
    Photo 'run-logs'
    $report.liveLogs = Get-DesktopMemory
    $report.liveLogsCpuPercentOfOneCore = ElapsedCpu 3
    $text = (Api ('/api/logs/' + $managed.id)).text
    if ($text -notmatch 'Ready and listening' -or $text -notmatch 'WARN Watch mode active') {
        throw 'Expected messages did not reach the real run log.'
    }
    Click 29 100
    Photo 'back-to-projects'
    Click 378 29
    $wide = (& $probe -OwnerId $process.Id -Action resize -Width 900 -Height 680) | ConvertFrom-Json
    Photo 'workspace' $wide.width $wide.height
    & $probe -OwnerId $process.Id -Action resize -Width 498 -Height 538 | Out-Null
    Click 465 169
    Click 396 208
    Photo 'grid'
    Click 465 169
    Click 396 208
    Click 235 74
    Start-Sleep -Milliseconds 600
    Photo 'tcp-ports'
    Click 330 74
    Start-Sleep -Milliseconds 600
    Photo 'processes'
    Click 148 74
    Start-Sleep -Milliseconds 1000
    Photo 'android'
    Click 446 74
    Start-Sleep -Milliseconds 600
    Photo 'activity'
    Click 466 29
    Start-Sleep -Milliseconds 600
    Photo 'settings'
    Click 389 217
    Photo 'integrations'
    Click 454 61
    $report.traySamplesMiB = @()
    for ($cycle = 0; $cycle -lt $TrayCycles; $cycle++) {
        $dashboard = [PortroveDesktopInput]::Dashboard($process.Id)
        if ($dashboard -eq [IntPtr]::Zero -or ![PortroveDesktopInput]::Close($dashboard)) { throw 'Could not close the Slint window to the tray.' }
        Await { !$process.HasExited -and [PortroveDesktopInput]::Dashboard($process.Id) -eq [IntPtr]::Zero } 'The Slint UI did not hide to the tray.' | Out-Null
        Start-Sleep -Milliseconds 1800
        $sample = Get-DesktopMemory
        if (!$cycle) { $report.tray = $sample }
        $report.traySamplesMiB += $sample.uiPrivatePlusSupervisorMiB
        if (!(Api '/api/overview').runs.id.Contains($managed.id)) { throw 'Closing to the tray stopped the active run.' }

        $second = Start-Process @launch
        if (!$second.WaitForExit(5000) -or $second.ExitCode -ne 0) { throw 'The second launch did not reopen the tray instance.' }
        Await { [PortroveDesktopInput]::Dashboard($process.Id) -ne [IntPtr]::Zero } 'Reopening did not show the original process.' | Out-Null
        Start-Sleep -Milliseconds 650
    }
    & $probe -OwnerId $process.Id -Action resize -Width 498 -Height 538 | Out-Null
    Click 466 29
    Click 402 148
    Photo 'confirm-quit'
    Click 405 319
    Await { $process.HasExited } 'Portrove did not quit after confirming.' | Out-Null
    Await { $supervisor.HasExited } 'The supervisor stayed active after quitting Portrove.' | Out-Null
    Await {
        !(Get-Process -Id $managed.pids -ErrorAction SilentlyContinue)
    } 'A process owned by the isolated run survived quitting.' | Out-Null
    $report.fixtureStopped = $true
    $report | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $output 'results.json') -Encoding utf8
    $report | ConvertTo-Json -Depth 6
} finally {
    if ($token -and $base -and $supervisor -and !$supervisor.HasExited) {
        try { Api '/api/shutdown' 'POST' | Out-Null } catch {}
    }
    foreach ($owned in @($picker, $second, $process, $supervisor)) {
        if ($owned -and !$owned.WaitForExit(2000)) {
            $owned.Kill()
            [void]$owned.WaitForExit(5000)
        }
    }
}
