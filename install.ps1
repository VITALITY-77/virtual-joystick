# Installs the built app for this Windows user (no administrator rights needed), with
# Desktop and Start menu shortcuts. Run it again after a new build to update; settings stay.
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'target\release\virtual-joystick.exe'
$dir = Join-Path $env:LOCALAPPDATA 'Programs\Virtual Joystick'
if (-not (Test-Path -LiteralPath $exe)) { throw 'Build it first: cargo build --release' }

New-Item -ItemType Directory -Force $dir | Out-Null
Copy-Item -LiteralPath $exe -Destination $dir -Force   # fails if the installed app is open: close it first
$settings = Join-Path $PSScriptRoot 'target\release\virtual-joystick.toml'
if ((Test-Path -LiteralPath $settings) -and -not (Test-Path -LiteralPath "$dir\virtual-joystick.toml")) {
    Copy-Item -LiteralPath $settings -Destination $dir
}

$shell = New-Object -ComObject WScript.Shell
foreach ($place in 'Desktop', 'Programs') {
    $link = $shell.CreateShortcut((Join-Path ([Environment]::GetFolderPath($place)) 'Virtual Joystick.lnk'))
    $link.TargetPath = "$dir\virtual-joystick.exe"
    $link.WorkingDirectory = $dir
    $link.Description = 'Virtual game controller'
    $link.Save()
}
"Installed in $dir"
