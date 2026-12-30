# Run under PowerShell on a Windows build host. TestInstall is for a clean CI VM.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Executable,
    [switch]$TestInstall
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$exe = (Resolve-Path -LiteralPath $Executable).Path
$versionLine = Select-String -Path "$repo/Cargo.toml" -Pattern '^version = "(\d+\.\d+\.\d+)"$' | Select-Object -First 1
if (!$versionLine) { throw 'Could not determine MSI version from Cargo.toml' }
$version = $versionLine.Matches[0].Groups[1].Value
$expectedHash = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
$out = New-Item -ItemType Directory -Force -Path "$repo/dist"
$msi = Join-Path $out.FullName "RustTop-$version-windows-x64.msi"
$work = New-Item -ItemType Directory -Force -Path "$repo/target/wix"
$wix = Join-Path $work.FullName 'tools/wix.exe'
if (!(Test-Path $wix)) {
    dotnet tool install --tool-path "$work/tools" wix --version 5.0.2
    if ($LASTEXITCODE) { throw 'WiX installation failed' }
}
& $wix build -arch x64 -d "AppVersion=$version" -d "ExePath=$exe" `
    -d "IconPath=$repo/assets/icons/rust_top.ico" -intermediateFolder "$work/obj" `
    -pdbtype none -o $msi "$repo/assets/windows/RustTop.wxs"
if ($LASTEXITCODE -or !(Test-Path $msi)) { throw 'WiX failed to build RustTop' }

if ($TestInstall) {
    $installed = Join-Path $env:ProgramFiles 'RustTop/rust_top.exe'
    $shortcut = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'RustTop.lnk'
    if ($env:RUSTTOP_TEST_RUNNER -ne 'github-hosted' -or (Test-Path $installed) -or (Test-Path $shortcut)) {
        throw 'Install testing requires a clean GitHub-hosted runner'
    }
    function Invoke-RustTopInstaller([string]$Operation) {
        $log = "$work/$Operation.log"
        $p = Start-Process msiexec.exe -Wait -PassThru -ArgumentList "/$Operation `"$msi`" /qn /norestart /L*v `"$log`""
        if ($p.ExitCode -ne 0) {
            Get-Content $log -Tail 35
            throw "msiexec /$Operation returned $($p.ExitCode)"
        }
    }
    Invoke-RustTopInstaller 'i'
    try {
        if ((Get-FileHash $installed).Hash -ne $expectedHash) { throw 'MSI changed the application payload' }
        if (!(Test-Path $shortcut)) { throw 'Start menu shortcut is missing' }
        $link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
        if ($link.TargetPath -ne $installed) { throw 'Start menu shortcut has the wrong target' }
        $reported = & $installed --version
        if ($LASTEXITCODE -or $reported -ne "rust_top $version") { throw "Unexpected version $reported" }
        Write-Output "Installed $reported and verified the shortcut and executable SHA-256 $expectedHash"
    } finally {
        Invoke-RustTopInstaller 'x'
    }
    if ((Test-Path $installed) -or (Test-Path $shortcut)) { throw 'Uninstall left files behind' }
    Write-Output 'Uninstall removed the executable and shortcut'
}
Get-FileHash -LiteralPath $msi -Algorithm SHA256 | Format-List
