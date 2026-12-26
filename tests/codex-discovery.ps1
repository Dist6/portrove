param(
    [switch]$Plugin,
    [string]$Binary = (Join-Path $PSScriptRoot '../target/release/portrove.exe'),
    [string]$Codex = 'codex.exe'
)

# Ask a real Codex client to discover Portrove. No model turn or account is needed.
$ErrorActionPreference = 'Stop'
$app = (Resolve-Path -LiteralPath $Binary).Path
$scratch = Join-Path (Split-Path $app) ('discovery-' + [guid]::NewGuid().ToString('N'))
$profile = Join-Path $scratch 'portrove'
New-Item -ItemType Directory -Path $profile -Force | Out-Null
$node=(Get-Command node.exe -ErrorAction Stop).Source
$seed=@(
    @{name='Sample server';alias='sample';path=(Join-Path $scratch 'Sample server');command='start.cmd';services=@('api')}
    @{name='API';alias='api';path=(Join-Path $scratch 'API');command='start.cmd';parent='sample'}
)
foreach ($service in $seed) {
    New-Item -ItemType Directory -Path $service.path -Force | Out-Null
    [IO.File]::WriteAllText((Join-Path $service.path 'test-server.cjs'),"require('node:http').createServer((q,r)=>r.end('Portrove test')).listen(Number(process.env.PORT),'127.0.0.1')")
    [IO.File]::WriteAllText((Join-Path $service.path 'start.cmd'),('@"{0}" test-server.cjs' -f $node))
}
[IO.File]::WriteAllText((Join-Path $profile 'projects.json'),(ConvertTo-Json -InputObject $seed -Compress))
$command = ConvertTo-Json $app -Compress
$arguments = ConvertTo-Json @('mcp','--data-dir',$profile,'--port','0') -Compress
if ($Plugin) {
    $old=$env:CODEX_HOME
    try {
        $env:CODEX_HOME=$scratch
        & (Join-Path $PSScriptRoot '../integrations/install-codex.ps1') -Binary $app -Codex $Codex -Destination (Join-Path $scratch 'marketplace') -TestProfile $profile
    } finally { $env:CODEX_HOME=$old }
} else {
[IO.File]::WriteAllText((Join-Path $scratch 'config.toml'), "[mcp_servers.portrove]`ncommand = $command`nargs = $arguments`n")

}

function Invoke-DiscoveryRequest($id, $method, $params) {
    $message = @{ id = $id; method = $method; params = $params }
    $client.StandardInput.WriteLine((ConvertTo-Json $message -Compress -Depth 5))
    do {
        $line = $client.StandardOutput.ReadLineAsync()
        if (!$line.Wait(20000) -or !$line.Result) { throw "No response to $method" }
        $reply = ConvertFrom-Json $line.Result -AsHashtable
    } until ($reply.id -eq $id)
    if ($reply.error) { throw $reply.error.message }
    $reply.result
}

$start = [Diagnostics.ProcessStartInfo]::new($Codex, 'app-server')
$start.UseShellExecute = $false
$start.CreateNoWindow = $true
$start.RedirectStandardInput = $true
$start.RedirectStandardOutput = $true
$start.Environment['CODEX_HOME'] = $scratch
$start.WorkingDirectory = $scratch
$supervisor = Start-Process -FilePath $app -ArgumentList ('serve --port 0 --data-dir "' + $profile + '"') -WindowStyle Hidden -PassThru
$client = $null
try {
    $client = [Diagnostics.Process]::Start($start)
    $hello = Invoke-DiscoveryRequest 1 'initialize' @{clientInfo = @{ name='portrove_test'; title='Portrove'; version='1.0.0' }}
    $client.StandardInput.WriteLine('{"method":"initialized"}')
    $result = Invoke-DiscoveryRequest 2 'mcpServerStatus/list' @{}
    $server = $result.data | Where-Object { $_.tools.portrove_status } | Select-Object -First 1
    foreach ($tool in @('portrove_status','portrove_start','portrove_stop','portrove_logs','portrove_android_inventory','portrove_diagnose','portrove_services_start','portrove_import')) {
        if (!$server.tools[$tool]) { throw "Codex did not discover $tool" }
    }
    "$($hello.userAgent) discovered $($server.tools.Count) Portrove tools."
    $session=Invoke-DiscoveryRequest 3 'thread/start' @{ephemeral=$true;cwd=$scratch}
    $script:sequence=3
    function Invoke-PortroveTool($name,$params) {
        $script:sequence++
        $answer=Invoke-DiscoveryRequest $script:sequence 'mcpServer/tool/call' @{threadId=$session.thread.id;server=$server.name;tool=$name;arguments=$params}
        if ($answer.isError) {throw "Tool failed: $name $($answer.content[0].text)"}
        $answer.content[0].text | ConvertFrom-Json
    }
    $project=Join-Path $scratch 'Plugin Fixture'
    New-Item -ItemType Directory -Path $project | Out-Null
    $added=Invoke-PortroveTool 'portrove_import' @{path=$project}
    if (!$added.added -or $added.project.path -ne $project) {throw 'The plugin did not import the isolated fixture.'}
    $check=Invoke-PortroveTool 'portrove_diagnose' @{alias=$added.project.alias}
    if ($check.title -ne 'Setup needed') {throw 'Unexpected project diagnosis.'}
    $status=Invoke-PortroveTool 'portrove_status' @{}
    if ($status.runs -or $status.projects.Count -ne 3) {throw 'Expected an idle website, API and imported project.'}
    function Wait-ListeningRun($id) {
        $live=$null
        for ($attempt=0;$attempt -lt 24 -and !$live;$attempt++) {
            Start-Sleep -Milliseconds 250
            $live=(Invoke-PortroveTool 'portrove_status' @{}).runs | Where-Object { $_.id -eq $id -and $_.url }
        }
        if (!$live) {throw 'The test server did not start listening.'}
        $live
    }
    $run=Invoke-PortroveTool 'portrove_start' @{alias='sample';label='Codex fixture'}
    try {
        Wait-ListeningRun $run.id | Out-Null
        $verified=Invoke-PortroveTool 'portrove_diagnose' @{alias='sample';verify=$true}
        if ($verified.title -ne 'HTTP responded') {throw 'Unexpected HTTP response.'}
    } finally {
        Invoke-PortroveTool 'portrove_stop' @{id=$run.id} | Out-Null
    }
    if ((Invoke-PortroveTool 'portrove_status' @{}).runs) {throw 'Codex left a managed server running.'}
    # Start the API as the desktop user. Codex must reuse it and own only the website.
    $endpoint=Get-Content -Raw -LiteralPath (Join-Path $profile 'server.json') | ConvertFrom-Json
    $base="http://127.0.0.1:$($endpoint.port)/api"
    $headers=@{Authorization="Bearer $($endpoint.token)"}
    $api=Invoke-RestMethod -NoProxy -Method Post -Uri "$base/runs" -Headers $headers -ContentType 'application/json' -Body '{"alias":"api"}'
    $before=Wait-ListeningRun $api.id
    $batch=Invoke-PortroveTool 'portrove_services_start' @{alias='sample'}
    if ($batch.reused.Count -ne 1 -or $batch.reused[0].id -ne $api.id -or
        $batch.started.Count -ne 1 -or $batch.started[0].alias -ne 'sample') {
        throw 'Codex did not reuse the existing API and start only the website.'
    }
    $website=Wait-ListeningRun $batch.started[0].id
    if (!$website.temporary -or $before.temporary) {throw 'Only the website should have an expiry.'}

    $client.StandardInput.Close()
    if (!$client.WaitForExit(8000)) {throw 'Codex did not disconnect cleanly.'}
    for ($attempt=0;$attempt -lt 24;$attempt++) {
        $runs=(Invoke-RestMethod -NoProxy -Uri "$base/overview" -Headers $headers).runs
        if ($runs.id -notcontains $website.id) {break}
        Start-Sleep -Milliseconds 250
    }
    if ($runs.Count -ne 1 -or $runs[0].id -ne $api.id -or $runs[0].port -ne $before.port) {
        throw 'Disconnecting Codex must stop only the temporary website and preserve the original API.'
    }
    if ((Invoke-RestMethod -NoProxy -Uri "http://127.0.0.1:$($before.port)" -TimeoutSec 3) -ne 'Portrove test') {
        throw 'The original API stopped responding after Codex disconnected.'
    }
    'Codex disconnected. The temporary website stopped and the original API responded on the same port.'
    'Codex tool calls passed without a model turn.'

} finally {
    if ($client -and !$client.HasExited) {
        $client.StandardInput.Close()
        if (!$client.WaitForExit(4000)) { $client.Kill($true); $client.WaitForExit() }
    }
    $endpointFile = Join-Path $profile 'server.json'
    try {
      if (!$supervisor.HasExited -and (Test-Path -LiteralPath $endpointFile)) {
        $endpoint = Get-Content -Raw -LiteralPath $endpointFile | ConvertFrom-Json
        Invoke-RestMethod -Method Post -Uri "http://127.0.0.1:$($endpoint.port)/api/shutdown" -Headers @{Authorization="Bearer $($endpoint.token)"} | Out-Null
      }
    } finally {
        if (!$supervisor.WaitForExit(3000)) { $supervisor.Kill(); $supervisor.WaitForExit() }
    }
}
