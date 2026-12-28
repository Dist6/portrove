param([string]$Binary=(Join-Path $PSScriptRoot '..\target\release\portrove.exe'),[string]$Output=(Join-Path $PSScriptRoot '..\target\dist'))
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot
$version=(Select-String -LiteralPath (Join-Path $root 'Cargo.toml') -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
$name="Portrove-$version-windows-x64"
$stage=Join-Path $Output ($name+'-'+[Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stage -Force | Out-Null
Copy-Item -LiteralPath $Binary -Destination (Join-Path $stage 'portrove.exe')
Copy-Item -LiteralPath (Join-Path $root 'icons/portrove/portrove-white.ico') -Destination (Join-Path $stage 'Portrove.ico')
$items=@(
    'README.md','LICENSE','NOTICE.txt','SECURITY.md','CONTRIBUTING.md','docs/README.es.md',
    'docs/test-run.svg','docs/test-run.es.svg',
    'docs/screenshots/projects-dark.png','docs/screenshots/projects-light.png','docs/screenshots/processes-dark.png','docs/screenshots/processes-light.png','docs/screenshots/versions.png',
    'icons/portrove/portrove-black-lockup.svg','icons/portrove/portrove-white-lockup.svg',
    'ui/fonts/OFL.txt','packaging/Install.ps1','packaging/Install.cmd',
    'integrations/install-codex.ps1','integrations/.agents/plugins/marketplace.json',
    'integrations/codex/.mcp.json','integrations/codex/.codex-plugin/plugin.json',
    'integrations/codex/skills/portrove/SKILL.md','integrations/codex/skills/portrove/agents/openai.yaml'
)
foreach ($item in $items) {
    $relative=$item -replace '^(ui/fonts|packaging)/',''
    $destination=Join-Path $stage $relative
    New-Item -ItemType Directory -Path (Split-Path $destination) -Force | Out-Null
    Copy-Item -LiteralPath (Join-Path $root $item) -Destination $destination
}
$metadata=cargo metadata --manifest-path (Join-Path $root 'Cargo.toml') --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc --offline | ConvertFrom-Json -Depth 100
if ($LASTEXITCODE) {throw 'Cargo metadata unavailable.'}
$notices=Join-Path $stage 'THIRD-PARTY.txt'
$known=[Collections.Generic.HashSet[string]]::new()
$writer=[IO.StreamWriter]::new($notices)
try {
    $writer.WriteLine('Portrove | Rust dependencies and build tools. Identical license files appear once. See NOTICE.txt for asset credits.')
    foreach ($crate in $metadata.packages | Sort-Object name,version) {
        if (!$crate.source) {continue}
        $writer.WriteLine("`n$($crate.name) $($crate.version) | $($crate.license) | $($crate.repository)")
        $dir=Split-Path $crate.manifest_path
        $texts=Get-ChildItem -LiteralPath $dir -File | Where-Object Name -Match '^(LICENSE|LICENCE|COPYING|NOTICE|COPYRIGHT)'
        if (Test-Path -LiteralPath (Join-Path $dir 'LICENSES')) { $texts=@($texts)+@(Get-ChildItem -LiteralPath (Join-Path $dir 'LICENSES') -File) }
        foreach ($text in $texts) {
            if ($known.Add((Get-FileHash -LiteralPath $text.FullName).Hash)) {$writer.WriteLine([IO.File]::ReadAllText($text.FullName))}
        }
    }
} finally {$writer.Dispose()}
$hashes=[ordered]@{}
foreach ($file in Get-ChildItem -LiteralPath $stage -File) { $hashes[$file.Name]=(Get-FileHash -LiteralPath $file.FullName).Hash }
$hashes | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $stage 'checksums.json') -Encoding utf8
$zip=Join-Path $Output "$name.zip"
if(Test-Path -LiteralPath $zip){throw 'Choose a new output directory to preserve the existing package.'}
[IO.Compression.ZipFile]::CreateFromDirectory($stage,$zip)
(Get-FileHash -LiteralPath $zip).Hash+"  $name.zip" | Set-Content -LiteralPath "$zip.sha256" -Encoding ascii
Write-Output $zip
