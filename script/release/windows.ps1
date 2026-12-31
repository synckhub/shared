# SPDX-License-Identifier: Apache-2.0
#Requires -Version 7.3
# Build the Windows installer of the app in whose repository this runs. -Unsigned makes one to try an update before
# a release. A release does it on two computers: -Only compile puts the programs
# in -Programs, and -Only pack signs them and packs the installer.
param(
    [string]$Destination,
    [string]$Programs,
    [ValidateSet('compile', 'pack')][string]$Only,
    [switch]$Unsigned
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if ($Only -and -not $Programs) { throw '-Only needs -Programs.' }
if ($Only -ne 'compile') {
    if (-not $Destination) { throw 'Name a -Destination for the installer.' }
    $Destination = (New-Item -ItemType Directory -Path $Destination -Force).FullName
}
if ($Programs) { $Programs = (New-Item -ItemType Directory -Path $Programs -Force).FullName }
$folder = (Get-Item apps/*/app.json).Directory
$about = Get-Content "$folder/app.json" -Raw | ConvertFrom-Json
$App = $about.package
$manifest = Get-Content Cargo.toml -Raw
if ($manifest -notmatch '(?m)^version = "(\d+\.\d+\.\d+)"') { throw "No version in Cargo.toml." }
$version = $Matches[1]
$installer = "$($about.installer)-$version-windows-setup"

$work = Join-Path ([IO.Path]::GetTempPath()) ("app-release-" + [guid]::NewGuid())
$payload = if ($Programs) { $Programs } else { Join-Path $work 'payload' }
New-Item -ItemType Directory -Path $work, $payload -Force | Out-Null
try {
    if ($Only -ne 'pack') {
        if (-not $env:APP_UPDATE_PUBLIC_KEY) { throw 'Set APP_UPDATE_PUBLIC_KEY, or the app will not update itself.' }
        $env:CARGO_BUILD_TARGET = 'x86_64-pc-windows-msvc'
        $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
        # Bytes as Python wrote them: PowerShell would re-encode piped text.
        $notices = Start-Process python -ArgumentList "`"$PSScriptRoot/notices.py`"" -NoNewWindow -Wait -PassThru `
            -RedirectStandardOutput (Join-Path $payload 'Third-Party Notices.txt')
        if ($notices.ExitCode -ne 0) { throw 'Could not collect the third-party licences.' }
        cargo build --locked --release -p $App --bin $App
        Copy-Item -LiteralPath "$target/$env:CARGO_BUILD_TARGET/release/$App.exe" -Destination $payload
        if ($about.command) {
            # Its command, for agents and scripts, in a folder of its own: the app may have that name.
            cargo build --locked --release -p $about.command.package
            New-Item -ItemType Directory -Path "$payload/bin" -Force | Out-Null
            Copy-Item -LiteralPath "$target/$env:CARGO_BUILD_TARGET/release/$($about.command.package).exe" `
                -Destination "$payload/bin/$($about.command.name).exe"
        }
    }
    if ($Only -eq 'compile') { return }

    $setup = Join-Path $work 'InnoSetup.exe'
    Invoke-WebRequest -OutFile $setup `
        -Uri 'https://github.com/jrsoftware/issrc/releases/download/is-6_7_1/innosetup-6.7.1.exe'
    if ((Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash -ne
        '4d11e8050b6185e0d49bd9e8cc661a7a59f44959a621d31d11033124c4e8a7b0') {
        throw 'The Inno Setup download is not the expected file.'
    }
    $inno = Join-Path $work 'Inno'
    $installed = Start-Process $setup -Wait -PassThru -ArgumentList `
        "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER /PORTABLE=1 /DIR=`"$inno`""
    if ($installed.ExitCode -ne 0) { throw 'Could not install Inno Setup.' }

    $options = @("/DApp=$App", "/DName=$($about.name)", "/DFullName=$($about.'full-name')", "/DId=$($about.identifier)",
        "/DSite=$($about.site)", "/DRoot=$PWD", "/DFolder=$($folder.FullName)", "/DVersion=$version", "/DInput=$payload", "/DOutput=$Destination", "/DInstaller=$installer")
    if (-not $Unsigned) {
        foreach ($program in Get-ChildItem -LiteralPath $payload -Recurse -Filter *.exe) {
            & "$PSScriptRoot/sign-windows.ps1" -FilePath $program.FullName
        }
        # Inno signs its uninstaller and the finished installer with this.
        $options += '/DSigned', ('/SArtifact=pwsh -NoProfile -NonInteractive -File $q' +
            "$PSScriptRoot\sign-windows.ps1" + '$q -FilePath $f')
    }
    & "$inno\ISCC.exe" @options "$PSScriptRoot\setup.iss"
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force
}
$image = Join-Path $Destination "$installer.exe"
if (-not $Unsigned -and (Get-AuthenticodeSignature -LiteralPath $image).Status -ne 'Valid') {
    throw 'The installer has no valid signature.'
}
$image
