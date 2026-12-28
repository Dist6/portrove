param([Parameter(Mandatory)][string]$Zip)
$ErrorActionPreference='Stop'
$source=(Resolve-Path -LiteralPath $Zip).Path
if ((Get-FileHash -LiteralPath $source).Hash -ne (Get-Content -LiteralPath "$source.sha256").Split(' ')[0]) {throw 'ZIP checksum mismatch'}
$test=Join-Path (Split-Path $source) ('package-test-'+[guid]::NewGuid().ToString('N'))
$payload=Join-Path $test 'payload'
$app=Join-Path $test 'Portrove'
[IO.Compression.ZipFile]::ExtractToDirectory($source,$payload)
$info=(Get-Item -LiteralPath (Join-Path $payload 'portrove.exe')).VersionInfo
if ($info.ProductName -ne 'Portrove' -or $info.OriginalFilename -ne 'portrove.exe') {throw 'Invalid Windows product identity'}
$copyright = Get-Content -LiteralPath (Join-Path $payload 'LICENSE') | Where-Object { $_ -like 'Copyright *' }
if (!$copyright -or $info.LegalCopyright -cne $copyright) {throw 'Windows copyright differs from LICENSE'}
$plugin=Get-Content -LiteralPath (Join-Path $payload 'integrations/codex/.codex-plugin/plugin.json') -Raw | ConvertFrom-Json
if ($info.ProductVersion -ne $plugin.version) {throw 'Plugin and application versions differ'}
foreach ($file in @('integrations/.agents/plugins/marketplace.json','integrations/codex/.mcp.json','integrations/codex/.codex-plugin/plugin.json','Install.cmd','THIRD-PARTY.txt','LICENSE','docs/README.es.md','docs/screenshots/projects-dark.png','docs/screenshots/projects-light.png','docs/screenshots/processes-dark.png','docs/screenshots/processes-light.png','docs/screenshots/versions.png','SECURITY.md','CONTRIBUTING.md','integrations/codex/skills/portrove/SKILL.md')) {
    if (!(Test-Path -LiteralPath (Join-Path $payload $file))) {throw "Package file missing: $file"}
}
if (Get-ChildItem -LiteralPath $payload -Force -Recurse -File | Where-Object Name -In 'server.json','projects.json','config.toml','activity.json') {throw 'Personal data in distribution'}
$install=Join-Path $payload 'Install.ps1'
& $install -Destination $app -NoShortcut
Set-Content -LiteralPath (Join-Path $app 'retain.txt') -Value 'Test user file'
& $install -Destination $app -NoShortcut
if ((Get-FileHash -LiteralPath (Join-Path $app 'portrove.exe')).Hash -ne (Get-FileHash -LiteralPath (Join-Path $payload 'portrove.exe')).Hash){throw 'Installed binary mismatch'}
foreach ($notice in 'LICENSE','NOTICE.txt','OFL.txt','THIRD-PARTY.txt') {
    $original = Join-Path $payload $notice
    $installed = Join-Path $app $notice
    if ((Get-FileHash -LiteralPath $installed).Hash -ne (Get-FileHash -LiteralPath $original).Hash) {
        throw "Installed notice differs from package: $notice"
    }
}
& $install -Destination $app -NoShortcut -Uninstall
if ((Test-Path -LiteralPath (Join-Path $app 'portrove.exe')) -or !(Test-Path -LiteralPath (Join-Path $app 'retain.txt'))) {throw 'Uninstaller changed the wrong files'}
Write-Output "Installation, update and removal passed under $test"
