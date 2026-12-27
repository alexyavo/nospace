# Builds nospace, installs it for the current user, (re)starts it, and checks that it works.
# Usage: powershell -ExecutionPolicy Bypass -File windows\install-nospace.ps1 [-NoStart]
param([switch]$NoStart)
$ErrorActionPreference = 'Stop'

$target = Join-Path $env:LOCALAPPDATA 'Programs\nospace'
$app = Join-Path $target 'nospace-app.exe'
$cli = Join-Path $target 'nospace.exe'

Push-Location $PSScriptRoot
try {
    cargo build --release --bins
    if ($LASTEXITCODE -ne 0) { throw 'The build has failed' }
} finally {
    Pop-Location
}
$built = Join-Path $PSScriptRoot 'target\release'

# Start-Process, because PowerShell doesn't wait for programs without a console
$quit = Start-Process (Join-Path $built 'nospace-app.exe') '--quit' -Wait -PassThru
if ($quit.ExitCode -ne 0) { throw 'The running nospace does not stop' }

New-Item -ItemType Directory -Force $target | Out-Null
# The watchdog of the previous version exits a moment later than nospace itself
for ($i = 0; ; $i++) {
    try {
        Copy-Item (Join-Path $built 'nospace-app.exe'), (Join-Path $built 'nospace.exe') $target -Force
        break
    } catch {
        if ($i -ge 20) { throw }
        Start-Sleep -Milliseconds 100
    }
}

# Through .NET rather than setx, which cuts long values. Unexpanded, so that %VARIABLES% in PATH survive
$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
$path = [string]$key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
if (($path -split ';') -notcontains $target) {
    $key.SetValue('Path', (($path.TrimEnd(';'), $target) -ne '' -join ';'), 'ExpandString')
    # Tells the running programs about the change
    [Environment]::SetEnvironmentVariable('NOSPACE_INSTALL', $null, 'User')
    Write-Host "Added $target to PATH. Restart your terminals to use the 'nospace' command"
}
$key.Close()

$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'nospace.lnk'))
$shortcut.TargetPath = $app
$shortcut.Save()

if ($NoStart) { Write-Host "Installed to $target"; exit }

# Through Explorer, so that nospace doesn't belong to this terminal
explorer.exe $app
# The CLI prints errors until nospace is ready. Windows PowerShell would stop on them
$ErrorActionPreference = 'Continue'
$expected = (& $cli --version | Select-Object -First 1) -replace '^.*: ', ''
for ($i = 0; $i -lt 50; $i++) {
    Start-Sleep -Milliseconds 200
    & $cli list-workspaces --focused 2>$null | Out-Null
    if ($LASTEXITCODE -eq 0) {
        $running = (& $cli --version | Select-Object -Last 1) -replace '^.*: ', ''
        if ($running -ne $expected) { throw "The running version is $running instead of $expected" }
        Write-Host "nospace $running is installed to $target and running"
        exit
    }
}
throw "nospace doesn't respond. See $env:LOCALAPPDATA\nospace\nospace.log"
