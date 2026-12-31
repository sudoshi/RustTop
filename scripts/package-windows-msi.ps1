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
    $state = Join-Path $env:ProgramFiles 'RustTop/AgentState'
    $shortcut = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'RustTop.lnk'
    if ($env:RUSTTOP_TEST_RUNNER -ne 'github-hosted' -or (Test-Path $installed) -or (Test-Path $shortcut) -or (Test-Path $state) -or
        (Get-Service -Name RustTopLan -ErrorAction SilentlyContinue)) {
        throw 'Install testing requires a clean GitHub-hosted runner'
    }
    function Invoke-RustTopInstaller([string]$Operation, [string]$Package) {
        $log = "$work/$Operation.log"
        $p = Start-Process msiexec.exe -Wait -PassThru -ArgumentList "/$Operation `"$Package`" /qn /norestart /L*v `"$log`""
        if ($p.ExitCode -ne 0) {
            Get-Content $log -Tail 35
            throw "msiexec /$Operation returned $($p.ExitCode)"
        }
    }
    $activePackage = $msi
    Invoke-RustTopInstaller 'i' $msi
    try {
        if ((Get-FileHash $installed).Hash -ne $expectedHash) { throw 'MSI changed the application payload' }
        if (!(Test-Path $shortcut)) { throw 'Start menu shortcut is missing' }
        $link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
        if ($link.TargetPath -ne $installed) { throw 'Start menu shortcut has the wrong target' }
        $reported = & $installed --version
        if ($LASTEXITCODE -or $reported -ne "rust_top $version") { throw "Unexpected version $reported" }
        $folder = (New-Object -ComObject Shell.Application).Namespace((Split-Path $shortcut))
        $item = $folder.ParseName((Split-Path -Leaf $shortcut))
        if ($item.ExtendedProperty('System.AppUserModel.ID') -ne 'io.github.sudoshi.RustTop') {
            throw 'Shortcut application identifier does not match the notification sender'
        }
        $summary = & $installed --no-gpu --summary
        if ($LASTEXITCODE -or !($summary -match '^Memory:')) { throw 'Installed text summary failed' }
        $service = Get-CimInstance Win32_Service -Filter "Name='RustTopLan'"
        if ($service.StartMode -ne 'Manual' -or $service.State -ne 'Stopped' -or
            $service.StartName -ne 'NT AUTHORITY\LocalService') { throw 'Unexpected initial service configuration' }
        python "$PSScriptRoot/check-lan.py" $installed
        if ($LASTEXITCODE) { throw 'Installed LAN user agent test failed' }
        python "$PSScriptRoot/check-lan.py" $installed --service
        if ($LASTEXITCODE) { throw 'Installed LAN service test failed' }
        if (!(Test-Path "$state/settings.bin")) { throw 'Missing service settings' }
        if (!(Get-Acl $state).AreAccessRulesProtected) { throw 'Service folder ACL inherited' }
        (Get-Service RustTopLan).WaitForStatus('Stopped', [TimeSpan]::FromSeconds(15))
        if ((Get-Service RustTopLan).StartType -ne 'Manual') { throw 'Sharing still enabled at boot' }
        Write-Output 'MSI_LAN tested opt-in LocalService, user pairing, readings, revocation and stop'
        $cfg = Join-Path $work.FullName 'installer.toml'
        $app = Start-Process -FilePath $installed -ArgumentList @('--config', ('"' + $cfg + '"'), '--no-gpu') -PassThru
        try {
            $ready = $false
            for ($attempt = 0; $attempt -lt 70; $attempt++) {
                Start-Sleep -Milliseconds 500
                $app.Refresh()
                if ($app.HasExited) { throw 'Installed app exited before opening a window' }
                if ($app.MainWindowHandle -ne [IntPtr]::Zero -and $app.MainWindowTitle -eq 'RustTop' -and $app.Responding) {
                    $ready = $true
                    break
                }
            }
            if (!$ready) { throw 'Installed app did not open a responsive dashboard' }
            Start-Sleep -Seconds 4
            $app.Refresh()
            if (!$app.Responding -or !$app.CloseMainWindow() -or !$app.WaitForExit(15000) -or $app.ExitCode -ne 0) {
                throw 'Installed window failed to close normally'
            }
            Write-Output 'MSI_WINDOW verified notification ID, text summary, responsive window and normal close'
        } finally {
            if (!$app.HasExited) { $app.Kill(); $app.WaitForExit() }
        }
        Write-Output "Installed $reported and verified the shortcut and executable SHA-256 $expectedHash"

        # Exercise a major upgrade with the same payload and a newer MSI
        # version. This synthetic package never goes into dist.
        $prior = [version]$version
        $next = "$($prior.Major).$($prior.Minor).$($prior.Build + 1)"
        $upgrade = Join-Path $work.FullName 'upgrade-test.msi'
        & $wix build -arch x64 -d "AppVersion=$next" -d "ExePath=$exe" `
            -d "IconPath=$repo/assets/icons/rust_top.ico" -intermediateFolder "$work/upgrade" `
            -pdbtype none -o $upgrade "$repo/assets/windows/RustTop.wxs"
        if ($LASTEXITCODE) { throw 'Could not build upgrade test package' }
        $beforeUpgrade = (Get-FileHash -LiteralPath "$state/settings.bin").Hash
        Invoke-RustTopInstaller 'i' $upgrade
        $activePackage = $upgrade
        if ((Get-FileHash -LiteralPath "$state/settings.bin").Hash -ne $beforeUpgrade -or
            !(Get-Acl $state).AreAccessRulesProtected) { throw 'MSI upgrade lost service state or its ACL' }
        $after = & $installed agent --system status
        if ($LASTEXITCODE -or !($after -match '1 viewer\(s\)') -or
            (Get-Service RustTopLan).StartType -ne 'Manual' -or (Get-Service RustTopLan).Status -ne 'Stopped') {
            throw 'MSI upgrade lost the viewer or enabled sharing'
        }
        Write-Output 'MSI_UPGRADE preserved the saved service viewer, permissions and opt-out'
    } finally {
        Invoke-RustTopInstaller 'x' $activePackage
    }
    if ((Test-Path $installed) -or (Test-Path $shortcut) -or (Test-Path "$state/settings.bin") -or
        (Get-Service -Name RustTopLan -ErrorAction SilentlyContinue)) { throw 'Uninstall left files or service behind' }
    Write-Output 'Uninstall removed the executable and shortcut'
}
Get-FileHash -LiteralPath $msi -Algorithm SHA256 | Format-List
