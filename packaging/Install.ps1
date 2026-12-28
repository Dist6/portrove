[CmdletBinding()]
param([string]$Destination=(Join-Path $env:LOCALAPPDATA 'Programs\Portrove'), [switch]$NoShortcut, [switch]$Uninstall)
$ErrorActionPreference='Stop'
$Destination=[IO.Path]::GetFullPath($Destination)
if ($Destination -eq $PSScriptRoot -or (Split-Path $Destination -Leaf) -ne 'Portrove') {throw 'Choose a separate Portrove directory.'}
$shortcut=Join-Path ([Environment]::GetFolderPath('Programs')) 'Portrove.lnk'
$record=Join-Path $Destination 'installed-files.json'
if (Test-Path -LiteralPath $Destination) {
    if ((Get-Item -LiteralPath $Destination -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {throw 'Linked install folders are not supported.'}
    if (!(Test-Path -LiteralPath $record) -and (Get-ChildItem -Force -LiteralPath $Destination)) {throw 'Choose an empty directory.'}
}
$files=@('portrove.exe','Portrove.ico','LICENSE','NOTICE.txt','README.md','THIRD-PARTY.txt','OFL.txt')
if ($Uninstall) {
    if (!(Test-Path -LiteralPath $record)) {throw 'Portrove installation record missing.'}
    $manifest=Get-Content -Raw -LiteralPath $record | ConvertFrom-Json
    foreach ($name in $files) {
        $path=Join-Path $Destination $name
        if ((Test-Path -LiteralPath $path) -and (Get-FileHash -LiteralPath $path).Hash -eq $manifest.$name) {
            Remove-Item -LiteralPath $path
        }
    }
    if (!$NoShortcut -and (Test-Path -LiteralPath $shortcut)) {
        $link=(New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
        if ($link.TargetPath -eq (Join-Path $Destination 'portrove.exe')) { Remove-Item -LiteralPath $shortcut }
    }
    Remove-Item -LiteralPath $record
    Write-Output 'Removed unmodified program files. Projects and user data were preserved.'
    return
}
$expected=Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'checksums.json') | ConvertFrom-Json
foreach ($name in $files) {
    $path=Join-Path $PSScriptRoot $name
    if ((Get-FileHash -LiteralPath $path).Hash -ne $expected.$name) {throw "Unexpected file hash for $name."}
    $target=Join-Path $Destination $name
    if ((Test-Path -LiteralPath $target) -and ((Get-Item -Force -LiteralPath $target).Attributes -band [IO.FileAttributes]::ReparsePoint)) {throw 'Unexpected linked file.'}
}
New-Item -ItemType Directory -Path $Destination -Force | Out-Null
foreach ($name in $files) {
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot $name) -Destination $Destination -Force
}
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'checksums.json') -Destination $record -Force
if (!$NoShortcut) {
    $link=(New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
    $link.TargetPath=Join-Path $Destination 'portrove.exe'
    $link.IconLocation=Join-Path $Destination 'Portrove.ico'
    $link.WorkingDirectory=$Destination
    $link.Save()
}
Write-Output "Installed Portrove in $Destination. Launch portrove.exe or use the Start menu."
