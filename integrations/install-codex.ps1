param(
    [string]$Binary=(Join-Path $PSScriptRoot '..\target\release\portrove.exe'),
    [string]$Codex='codex',
    [string]$Destination=(Join-Path $env:LOCALAPPDATA 'Portrove\plugins'),
    [string]$TestProfile
)
$ErrorActionPreference='Stop'
$app=(Resolve-Path -LiteralPath $Binary).Path
$arguments=@('mcp')
if ($TestProfile) { $arguments+=@('--data-dir',$TestProfile,'--port','0') }
foreach ($relative in @('codex','.agents')) {
    $source=Join-Path $PSScriptRoot $relative
    $target=Join-Path $Destination $relative
    New-Item -ItemType Directory -Path $target -Force | Out-Null
    Get-ChildItem -LiteralPath $source -Force | Copy-Item -Destination $target -Force -Recurse
}
$config=@{mcpServers=@{portrove=@{command=$app;args=$arguments}}} | ConvertTo-Json -Depth 6
[IO.File]::WriteAllText((Join-Path $Destination 'codex\.mcp.json'),$config)
& $Codex plugin marketplace add $Destination
if ($LASTEXITCODE) {throw 'Could not register the Portrove marketplace.'}
& $Codex plugin add portrove@portrove-local
if ($LASTEXITCODE) {throw 'Could not install the Portrove plugin.'}
