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
$service=Join-Path $scratch 'Sample server'
New-Item -ItemType Directory -Path $service -Force | Out-Null
$node=(Get-Command node.exe -ErrorAction Stop).Source
[IO.File]::WriteAllText((Join-Path $service 'test-server.cjs'),"require('node:http').createServer((q,r)=>r.end('Portrove test')).listen(Number(process.env.PORT),'127.0.0.1')")
[IO.File]::WriteAllText((Join-Path $service 'start.cmd'),('@"{0}" test-server.cjs' -f $node))
$seed=@(@{name='Sample server';alias='sample';path=$service;command='start.cmd'})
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
    if ($status.runs -or $status.projects.Count -ne 2) {throw 'Expected two idle projects.'}
    $run=Invoke-PortroveTool 'portrove_start' @{alias='sample';label='Codex fixture'}
    try {
        $live=$null
        for ($attempt=0;$attempt -lt 24 -and !$live;$attempt++) {
            Start-Sleep -Milliseconds 250
            $live=(Invoke-PortroveTool 'portrove_status' @{}).runs | Where-Object { $_.id -eq $run.id -and $_.url }
        }
        if (!$live) {throw 'Codex could not start the test server.'}
        $verified=Invoke-PortroveTool 'portrove_diagnose' @{alias='sample';verify=$true}
        if ($verified.title -ne 'HTTP responded') {throw 'Unexpected HTTP response.'}
    } finally {
        Invoke-PortroveTool 'portrove_stop' @{id=$run.id} | Out-Null
    }
    if ((Invoke-PortroveTool 'portrove_status' @{}).runs) {throw 'Codex left a managed server running.'}
    'Codex tool calls passed without a model turn.'

} finally {
    if ($client) {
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
