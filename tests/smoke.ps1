param(
    [string]$Binary = (Join-Path $PSScriptRoot '../target/release/portrove.exe'),
    [switch]$CheckExpiry,
    [switch]$MockAndroid
)

$ErrorActionPreference = 'Stop'
$binaryPath = (Resolve-Path -LiteralPath $Binary).Path
$nodePath = (Get-Command node.exe).Source
$scratch = Join-Path (Split-Path $binaryPath -Parent) ('smoke-' + [guid]::NewGuid().ToString('N'))
$data = Join-Path $scratch 'data'
$repo = Join-Path $scratch 'repo with spaces'
$linked = Join-Path $scratch 'linked worktree'
$manualPath = Join-Path $scratch 'target/release/external'
$diagnostics = Join-Path $scratch 'diagnostics'
New-Item -ItemType Directory -Path $repo, $manualPath, $diagnostics | Out-Null

function Write-Fixture($Path, $Content) {
    [IO.File]::WriteAllText($Path, $Content, [Text.UTF8Encoding]::new($false))
}

function Assert-That($Condition, $Message) {
    if (-not $Condition) { throw $Message }
}

function Wait-For($Check, $Message, $Seconds = 8) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        try {
            $value = & $Check
            if ($value) { return $value }
        } catch {}
        Start-Sleep -Milliseconds 200
    } while ($timer.Elapsed.TotalSeconds -lt $Seconds)
    throw $Message
}

function Send-Api($Route, $Method = 'GET', $Body = $null) {
    $arguments = @('-fsS', '--noproxy', '*', '--max-time', '8', '-X', $Method,
        '-H', ('Authorization: Bearer ' + $endpoint.token), ($base + $Route))
    if ($Method -eq 'GET' -or $Route -in @('/api/project-preview','/api/project-icon')) { $arguments += @('--retry', '2', '--retry-all-errors', '--retry-delay', '1') }
    if ($null -ne $Body) {
        $arguments += @('-H', 'Content-Type: application/json', '--data-binary', '@-')
        $reply = ConvertTo-Json -InputObject $Body -Depth 10 -Compress | & curl.exe @arguments
    } else {
        $reply = & curl.exe @arguments
    }
    Assert-That ($LASTEXITCODE -eq 0) "HTTP request failed for $Method $Route"
    ConvertFrom-Json -InputObject ($reply -join "`n")
}

function New-Mcp {
    $info = [Diagnostics.ProcessStartInfo]::new()
    $info.FileName = $binaryPath
    $info.Arguments = 'mcp --data-dir "' + $data + '"'
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    [Diagnostics.Process]::Start($info)
}

function Send-Mcp($Process, $Method, $Params = @{}) {
    $message = @{ jsonrpc = '2.0'; id = 1; method = $Method; params = $Params }
    $Process.StandardInput.WriteLine((ConvertTo-Json -InputObject $message -Depth 10 -Compress))
    $Process.StandardInput.Flush()
    $line = $Process.StandardOutput.ReadLineAsync()
    if (-not $line.Wait(8000)) { throw "MCP timed out on $Method" }
    if (-not $line.Result) { throw "MCP disconnected on $Method" }
    (ConvertFrom-Json -InputObject $line.Result).result
}

function Call-Mcp($Process, $Name, $Arguments = @{}) {
    $reply = Send-Mcp $Process 'tools/call' @{ name = $Name; arguments = $Arguments }
    if ($reply.isError) { throw $reply.content[0].text }
    ConvertFrom-Json -InputObject $reply.content[0].text
}

$fixture = @'
const http = require("node:http");
const fs = require("node:fs");
const { spawn } = require("node:child_process");
if (process.env.PORTROVE_RUN_ID) {
  const child = spawn(process.execPath, ["-e", "setInterval(()=>{},1000)"], { stdio: "ignore" });
  fs.writeFileSync("worker.txt", String(child.pid));
}
const server = http.createServer((_req, res) => {
  res.setHeader("Content-Type", "text/plain; charset=utf-8");
  res.end("Portrove smoke");
});
console.log("Starting fixture");
console.log("[INFO] Checking local port");
server.listen(process.argv.includes("alternate") ? 0 : Number(process.env.PORT || 0), "127.0.0.1", () => {
  fs.writeFileSync("port.txt", String(server.address().port));
  console.log("fixture ready");
});
'@

Write-Fixture (Join-Path $repo 'fixture.cjs') $fixture
Write-Fixture (Join-Path $manualPath 'fixture.cjs') $fixture
Write-Fixture (Join-Path $manualPath 'package.json') '{"name":"outside"}'
Write-Fixture (Join-Path $diagnostics 'fixture.cjs') $fixture
Write-Fixture (Join-Path $diagnostics 'fail.cjs') 'console.error("\x1b[31mError: missing configuration\x1b[0m"); process.exit(23);'
Write-Fixture (Join-Path $diagnostics 'worker.cjs') 'setInterval(() => {}, 1000);'
Write-Fixture (Join-Path $repo 'package.json') '{"name":"portrove-test","version":"1.2.3","engines":{"node":">=20"},"scripts":{"dev":"vite"},"dependencies":{"react":"catalog:ui","express":"npm:express@^5"},"devDependencies":{"vite":"^7"}}'
Write-Fixture (Join-Path $repo 'compose.yaml') (@('services:', '  db:', '    image: postgres:17') -join [Environment]::NewLine)
Write-Fixture (Join-Path $repo 'pnpm-workspace.yaml') (@('catalogs:', '  ui:', '    react: "^19.2"') -join [Environment]::NewLine)
Write-Fixture (Join-Path $repo '.nvmrc') '22.16.0'
New-Item -ItemType Directory -Path (Join-Path $repo 'apps/api'),(Join-Path $repo 'public'),(Join-Path $repo 'apps/rust-api') | Out-Null
Write-Fixture (Join-Path $repo 'public/logo.svg') '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect x="3" y="3" width="26" height="26" rx="5" fill="#55adff"/><path d="M9 16h14M16 9v14" stroke="#142233" stroke-width="3"/></svg>'
Write-Fixture (Join-Path $repo 'apps/api/pyproject.toml') (@('[project]', 'requires-python = ">=3.11"', 'dependencies = ["fastapi>=0.115"]') -join [Environment]::NewLine)
Write-Fixture (Join-Path $repo 'apps/api/wrangler.jsonc') (@('// test worker', '{"env":{"dev":{"d1_databases":[{"binding":"DB"}],}},}') -join [Environment]::NewLine)
Write-Fixture (Join-Path $repo 'Cargo.toml') (@('[workspace]', 'members = ["apps/rust-api"]', '[workspace.dependencies]', 'api-framework = { package = "axum", version = "0.8.4" }') -join [Environment]::NewLine)
Write-Fixture (Join-Path $repo 'apps/rust-api/Cargo.toml') (@('[package]', 'name = "test-api"', 'version = "0.1.0"', '[dependencies]', 'api-framework.workspace = true') -join [Environment]::NewLine)

& git init -q -b main $repo
Assert-That ($LASTEXITCODE -eq 0) 'Could not create test repository'
& git -C $repo add fixture.cjs package.json compose.yaml pnpm-workspace.yaml .nvmrc Cargo.toml apps public
& git -C $repo -c user.name=Portrove -c user.email=portrove@example.invalid commit -qm 'First local commit'
Assert-That ($LASTEXITCODE -eq 0) 'Could not create first test commit'
& git -C $repo -c user.name=Portrove -c user.email=portrove@example.invalid commit -qm 'Second local commit' --allow-empty
Assert-That ($LASTEXITCODE -eq 0) 'Could not create second test commit'
& git -C $repo tag v1.2.3
& git -C $repo worktree add -q -b test-linked $linked
Assert-That ($LASTEXITCODE -eq 0) 'Could not create linked test worktree'

# Resolve Node explicitly even when cmd.exe starts with a different PATH.
foreach ($folder in @($repo, $linked, $diagnostics)) {
    Write-Fixture (Join-Path $folder 'run-node.cmd') ('@"{0}" %*' -f $nodePath)
}

$savedPort = $env:PORT
$savedSdk = $env:ANDROID_SDK_ROOT
$supervisor = $manual = $mcpA = $mcpB = $null
try {
    Remove-Item Env:PORT -ErrorAction SilentlyContinue
    if ($MockAndroid) {
        $env:ANDROID_SDK_ROOT = Join-Path $scratch 'mock-sdk'
        $emulatorDir = Join-Path $env:ANDROID_SDK_ROOT 'emulator'
        New-Item -ItemType Directory -Path $emulatorDir | Out-Null
        $mockSource = Join-Path $scratch 'emulator.rs'
        Write-Fixture $mockSource @'
use std::{env, net::TcpListener, thread, time::Duration};

fn main() {
    let args: Vec<_> = env::args().collect();
    if args.iter().any(|arg| arg == "-list-avds") {
        println!("Portrove_Test");
        return;
    }
    let port: u16 = args[args.iter().position(|arg| arg == "-port").unwrap() + 1].parse().unwrap();
    let _console = TcpListener::bind(("127.0.0.1", port)).unwrap();
    let _adb = TcpListener::bind(("127.0.0.1", port + 1)).unwrap();
    loop {
        thread::sleep(Duration::from_secs(1));
    }
}
'@
        & rustc $mockSource -o (Join-Path $emulatorDir 'emulator.exe')
        Assert-That ($LASTEXITCODE -eq 0) 'Could not compile mock AVD'
    }
    $manual = Start-Process -FilePath $nodePath -WorkingDirectory $manualPath -ArgumentList ('"'+(Join-Path $manualPath 'fixture.cjs')+'"') -WindowStyle Hidden -PassThru
    $externalPort = [int](Wait-For { Get-Content -LiteralPath (Join-Path $manualPath 'port.txt') -ErrorAction Stop } 'External server did not start')
    $supervisorArgs = @{
        FilePath = $binaryPath
        ArgumentList = 'serve --port 0 --data-dir "' + $data + '"'
        RedirectStandardOutput = Join-Path $scratch 'supervisor.out'
        RedirectStandardError = Join-Path $scratch 'supervisor.err'
        WindowStyle = 'Hidden'
        PassThru = $true
    }
    $supervisor = Start-Process @supervisorArgs
    $endpoint = Wait-For { Get-Content -LiteralPath (Join-Path $data 'server.json') -Raw -ErrorAction Stop | ConvertFrom-Json } 'Supervisor did not start'
    $base = 'http://127.0.0.1:' + $endpoint.port
    Assert-That ((Send-Api '/api/ping').app -eq 'Portrove') 'Supervisor did not answer'
    Assert-That ((& curl.exe -fsS --noproxy '*' ($base + '/')) -match '<title>Portrove</title>') 'Panel was not served'
    # Leave a request incomplete long enough for the nonblocking accept loop to hand it off.
    $socket=[Net.Sockets.TcpClient]::new('127.0.0.1',[int]$endpoint.port)
    try {
        $wire=$socket.GetStream()
        $wire.ReadTimeout=3000
        $wire.Write([Text.Encoding]::ASCII.GetBytes('GET /api/pi'))
        Start-Sleep -Milliseconds 180
        $wire.Write([Text.Encoding]::ASCII.GetBytes("ng HTTP/1.1`r`nHost: localhost:$($endpoint.port)`r`nAuthorization: Bearer $($endpoint.token)`r`n`r`n"))
        $response=[IO.StreamReader]::new($wire).ReadToEnd()
        Assert-That ($response.StartsWith('HTTP/1.1 200')) 'Connection reset while receiving a fragmented request'
    } finally { $socket.Dispose() }
    $outside=(Send-Api '/api/discover').external | Where-Object pid -EQ $manual.Id
    Assert-That ($outside.folder -eq $manualPath -and !$outside.managed) "Expected external fixture at $manualPath, got $($outside.folder)"
    $preview = Send-Api '/api/project-preview' 'POST' @{ path = $repo }
    Assert-That ($preview.commands -contains 'npm run dev -- --port %PORT%' -and $preview.stacks -contains 'Node.js') 'Project preview did not detect the declared development script'
    Assert-That ($preview.stack.frontend.name -contains 'React' -and $preview.stack.backend.name -contains 'Express') 'Project preview omitted frontend or backend'
    Assert-That (@($preview.stack.frontend | Where-Object { $_.name -eq 'React' -and $_.version -eq '^19.2' -and $_.source -eq 'pnpm-workspace.yaml' }).Count -eq 1) 'Declared catalog version and source not resolved'
    Assert-That (@($preview.stack.backend | Where-Object { $_.name -eq 'Express' -and $_.version -eq '^5' }).Count -eq 1) 'Aliased npm package version not recognized'
    Assert-That (@($preview.stack.backend | Where-Object { $_.name -eq 'Axum' -and $_.version -eq '0.8.4' -and $_.source -eq 'Cargo.toml' }).Count -eq 1) 'Workspace Cargo declaration not resolved'
    Assert-That (@($preview.stack.runtime | Where-Object { $_.name -eq 'Node.js' -and $_.version -eq '22.16.0' -and $_.source -eq '.nvmrc' }).Count -eq 1) 'Version manager declaration not recognized'
    Assert-That (@($preview.stack.backend | Where-Object { $_.name -eq 'FastAPI' -and $_.source -eq 'apps/api/pyproject.toml' }).Count -eq 1) 'Project preview did not detect a nested workspace manifest'
    Assert-That (@($preview.stack.databases | Where-Object { $_.name -eq 'PostgreSQL' -and $_.version -eq '17' }).Count -eq 1) 'Preview did not identify the Compose database and image tag'
    Assert-That ($preview.stack.backend.name -contains 'Cloudflare Workers' -and $preview.stack.databases.name -contains 'Cloudflare D1') 'Wrangler JSONC did not identify the configured Worker and database'
    $icon = Send-Api '/api/project-icon' 'POST' @{ path = $repo }
    Assert-That ($icon.source -eq 'public/logo.svg' -and $icon.data_url.StartsWith('data:image/svg+xml;base64,')) 'Project icon was not detected or did not have an image media type'
    $iconBytes = [Convert]::FromBase64String(($icon.data_url -split ',',2)[1])
    Assert-That ([Text.Encoding]::UTF8.GetString($iconBytes).Contains('<svg')) 'Project icon data could not be read'
    Assert-That ($null -eq (Send-Api '/api/project-icon' 'POST' @{ path = $diagnostics })) 'Icon detection returned a result for a project without a logo'
    Assert-That (@((Send-Api '/api/status').projects).Count -eq 0) 'Project preview registered a project'

    $first = Join-Path $scratch 'one/Test Project'
    $second = Join-Path $scratch 'two/Test Project'
    $empty = Join-Path $scratch 'empty'
    New-Item -ItemType Directory -Path $first, $second, $empty -Force | Out-Null
    Write-Fixture (Join-Path $first 'package.json') '{"scripts":{"dev":"vite"}}'
    Write-Fixture (Join-Path $second 'package.json') '{"scripts":{"dev":"vite","start":"node app.js"}}'
    $single = Send-Api '/api/projects/import' 'POST' @{path=$first}
    $many = Send-Api '/api/projects/import' 'POST' @{path=$second}
    $none = Send-Api '/api/projects/import' 'POST' @{path=$empty}
    Assert-That ($single.added -and $single.project.command -eq 'npm run dev -- --port %PORT%') 'Single command not assigned'
    Assert-That (!$many.project.command -and !$none.project.command) 'Import guessed among commands'
    Assert-That ($many.project.alias -ne $single.project.alias) 'Same-name folders collided'
    Assert-That (!(Send-Api '/api/projects/import' 'POST' @{path=$first}).added) 'Duplicate folder added'
    Assert-That (!(Send-Api '/api/overview').runs) 'Import ran project code'
    foreach ($imported in @($single, $many, $none)) {
        Send-Api ('/api/projects/' + $imported.project.alias) 'DELETE' | Out-Null
    }

    foreach ($project in @(@{ name = 'Repo'; alias = 'repo'; path = $repo }, @{ name = 'Second'; alias = 'second'; path = $linked })) {
        $project.command = 'run-node.cmd fixture.cjs'
        if ($MockAndroid -and $project.alias -eq 'repo') { $project.avd = 'Portrove_Test' }
        Send-Api '/api/projects' 'POST' $project | Out-Null
    }
    if ($MockAndroid) {
        Assert-That ((Send-Api '/api/android').avds -contains 'Portrove_Test') 'AVD discovery failed'
        $avd=Send-Api '/api/android/start' 'POST' @{name='Portrove_Test'}
        Assert-That ($avd.emulator -like 'emulator-*') 'Standalone emulator was not started'
        Send-Api '/api/runs/stop' 'POST' @{id=$avd.id} | Out-Null
        Send-Api '/api/android/profile' 'POST' @{name='Portrove_Test';role='Primary'} | Out-Null
        Assert-That ((Send-Api '/api/android/profiles').Portrove_Test -eq 'Primary') 'Android protection not persisted'
        Send-Api '/api/android/profile' 'POST' @{name='Portrove_Test';role='Testing'} | Out-Null
    }
    Write-Fixture (Join-Path $repo '.env.example') "SAMPLE_KEY=private_example_value"
    $cache=Join-Path $repo 'target/debug/incremental'
    New-Item -ItemType Directory -Path $cache -Force | Out-Null
    Write-Fixture (Join-Path $cache 'generated') 'generated'
    $usage=Send-Api '/api/disk/repo'
    Assert-That ($usage.caches.'target/debug/incremental' -gt 0 -and $usage.categories.'Rust build' -gt 0) 'Cache is missing from storage summary'
    $requirements=Send-Api '/api/requirements/repo'
    Assert-That ($requirements.missing_keys -contains 'SAMPLE_KEY' -and ($requirements | ConvertTo-Json -Depth 8) -notmatch 'private_example_value') 'Environment scan exposed a value or missed a key'
    $before = & git -C $repo worktree list --porcelain
    $details = Send-Api '/api/details/repo'
    Assert-That ($details.repository.branch -eq 'main' -and $details.repository.worktrees.Count -eq 2) 'Git trees or local branch are wrong'
    Assert-That ($details.repository.commits.Count -eq 2) 'Local commit history is incomplete'
    Assert-That ($details.repository.commits[0].subject -eq 'Second local commit') 'Commits are not in expected order'
    Assert-That ($details.repository.tags[0].name -eq 'v1.2.3') 'Local Git tag not found'
    Assert-That (@($details.versions | Where-Object { $_.version -eq '1.2.3' }).Count -eq 1) 'Declared version not found'
    Assert-That ($details.stack.backend.name -contains 'FastAPI') 'Registered project did not retain its stack'
    Assert-That (@($details.compose.services | Where-Object { $_.name -eq 'db' -and $_.image -eq 'postgres:17' -and $_.database }).Count -eq 1) 'Compose database not recognized'
    $disk = Send-Api '/api/disk/repo'
    Assert-That ($disk.bytes -gt 0 -and $disk.files -gt 0) 'Disk inventory was empty'

    $mcpA = New-Mcp
    $mcpB = New-Mcp
    $hello = Send-Mcp $mcpA 'initialize' @{ protocolVersion = '2025-11-25'; clientInfo = @{ name = 'Smoke client'; version = '1.0' } }
    Assert-That ($hello.serverInfo.name -eq 'portrove') 'MCP handshake failed'
    Assert-That (@((Send-Mcp $mcpA 'tools/list').tools).Count -ge 7) 'MCP tools unavailable'
    $runA = Call-Mcp $mcpA 'portrove_start' @{ alias = 'repo'; label = 'smoke check'; minutes = 5 }
    $runB = Call-Mcp $mcpB 'portrove_start' @{ alias = 'second'; minutes = 5 }
    $liveA = Wait-For { (Send-Api '/api/status').runs | Where-Object { $_.id -eq $runA.id -and $_.url } } 'First run not listening'
    $liveB = Wait-For { (Send-Api '/api/status').runs | Where-Object { $_.id -eq $runB.id -and $_.url } } 'Second run not listening'
    if ($MockAndroid) {
        $consolePort = [int]($runA.emulator -replace '^emulator-')
        $liveA = Wait-For { (Send-Api '/api/status').runs | Where-Object { $_.id -eq $runA.id -and $_.ports -contains $consolePort } } 'Mock emulator did not join its run'
        Assert-That ($liveA.port -eq $runA.port -and $liveA.ports -contains ($consolePort + 1)) 'Proxy or emulator port ownership is wrong'
    }
    Assert-That ($liveA.port -ne $liveB.port -and $liveA.ram -gt 0 -and $liveA.pids.Count -ge 2) 'Independent ports, descendants or metrics missing'
    Assert-That ($liveA.origin -match 'Smoke client.+smoke check') 'MCP client and run label not shown'
    $overview = Send-Api '/api/overview'
    Assert-That ($overview.runs.id -contains $runA.id -and -not $overview.PSObject.Properties['ports']) 'Project overview lost run data or included the full port inventory'
    Assert-That ((Send-Api '/api/status').PSObject.Properties['ports']) 'Full status lost the port inventory'
    $proxy = & curl.exe -fsS --noproxy '*' --resolve ('repo.localhost:' + $endpoint.port + ':127.0.0.1') $liveA.url
    Assert-That ($LASTEXITCODE -eq 0 -and $proxy -eq 'Portrove smoke') 'Stable URL did not reach the managed process'
    Assert-That ((Call-Mcp $mcpA 'portrove_logs' @{ id = $runA.id }).text -match 'fixture ready') 'Managed logs missing'
    Assert-That (((Call-Mcp $mcpA 'portrove_activity').runs | Where-Object id -eq $runA.id).outcome -eq 'Running') 'Run history missing active MCP run'
    $wrongOwner = Send-Mcp $mcpA 'tools/call' @{ name = 'portrove_stop'; arguments = @{ id = $runB.id } }
    Assert-That $wrongOwner.isError 'MCP can stop another connection''s run'

    $gone = (Call-Mcp $mcpA 'portrove_stop' @{ id = $runA.id }).stopped
    Assert-That $gone 'Explicit stop failed'
    $record = (Send-Api '/api/activity').runs | Where-Object id -eq $runA.id
    Assert-That ($record.outcome -eq 'Stopped' -and $record.ended -ge $record.started) 'Run history missing stop outcome'
    Wait-For { -not (Get-Process -Id $liveA.pids -ErrorAction SilentlyContinue) } 'Stopped run left a managed descendant' | Out-Null
    Assert-That ((Send-Api '/api/status').runs.id -contains $runB.id) 'Unrelated managed run was stopped'
    Assert-That ((& curl.exe -fsS --noproxy '*' "http://127.0.0.1:$externalPort") -eq 'Portrove smoke') 'External run was affected'

    Call-Mcp $mcpB 'portrove_keep' @{ id = $runB.id } | Out-Null
    $mcpB.StandardInput.Close()
    Assert-That ($mcpB.WaitForExit(8000)) 'MCP bridge did not close'
    Assert-That ((Send-Api '/api/status').runs.id -contains $runB.id) 'Kept run was stopped at disconnect'

    # A client can kill the bridge without letting it send its cleanup request.
    $mcpB = New-Mcp
    $temporary = Call-Mcp $mcpB 'portrove_start' @{ alias = 'repo'; minutes = 5 }
    $running = Wait-For { (Send-Api '/api/overview').runs | Where-Object { $_.id -eq $temporary.id -and $_.url } } 'Abrupt disconnect fixture did not start'
    $mcpB.Kill()
    Assert-That ($mcpB.WaitForExit(8000)) 'Test bridge did not exit'
    # No status polling here. The supervisor must release the tree even with the UI closed.
    Wait-For { -not (Get-Process -Id $running.pids -ErrorAction SilentlyContinue) } 'Temporary processes survived an abrupt MCP exit' | Out-Null
    Assert-That (((Send-Api '/api/activity').runs | Where-Object id -eq $temporary.id).outcome -eq 'Agent disconnected') 'Abrupt MCP disconnect missing from activity'
    Assert-That ((Send-Api '/api/overview').runs.id -contains $runB.id) 'An abrupt disconnect stopped an unrelated kept service'

    Send-Api '/api/services/link' 'POST' @{alias='repo';service='second';add=$true} | Out-Null
    $batch=Call-Mcp $mcpA 'portrove_services_start' @{alias='repo'}
    Assert-That ($batch.reused.id -contains $runB.id -and $batch.started.Count -eq 1) 'Group did not preserve the existing service'
    Wait-For { (Send-Api '/api/overview').runs | Where-Object { $_.id -eq $batch.started[0].id -and $_.port } } 'Group did not start' | Out-Null
    $check=Call-Mcp $mcpA 'portrove_diagnose' @{alias='repo';verify=$true}
    Assert-That ($check.title -eq 'HTTP responded') 'Expected HTTP response from the local app'
    $review=Call-Mcp $mcpA 'portrove_review' @{}
    Assert-That ($review.attention.id -contains $batch.started[0].id) 'Temporary group missing from review'
    Call-Mcp $mcpA 'portrove_services_stop' @{batch=$batch.batch} | Out-Null
    Assert-That ((Send-Api '/api/status').runs.id -contains $runB.id) 'Stopping a group killed a reused service'
    Send-Api '/api/services/link' 'POST' @{alias='repo';service='second';add=$false} | Out-Null
    $again = Call-Mcp $mcpA 'portrove_start' @{ alias = 'repo'; minutes = 5 }
    $mcpA.StandardInput.Close()
    Assert-That ($mcpA.WaitForExit(8000)) 'MCP bridge did not release its runs'
    Wait-For { -not ((Send-Api '/api/status').runs.id -contains $again.id) } 'Temporary run survived MCP disconnect' | Out-Null
    Assert-That (((Send-Api '/api/activity').runs | Where-Object id -eq $again.id).outcome -eq 'Agent disconnected') 'Run history missing MCP disconnect outcome'
    Assert-That ((Send-Api '/api/status').runs.id -contains $runB.id) 'Kept run lost after another disconnect'
    Assert-That (($before -join [Environment]::NewLine) -ceq ((& git -C $repo worktree list --porcelain) -join [Environment]::NewLine)) 'Portrove changed Git worktrees'

    Send-Api '/api/projects' 'POST' @{ name = 'Alternate port'; alias = 'alternate'; path = $diagnostics; command = 'run-node.cmd fixture.cjs alternate' } | Out-Null
    $alternate = Send-Api '/api/runs' 'POST' @{ alias = 'alternate' }
    $actual = Wait-For { (Send-Api '/api/overview').runs | Where-Object { $_.id -eq $alternate.id -and $_.port } } 'Automatic start did not discover the real listener'
    Assert-That ($actual.port -ne $alternate.port -and -not $actual.awaiting_port) 'Alternate listener was not recognized'
    $alternateReply = & curl.exe -fsS --noproxy '*' --resolve ('alternate.localhost:' + $endpoint.port + ':127.0.0.1') $actual.url
    Assert-That ($LASTEXITCODE -eq 0 -and $alternateReply -eq 'Portrove smoke') 'Stable alias did not use the discovered listener'
    Send-Api '/api/runs/stop' 'POST' @{ id = $alternate.id } | Out-Null
    Wait-For { -not (Get-Process -Id $actual.pids -ErrorAction SilentlyContinue) } 'Alternate listener left a process' | Out-Null

    Send-Api '/api/projects' 'POST' @{ name = 'Broken app'; alias = 'broken'; path = $diagnostics; command = 'run-node.cmd fail.cjs' } | Out-Null
    $failed = Send-Api '/api/runs' 'POST' @{ alias = 'broken' }
    $outcome = Wait-For { (Send-Api '/api/overview').last_runs | Where-Object { $_.id -eq $failed.id -and $_.outcome -eq 'Failed' } } 'Failure was shown as stopped'
    Assert-That ($outcome.exit_code -eq 23) 'Startup exit code was discarded'
    Assert-That ((Send-Api ('/api/logs/' + $failed.id)).text -match 'missing configuration') 'Startup error output was lost'

    Send-Api '/api/projects' 'POST' @{ name = 'Background worker'; alias = 'worker'; path = $diagnostics; command = 'run-node.cmd worker.cjs' } | Out-Null
    $worker = Send-Api '/api/runs' 'POST' @{ alias = 'worker' }
    $waiting = (Send-Api '/api/overview').runs | Where-Object id -eq $worker.id
    Assert-That ($waiting.awaiting_port -and -not $waiting.url) 'A portless worker was marked ready too early'
    $working = Wait-For { (Send-Api '/api/overview').runs | Where-Object { $_.id -eq $worker.id -and -not $_.awaiting_port -and -not $_.url } } 'A portless worker stayed in Starting' 18
    Send-Api '/api/runs/stop' 'POST' @{ id = $worker.id } | Out-Null
    Wait-For { -not (Get-Process -Id $working.pids -ErrorAction SilentlyContinue) } 'Background worker was left running' | Out-Null

    if ($CheckExpiry) {
        $expiring = Send-Api '/api/runs' 'POST' @{ alias = 'repo'; minutes = 1; origin = 'Expiry test' }
        $started = Wait-For { (Send-Api '/api/status').runs | Where-Object { $_.id -eq $expiring.id -and $_.url } } 'Expiring run did not start'
        Wait-For { -not ((Send-Api '/api/status').runs.id -contains $expiring.id) } 'Temporary run did not expire' 68 | Out-Null
        Wait-For { -not (Get-Process -Id $started.pids -ErrorAction SilentlyContinue) } 'Expiry did not release processes' | Out-Null
    }
    $supervisor.Kill()
    Assert-That ($supervisor.WaitForExit(8000)) 'Supervisor could not be stopped'
    Wait-For { -not (Get-Process -Id $liveB.pids -ErrorAction SilentlyContinue) } 'Managed tree survived supervisor termination' | Out-Null
    Assert-That ((& curl.exe -fsS --noproxy '*' "http://127.0.0.1:$externalPort") -eq 'Portrove smoke') 'External run was affected by shutdown'
    $oldToken = $endpoint.token
    $supervisor = Start-Process @supervisorArgs
    $endpoint = Wait-For {
        $candidate = Get-Content -LiteralPath (Join-Path $data 'server.json') -Raw -ErrorAction Stop | ConvertFrom-Json
        if ($candidate.token -ne $oldToken) { $candidate }
    } 'Supervisor did not restart'
    $base = 'http://127.0.0.1:' + $endpoint.port
    $history = (Send-Api '/api/activity').runs
    Assert-That (($history | Where-Object id -eq $runA.id).outcome -eq 'Stopped') 'Run history did not survive restart'
    Assert-That (($history | Where-Object id -eq $runB.id).outcome -eq 'Interrupted') 'Interrupted run was not reconciled after restart'
    Write-Output ('Portrove smoke test passed. Fixtures: ' + $scratch)
} finally {
    if ($supervisor -and -not $supervisor.HasExited -and $endpoint -and $base) {
        try { Send-Api '/api/shutdown' 'POST' | Out-Null } catch {}
    }
    foreach ($process in @($mcpA, $mcpB, $supervisor, $manual)) {
        if ($process -and -not $process.WaitForExit(1500)) {
            $process.Kill($true)
            [void]$process.WaitForExit(5000)
        }
    }
    $env:PORT = $savedPort
    $env:ANDROID_SDK_ROOT = $savedSdk
}
