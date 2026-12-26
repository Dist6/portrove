param(
    [ValidateSet(100,125,150,200)][int]$PreviewScale=100,
    [switch]$CheckPicker,
    [switch]$CheckFailure,
    [switch]$CheckMcp,
    [switch]$CheckUpdates,
    [switch]$CheckAlert,
    [switch]$SilentAlert,
    [switch]$FailureAlert,
    [switch]$FirstRun,
    [string]$OutputDirectory,
    [ValidateRange(1, 25)][int]$TrayCycles = 1,
    [string]$Binary = (Join-Path $PSScriptRoot '../target/release/portrove.exe')
)

$ErrorActionPreference = 'Stop'
$app = (Resolve-Path -LiteralPath $Binary).Path
$root = Split-Path -Parent $PSScriptRoot
$output = if ($OutputDirectory) { $OutputDirectory } else { Join-Path $root 'target/portrove-slint-desktop-check' }
$session = Join-Path $output ('session-' + [Guid]::NewGuid().ToString('N'))
$profile = Join-Path $session 'data'
$project = Join-Path $session 'project'
$probe = Join-Path $root 'tests/support/window-probe.ps1'
$memory = Join-Path $root 'tests/support/memory-probe.ps1'
$report = [ordered]@{}
$process = $second = $supervisor = $managed = $token = $base = $null
$fixtureAlias = 'slint-desktop-fixture'
$mcp = $null
$external = $null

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
$installed = New-Item -ItemType Directory -Path (Join-Path $project 'node_modules/react') -Force
[IO.File]::WriteAllText((Join-Path $installed.FullName 'package.json'), '{"name":"react","version":"19.2.0"}')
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
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd, int command);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hwnd, out Rect rect);
    [StructLayout(LayoutKind.Sequential)] struct Rect { public int left, top, right, bottom; }
    public static int Width(IntPtr hwnd) { GetClientRect(hwnd, out var rect); return rect.right; }
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr dc, uint flags);
    [DllImport("user32.dll")]
    static extern bool PostMessage(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumWindow callback, IntPtr data);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out int pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int length);
    delegate bool EnumWindow(IntPtr window, IntPtr data);
    public static bool SimulateAlertClick(int pid, bool silent, bool failure) {
        bool sent = false;
        EnumWindows((window, data) => {
            GetWindowThreadProcessId(window, out int owner);
            if (owner != pid) return true;
            var name = new StringBuilder(64);
            GetClassName(window, name, name.Capacity);
            if (!name.ToString().StartsWith("Portrove.Native.")) return true;
            // Only the isolated app's own notification receiver. NIN_BALLOONUSERCLICK = WM_USER + 5.
            sent = PostMessage(window, (silent ? 0x8009u : 0x800au) + (failure ? 2u : 0u), new IntPtr(1), new IntPtr(0x405));
            return false;
        }, IntPtr.Zero);
        return sent;
    }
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
    public static void TypeB(IntPtr window) {
        PostMessage(window, 0x0100, new IntPtr(0x42), new IntPtr(0x00300001));
        PostMessage(window, 0x0101, new IntPtr(0x42), new IntPtr(unchecked((int)0xc0300001)));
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

function Api([string]$Route, [string]$Method = 'GET', [hashtable]$Data) {
    $options = @{}
    if ($Data) {
        $options.Body = ConvertTo-Json -InputObject $Data -Depth 6 -Compress
        $options.ContentType = 'application/json'
    }
    Invoke-RestMethod @options -DisableKeepAlive -Method $Method -Uri ($base + $Route) -Headers @{ Authorization = 'Bearer ' + $token } -TimeoutSec 4
}

function Test-GroupedImport {
    $workspace = Join-Path $session 'Hotel demo'
    New-Item -ItemType Directory -Path "$workspace/frontend", "$workspace/backend" -Force | Out-Null
    [IO.File]::WriteAllText("$workspace/frontend/package.json", '{"scripts":{"dev":"vite"},"dependencies":{"react":"18"}}')
    [IO.File]::WriteAllText("$workspace/backend/package.json", '{"scripts":{"dev":"node dev.js","start":"node server.js"}}')
    $plan = Api '/api/projects/plan' POST @{path=$workspace}
    if ($plan.folders.Count -ne 3 -or $plan.folders[2].commands.Count -ne 2) { throw 'Missing service options.' }
    $selection = @{path=$workspace; choices=@{frontend='npm run dev -- --port %PORT%'; backend='npm run unknown'}}
    try {
        Api '/api/projects/import' POST $selection
        throw 'Unexpected command accepted.'
    } catch [Microsoft.PowerShell.Commands.HttpResponseException] {
        if ($_.Exception.Response.StatusCode.value__ -ne 400) { throw }
    }
    if ((Api '/api/overview').projects.Count -ne 1) { throw 'A rejected import left records.' }
    $selection.choices.backend = 'npm run start'
    Click 268 29
    Click 380 75
    Start-Sleep -Milliseconds 1200
    $picker = Find-Picker
    Await { [PortroveDesktopInput]::SelectFolder($picker.Id, $workspace) } 'Could not select the workspace.' | Out-Null
    if (!$picker.WaitForExit(5000)) { throw 'The workspace picker remained open.' }
    Start-Sleep -Milliseconds 700
    Click 408 394
    Photo 'group-review'
    Click 278 469
    $main = Await { (Api '/api/overview').projects | Where-Object path -EQ $workspace } 'The workspace was not saved.'
    Start-Sleep -Milliseconds 600
    Photo 'group-overview'
    Click 339 83
    Photo 'group-services'
    $again = Api '/api/projects/import' POST $selection
    $overview = Api '/api/overview'
    $children = @($overview.projects | Where-Object parent -EQ $main.alias)
    if ($again.added -or $children.Count -ne 2 -or $overview.runs -or
        $main.services.Count -ne 2 -or $children[1].command -ne 'npm run start') {
        throw 'Service grouping, selection or duplicate detection failed.'
    }
}

function Capture-Layouts([string]$Name) {
    foreach ($size in @(@(460,510), @(900,720), @(498,538))) {
        $bounds = (& $probe -OwnerId $process.Id -Action resize -Width $size[0] -Height $size[1]) | ConvertFrom-Json
        if ($bounds.width -ne $size[0] -or $bounds.height -ne $size[1]) { throw "Unexpected viewport for $Name." }
        Start-Sleep -Milliseconds 350
        if ($bounds.width -ne 498) { Photo ("$Name-" + $bounds.width) $bounds.width $bounds.height }
    }
}

# Compare the landscape above the page titles, excluding the window buttons.
function Assert-StableBanner([string]$Prefix) {
    $reference = [Drawing.Bitmap]::new((Join-Path $output "${Prefix}projects.png"))
    try {
        foreach ($section in 'ports','processes','android','activity') {
            $screen = [Drawing.Bitmap]::new((Join-Path $output "$Prefix$section.png"))
            try {
                for ($x = 152; $x -lt 312; $x += 2) {
                    for ($y = 1; $y -lt 57; $y += 2) {
                        if ($reference.GetPixel($x,$y).ToArgb() -ne $screen.GetPixel($x,$y).ToArgb()) {
                            throw "Banner changed in $Prefix$section at $x, $y."
                        }
                    }
                }
            } finally { $screen.Dispose() }
        }
    } finally { $reference.Dispose() }
}

function Test-AddAndStart {
    $folder = Join-Path $session 'Booking demo'
    New-Item -ItemType Directory -Path $folder | Out-Null
    [IO.File]::WriteAllText("$folder/package.json", '{"scripts":{"dev":"node server.cjs"}}')
    [IO.File]::WriteAllText("$folder/server.cjs", "require('node:http').createServer((q,r)=>r.end('Booking ready')).listen(Number(process.env.PORT),'127.0.0.1')")
    Click 455 42
    Click 268 29
    Click 380 75
    $chooser = Find-Picker
    try {
        Await { [PortroveDesktopInput]::SelectFolder($chooser.Id, $folder) } 'Could not choose the runnable app.' | Out-Null
        if (!$chooser.WaitForExit(5000)) { throw 'Picker remained open.' }
    } finally {
        if (!$chooser.HasExited) { $chooser.Kill() }
    }
    Start-Sleep -Milliseconds 800
    Photo 'add-start-review'
    if ((Api '/api/overview').runs) { throw 'The review launched a command.' }
    Click 400 358
    $run = Await { (Api '/api/overview').runs | Where-Object url } 'Add & start did not start a server.'
    if (@($run).Count -ne 1 -or (Invoke-RestMethod -NoProxy -Uri "http://127.0.0.1:$($run.port)" -TimeoutSec 4) -ne 'Booking ready') {
        throw 'Unexpected server after Add & start.'
    }
    Start-Sleep -Milliseconds 3400
    Photo 'add-start-running'
    Click 268 29
    Start-Sleep -Milliseconds 450
    Photo 'first-projects'
    Click 309 75
    Photo 'project-sort'
    Click 110 310
    Click 461 75
    Photo 'add-options'
    Click 110 310
    Click 270 75
    Photo 'search-open'
    [PortroveDesktopInput]::TypeB([PortroveDesktopInput]::Dashboard($process.Id))
    Start-Sleep -Milliseconds 450
    Photo 'search-typed'
    Click 270 75
    Capture-Layouts 'projects'
    Api '/api/runs/schedule' POST @{id=$run.id; minutes=2} | Out-Null
    if ((Api '/api/expiring') -notcontains $run.id) { throw 'Temporary run missing from alert list.' }
    Click 249 510
    Start-Sleep -Milliseconds 1000
    Photo 'temporary-review'
    Click 340 220
    Await { (Api '/api/overview').runs | Where-Object { $_.id -eq $run.id -and !$_.temporary } } 'Keep did not cancel the temporary timer.' | Out-Null
    if ((Api '/api/expiring') -contains $run.id) { throw 'Kept run still in alert list.' }
    foreach ($tab in @(@(149,'ports'), @(249,'processes'), @(343,'android'), @(441,'activity'), @(53,'projects'))) {
        Click $tab[0] 510
        Start-Sleep -Milliseconds 850
        Photo ("compact-" + $tab[1])
        if ($tab[1] -ne 'projects') {
            Capture-Layouts $tab[1]
        }
    }
    Assert-StableBanner 'compact-'
    Click 338 29
    Photo 'settings'
    Click 435 140
    Photo 'light-settings'
    Click 361 140
    Click 48 209
    Photo 'monitoring'
    Click 48 272
    Photo 'connections'
    Capture-Layouts 'connections'
    Click 343 150
    Photo 'other-client'
    Click 157 150
    Click 242 315
    Photo 'config'
    Click 48 335
    Photo 'help'
    Click 338 29
    Api '/api/runs/stop' POST @{id=$run.id} | Out-Null
    Await { !(Get-Process -Id $run.pids -ErrorAction SilentlyContinue) } 'The imported server left a child running.' | Out-Null
    Click 441 510
    Start-Sleep -Milliseconds 900
    Photo 'activity-stopped'
    Capture-Layouts 'history'
    $handle = [PortroveDesktopInput]::Dashboard($process.Id)
    Click 403 28
    Await { [PortroveDesktopInput]::IsIconic($handle) } 'Minimize did not work.' | Out-Null
    [void][PortroveDesktopInput]::ShowWindow($handle,9)
    Start-Sleep -Milliseconds 450
    Click 441 28
    Await { [PortroveDesktopInput]::IsZoomed($handle) } 'Maximize did not work.' | Out-Null
    Click ([PortroveDesktopInput]::Width($handle) - 57) 28
    Await { ![PortroveDesktopInput]::IsZoomed($handle) } 'Restore did not work.' | Out-Null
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
    if ($PreviewScale -ne 100) {
        $scale = $PreviewScale / 100.0
        $launch.Environment = @{ SLINT_SCALE_FACTOR = $scale.ToString([Globalization.CultureInfo]::InvariantCulture) }
    }
    if ($CheckMcp) {
        $codexHome = (New-Item -ItemType Directory -Path (Join-Path $session 'codex-home')).FullName
        $launch.Environment = @{ CODEX_HOME = $codexHome }
    }
    if ($FirstRun) {
        $external = Start-Process -FilePath $node -ArgumentList ('"{0}"' -f (Join-Path $project 'fixture-desktop.cjs')) -PassThru -WindowStyle Hidden -Environment @{ PORT = '0' }
    }
    if ($FailureAlert) { $CheckAlert = $true }
    if ($SilentAlert) {
        $CheckAlert = $true
        Set-Content -LiteralPath "$profile/slint-workspace.json" -Value '{"alert_sound":false}'
    }
    if ($CheckAlert) { $launch.Environment = @{ PORTROVE_TRACE_ALERTS = "1" } }
    $process = Start-Process @launch -RedirectStandardError (Join-Path $session 'window.stderr.txt')
    Await { [PortroveDesktopInput]::Dashboard($process.Id) -ne [IntPtr]::Zero } 'Slint did not open a dashboard window.' | Out-Null
    Photo 'startup'
    Start-Sleep -Milliseconds 215
    Photo 'startup-progress'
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
    if ($PreviewScale -ne 100) {
        & $probe -OwnerId $process.Id -Action show
        $bounds = (& $probe -OwnerId $process.Id -Action resize -Width (464*$scale) -Height (510*$scale)) | ConvertFrom-Json
        Start-Sleep -Seconds 2
        foreach ($page in @(@(50,'projects'),@(149,'ports'),@(249,'processes'),@(343,'android'),@(441,'activity'))) {
            Click ($page[0]*$scale*464/498) (492*$scale)
            Start-Sleep -Milliseconds 750
            Photo ("scale-" + $PreviewScale + "-" + $page[1]) $bounds.width $bounds.height
        }
        return
    }
    $viewport = (& $probe -OwnerId $process.Id -Action resize -Width 498 -Height 538) | ConvertFrom-Json
    if ($viewport.width -ne 498 -or $viewport.height -ne 538) { throw 'Unexpected desktop viewport.' }
    & $probe -OwnerId $process.Id -Action show
    Start-Sleep -Milliseconds 2000
    $report.initial = Get-DesktopMemory
    if ($CheckAlert) {
        $window = [PortroveDesktopInput]::Dashboard($process.Id)
        if (![PortroveDesktopInput]::Close($window)) { throw 'Cannot hide window.' }
        Await { [PortroveDesktopInput]::Dashboard($process.Id) -eq [IntPtr]::Zero } 'Window did not hide.' | Out-Null
        if ($FailureAlert) {
            Set-Content -LiteralPath "$project/start-fixture.cmd" -Value '@exit /b 1'
        }
        $run = Api '/api/runs' POST @{alias=$fixtureAlias}
        if (!$FailureAlert) {
            Api '/api/runs/schedule' POST @{id=$run.id; minutes=2} | Out-Null
            if ((Api '/api/expiring') -notcontains $run.id) { throw 'Timer was not armed.' }
        }
        $trace = Join-Path $session 'window.stderr.txt'
        Await { Select-String -LiteralPath $trace -Pattern 'Portrove alert submitted' -Quiet } 'Windows did not accept the alert.' 45 | Out-Null
        Await { Select-String -LiteralPath $trace -Pattern 'Portrove alert shown' -Quiet } 'Windows accepted the alert but did not confirm display.' 15 | Out-Null
        'Windows confirmed the tray notification through NIN_BALLOONSHOW.'
        Start-Sleep -Milliseconds 750
        if (![PortroveDesktopInput]::SimulateAlertClick($process.Id, $SilentAlert.IsPresent, $FailureAlert.IsPresent)) { throw 'Missing notification receiver.' }
        Await { [PortroveDesktopInput]::Dashboard($process.Id) -ne [IntPtr]::Zero } 'Click did not reopen Portrove.' | Out-Null
        Start-Sleep -Seconds 2
        Photo 'notification-click'
        $plays = @(Select-String -LiteralPath $trace -Pattern 'Portrove alert playing').Count
        if ($plays -ne [int](!$SilentAlert)) { throw "Unexpected number of sounds: $plays" }
        $cue = if ($FailureAlert) { 'Drop' } else { 'Ripple' }
        if ($plays -and !(Select-String -LiteralPath $trace -Pattern "playing $cue" -Quiet)) { throw 'Wrong cue' }
        "$cue playback count $plays"
        return
    }
    if ($CheckMcp) {
        Click 338 29
        Click 48 272
        Photo 'mcp-offline'
        Click 410 217
        Await { (Get-Content -Raw (Join-Path $codexHome 'config.toml')) -match 'mcp_servers.portrove' } 'Isolated Codex setup failed.'
        Click 330 218
        Start-Sleep -Milliseconds 2000
        Photo 'mcp-registered'
        $info = [Diagnostics.ProcessStartInfo]::new($app, ('mcp --data-dir "' + $profile + '" --port 0'))
        $info.UseShellExecute = $false
        $info.RedirectStandardInput = $true
        $info.RedirectStandardOutput = $true
        $info.CreateNoWindow = $true
        $mcp = [Diagnostics.Process]::Start($info)
        $mcp.StandardInput.WriteLine('{"jsonrpc":"2.0","method":"initialize","id":1,"params":{"clientInfo":{"name":"Test client","version":"1"}}}')
        if (!$mcp.StandardOutput.ReadLineAsync().Wait(5000)) {throw 'MCP initialization failed'}
        $mcp.StandardInput.WriteLine('{"jsonrpc":"2.0","method":"notifications/initialized"}')
        Start-Sleep -Seconds 3
        Photo 'mcp-online'
        $mcp.StandardInput.Close()
        if (!$mcp.WaitForExit(5000)) {throw 'MCP did not close'}
        Start-Sleep -Seconds 3
        Photo 'mcp-closed'
        Click 410 217
        Photo 'mcp-remove'
        Click 405 319
        Await { (Test-Path (Join-Path $codexHome 'config.toml')) -and !((Get-Content -Raw (Join-Path $codexHome 'config.toml')) -match 'mcp_servers.portrove') } 'Could not remove isolated MCP registration.' | Out-Null
        Photo 'mcp-removed'
        return
    }
    if ($CheckFailure) {
        $previous = Api '/api/runs' POST @{alias=$fixtureAlias}
        Await { (Api '/api/overview').runs | Where-Object { $_.id -eq $previous.id -and $_.port } } 'History fixture did not start.' | Out-Null
        Api '/api/runs/stop' POST @{id=$previous.id} | Out-Null
        [IO.File]::WriteAllText((Join-Path $project 'start-fixture.cmd'), "@echo Missing script: dev 1>&2`r`n@exit /b 1")
        Start-Sleep -Seconds 3
        Click 435 197
        Await {
            (Api '/api/overview').last_runs | Where-Object { $_.alias -eq $fixtureAlias -and $_.outcome -eq 'Failed' }
        } 'The failed run was not recorded.' | Out-Null
        Start-Sleep -Milliseconds 2800
        Click 441 510
        Start-Sleep -Milliseconds 800
        Photo 'activity-mixed'
        Capture-Layouts 'activity-mixed'
        Click 53 510
        Click 112 165
        Photo 'failed-run'
        Click 85 234
        Start-Sleep -Milliseconds 1000
        Photo 'failed-diagnosis'
        Click 411 148
        Start-Sleep -Milliseconds 700
        Photo 'failed-edit'
        if ((Get-FileHash (Join-Path $output 'failed-diagnosis.png')).Hash -eq (Get-FileHash (Join-Path $output 'failed-edit.png')).Hash) {
            throw 'The suggested recovery did not open.'
        }
        return
    }
    if ($FirstRun) {
        $candidate = Await { (Api '/api/review').external | Where-Object pid -EQ $external.Id } 'External server was not detected.'
        if ($candidate.folder -or (Api '/api/overview').projects) { throw 'Unexpected automatic import or folder inspection.' }
        Photo 'first-run'
        Click 320 370
        $match = Await { (Api '/api/discover').external | Where-Object pid -EQ $external.Id } 'Missing server in discovery.'
        if ($match.folder -ne $project) { throw 'Wrong folder for the external server.' }
        Start-Sleep -Milliseconds 800
        Photo 'first-folders'
        Click 460 42
    } else { Photo 'projects' }
    if ($CheckPicker -or $FirstRun -or $CheckUpdates) {
        $folder = Join-Path $session 'Quick import'
        New-Item -ItemType Directory -Path $folder | Out-Null
        [IO.File]::WriteAllText((Join-Path $folder 'package.json'), '{"scripts":{"dev":"vite"},"dependencies":{"react":"18.0.0"}}')
        [IO.Directory]::CreateDirectory("$folder/node_modules/react") | Out-Null
        [IO.File]::WriteAllText("$folder/node_modules/react/package.json", '{"name":"react","version":"18.0.0"}')
        if ($FirstRun) { Click 249 326 } else { Click 380 75 }
        Start-Sleep -Milliseconds 1200
        $picker = Find-Picker
        if ($FirstRun) {
            $dialog = Await { [PortroveDesktopInput]::Dashboard($picker.Id, 'Select project folder').ToInt64() } 'The picker dialog is missing.'
            if (![PortroveDesktopInput]::Close([IntPtr]$dialog) -or !$picker.WaitForExit(5000)) { throw 'Cancel left the picker running.' }
            Start-Sleep -Milliseconds 500
            if ((Api '/api/overview').projects) { throw 'Cancel imported a project.' }
            Click 249 326
            Start-Sleep -Milliseconds 1200
            $picker = Find-Picker
        }
        $report.pickerPrivateMiB = [math]::Round($picker.PrivateMemorySize64 / 1MB, 2)
        Await { [PortroveDesktopInput]::SelectFolder($picker.Id, $folder) } 'Could not select a project folder.' | Out-Null
        if (!$picker.WaitForExit(5000)) { throw 'The picker remained open after selection.' }
        Start-Sleep -Milliseconds 650
        Photo 'import-review'
        if ((Api '/api/overview').projects | Where-Object path -EQ $folder) { throw 'Review saved a project too early.' }
        Click 278 395
        $imported = Await { (Api '/api/overview').projects | Where-Object path -EQ $folder } 'The folder was not imported.'
        if ($imported.command -ne 'npm run dev -- --port %PORT%' -or (Api '/api/overview').runs) { throw 'Unexpected command or automatic launch.' }
        Start-Sleep -Milliseconds 550
        Photo 'imported'
        Click 249 141
        Photo 'technologies'
        Click 355 201
        Photo 'imported-versions'
        if ($CheckUpdates) {
            Click 395 270
            Start-Sleep -Seconds 7
            Photo 'imported-checked-versions'
        }
        Click 440 139
        Photo 'tools-tab'
        Click 54 141
        if ($FirstRun) {
            Click 455 83
            Click 365 125
            Start-Sleep -Milliseconds 750
            Photo 'setup'
            Click 110 190
            Photo 'setup-icon'
            Click 110 190
            Click 110 377
            Photo 'setup-port'
            Click 110 390
            Click 110 436
            Start-Sleep -Milliseconds 700
            Photo 'setup-android'
            Click 292 489
            Click 455 83
            Click 365 125
            Start-Sleep -Milliseconds 750
            Photo 'setup-reopened'
            if ((Get-FileHash (Join-Path $output 'setup.png')).Hash -ne (Get-FileHash (Join-Path $output 'setup-reopened.png')).Hash) {
                throw 'Project settings changed after cancel and reopen.'
            }
            Click 438 48
            Test-GroupedImport
            Test-AddAndStart
            Click 478 28
            Await { [PortroveDesktopInput]::Dashboard($process.Id) -eq [IntPtr]::Zero } 'Close did not hide the dashboard.' | Out-Null
            Api '/api/shutdown' 'POST' | Out-Null
            if (!$supervisor.WaitForExit(5000) -or $external.HasExited) { throw 'External server lifetime changed.' }
            Write-Output 'Cancel, add only, grouped import and add & start passed. External server preserved.'
            return
        }
        Click 268 29
        $report.picker = $true
    }
    Click 112 165
    # Compare the project header only. Stack detection can finish while Settings is open.
    Photo 'before-settings' 498 222
    Click 338 29
    Click 338 29
    Photo 'after-settings' 498 222
    if ((Get-FileHash (Join-Path $output 'before-settings.png')).Hash -ne (Get-FileHash (Join-Path $output 'after-settings.png')).Hash) {
        throw 'Settings did not return to the project detail.'
    }
    Click 455 83
    Photo 'project-menu'
    Click 175 330
    Photo 'dismissed-menu'
    if ((Get-FileHash (Join-Path $output 'project-menu.png')).Hash -eq (Get-FileHash (Join-Path $output 'dismissed-menu.png')).Hash) {
        throw 'The project menu did not change after clicking outside.'
    }
    Click 455 83
    Click 366 125
    Start-Sleep -Milliseconds 1000
    Photo 'detected-command'
    foreach ($size in @(@(460,510), @(900,720))) {
        $bounds = (& $probe -OwnerId $process.Id -Action resize -Width $size[0] -Height $size[1]) | ConvertFrom-Json
        Photo ("editor-" + $bounds.width) $bounds.width $bounds.height
    }
    & $probe -OwnerId $process.Id -Action resize -Width 498 -Height 538 | Out-Null
    Click 89 286
    Photo 'selected-command'
    Click 440 48
    Click 401 204
    Start-Sleep -Milliseconds 850
    [IO.File]::WriteAllBytes((Join-Path $project 'size.bin'), [byte[]]::new(4096))
    Click 401 204
    Start-Sleep -Milliseconds 850
    Photo 'project-size'
    $history = (Get-Content -Raw (Join-Path $profile 'slint-workspace.json') | ConvertFrom-Json -AsHashtable).disk_history[$project]
    if ($history.Count -ne 2 -or ($history[1][1] - $history[0][1]) -ne 4096) {throw 'Size history did not record growth.'}
    Click 268 29
    $afterCancel = Await { Api '/api/overview' } 'No response after cancel.'
    if ($afterCancel.runs) { throw 'Previewing a command started a process.' }
    $original = $afterCancel.projects | Where-Object alias -EQ $fixtureAlias
    if ($original.command -ne 'start-fixture.cmd') { throw 'Cancel changed the saved command.' }
    Click 435 197
    $managed = Await {
        (Api '/api/overview').runs | Where-Object { $_.alias -eq $fixtureAlias -and $_.port }
    } 'The Start button did not produce a listening run.'
    Start-Sleep -Milliseconds 3000
    $report.open = Get-DesktopMemory
    if ($report.open.webView2Processes -ne 0) { throw 'The dashboard opened WebView2.' }
    Photo 'running'
    Click 248 510
    Click 395 80
    Start-Sleep -Milliseconds 750
    Photo 'find-apps'
    Click 455 42
    Click 53 510
    Click 435 197
    Photo 'stop-project'
    Click 314 318
    if (!(Api '/api/overview').runs.id.Contains($managed.id)) { throw 'Cancel stopped the project.' }
    & $probe -OwnerId $process.Id -Action resize -Width 460 -Height 538 | Out-Null
    Photo 'compact-projects' 460 538
    & $probe -OwnerId $process.Id -Action resize -Width 498 -Height 538 | Out-Null
    Click 160 135
    Photo 'filtered'
    Click 43 135
    Click 112 165
    Photo 'overview'
    Click 340 141
    Click 163 195
    Start-Sleep -Milliseconds 600
    Photo 'diagnose'
    Click 417 223
    Start-Sleep -Milliseconds 900
    Photo 'http-check'
    Click 35 42
    Click 440 141
    Photo 'project-setup'
    Click 417 247
    Photo 'services'
    Click 35 42
    Click 249 141
    Click 210 250
    Start-Sleep -Milliseconds 650
    Photo 'requirements'
    Click 35 42
    Click 440 141
    Click 417 299
    Start-Sleep -Milliseconds 600
    Photo 'storage'
    Click 455 42
    Click 249 141
    Start-Sleep -Milliseconds 3000
    Photo 'stack'
    Click 355 201
    Photo 'versions'
    if ($CheckUpdates) {
        Click 395 270
        Start-Sleep -Seconds 7
        Photo 'checked-versions'
    }
    Click 159 141
    Photo 'repository'
    Click 340 141
    Start-Sleep -Milliseconds 1400
    Photo 'run-logs'
    Click 338 29
    Click 437 140
    Click 338 29
    Start-Sleep -Milliseconds 1550
    Photo 'day-logs'
    Click 338 29
    Click 360 140
    Click 338 29
    $report.liveLogs = Get-DesktopMemory
    $report.liveLogsCpuPercentOfOneCore = ElapsedCpu 3
    $text = (Api ('/api/logs/' + $managed.id)).text
    if ($text -notmatch 'Ready and listening' -or $text -notmatch 'WARN Watch mode active') {
        throw 'Expected messages did not reach the real run log.'
    }
    Click 268 29
    Photo 'back-to-projects'
    $wide = (& $probe -OwnerId $process.Id -Action resize -Width 900 -Height 680) | ConvertFrom-Json
    Photo 'wide' $wide.width $wide.height
    Click 633 75
    Photo 'grid' $wide.width $wide.height
    Click 633 75
    & $probe -OwnerId $process.Id -Action resize -Width 498 -Height 538 | Out-Null
    Click 149 510
    Start-Sleep -Milliseconds 600
    Photo 'tcp-ports'
    Click 249 510
    Start-Sleep -Milliseconds 600
    Photo 'processes'
    Click 343 510
    Start-Sleep -Milliseconds 1000
    Photo 'android'
    Click 441 510
    Start-Sleep -Milliseconds 600
    Photo 'activity'
    Click 338 29
    Start-Sleep -Milliseconds 600
    Photo 'settings'
    Click 299 140
    if (!(Get-Content -Raw (Join-Path $profile 'slint-workspace.json') | ConvertFrom-Json).system_theme) { throw 'Windows theme was not saved.' }
    Click 437 140
    Photo 'light-settings'
    $preferences = Join-Path $profile 'slint-workspace.json'
    if (!(Get-Content -Raw $preferences | ConvertFrom-Json).light_theme) { throw 'Light theme was not saved.' }
    Click 338 29
    Photo 'light-activity'
    foreach ($section in @(@(50,'projects'),@(149,'ports'),@(249,'processes'),@(343,'android'),@(441,'activity'))) {
        Click $section[0] 510
        Start-Sleep -Milliseconds 500
        Photo ("day-" + $section[1])
    }
    Assert-StableBanner 'day-'
    Click 338 29
    Click 360 140
    if ((Get-Content -Raw $preferences | ConvertFrom-Json).light_theme) { throw 'Dark theme was not saved.' }
    Click 48 272
    Photo 'integrations'
    Click 242 315
    Photo 'manual-setup'
    Click 338 29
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
    Click 338 29
    Click 460 279
    if (![PortroveDesktopInput]::Close([PortroveDesktopInput]::Dashboard($process.Id))) { throw 'Could not request quit.' }
    Start-Sleep -Milliseconds 400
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
    foreach ($owned in @($external, $mcp, $picker, $second, $process, $supervisor)) {
        if ($owned -and !$owned.WaitForExit(2000)) {
            $owned.Kill()
            [void]$owned.WaitForExit(5000)
        }
    }
}
