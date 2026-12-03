param(
    [ValidateSet('rust-ui-live-demo', 'rust-ui-live-iced')]
    [string]$Package = 'rust-ui-live-demo',
    [string]$Config
)
$ErrorActionPreference = 'Stop'
$projectRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$localDirectory = Join-Path $projectRoot '.local'
$runDirectory = Join-Path $localDirectory 'run'
New-Item -ItemType Directory -Path $runDirectory -Force | Out-Null
if (-not $Config) {
    $Config = Join-Path $localDirectory 'live.json'
    if (-not (Test-Path -LiteralPath $Config)) {
        Copy-Item -LiteralPath (Join-Path $projectRoot 'examples\egui-preview\live.json') -Destination $Config
    }
}
$Config = [IO.Path]::GetFullPath($Config)
$statusPath = Join-Path $localDirectory "$Package.status.json"
$sessionPath = Join-Path $localDirectory "$Package.session.json"
$stopPath = Join-Path $localDirectory "$Package.stop"
$logPath = Join-Path $localDirectory "$Package.build.log"
$previewProcess = $null
$liveExe = $null
$pendingBuild = $false

function Get-SourceStamp {
    $files = @()
    foreach ($directory in @('crates', 'examples')) {
        $files += Get-ChildItem -LiteralPath (Join-Path $projectRoot $directory) -Recurse -File |
            Where-Object { $_.Extension -in @('.rs', '.toml') }
    }
    $files += Get-Item -LiteralPath (Join-Path $projectRoot 'Cargo.toml')
    $files += Get-Item -LiteralPath (Join-Path $projectRoot 'crates\sample\defaults.json')
    return (($files | Sort-Object FullName | ForEach-Object { "$($_.FullName):$($_.LastWriteTimeUtc.Ticks):$($_.Length)" }) -join '|')
}

function Get-PreviewStatus {
    if (Test-Path -LiteralPath $statusPath) {
        try { return Get-Content -LiteralPath $statusPath -Raw | ConvertFrom-Json } catch { return $null }
    }
    return $null
}

function Stop-Preview {
    if ($previewProcess -and -not $previewProcess.HasExited) {
        # Ask the app to close through its own API, without driving the window.
        $inspection = & (Join-Path $projectRoot 'target\debug\rust-ui-live.exe') inspect --session $sessionPath
        if ($LASTEXITCODE -ne 0) { Write-Host 'Cannot inspect the owned preview; leaving it running.'; return $false }
        $current = $inspection | ConvertFrom-Json
        & (Join-Path $projectRoot 'target\debug\rust-ui-live.exe') close --session $sessionPath --revision $current.state.revision | Out-Null
        if ($LASTEXITCODE -ne 0) { Write-Host 'Save or revert the pending preview before replacing it.'; return $false }
        if (-not $previewProcess.WaitForExit(3000)) { Stop-Process -Id $previewProcess.Id }
        if (Test-Path -LiteralPath $sessionPath) {
            $manifest = Get-Content -LiteralPath $sessionPath -Raw | ConvertFrom-Json
            if ($manifest.pid -eq $previewProcess.Id) { Remove-Item -LiteralPath $sessionPath }
        }
    }
    return $true
}

function Start-Preview {
    if (-not (Stop-Preview)) { return $false }
    if ($liveExe -and (Test-Path -LiteralPath $liveExe)) {
        if ([IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($liveExe)) -ne $runDirectory) { throw 'Unexpected live executable path' }
        Remove-Item -LiteralPath $liveExe
    }
    $script:liveExe = Join-Path $runDirectory "$Package-$([DateTime]::UtcNow.Ticks).exe"
    Copy-Item -LiteralPath (Join-Path $projectRoot "target\debug\$Package.exe") -Destination $liveExe
    # Quotes preserve chosen paths containing spaces; all arguments are local paths.
    $arguments = @('--config', "`"$Config`"", '--status-file', "`"$statusPath`"", '--session', "`"$sessionPath`"", '--restore-state', "`"$statusPath`"")
    $script:previewProcess = Start-Process -FilePath $liveExe -ArgumentList $arguments -WorkingDirectory $projectRoot -WindowStyle Hidden -PassThru
    Write-Host "Preview running. Source saves rebuild; presentation saves reload. Status: $statusPath"
    return $true
}

function Build-Preview {
    Write-Host "Building $Package with eight jobs..."
    Push-Location $projectRoot
    try {
        & cargo build -p rust-ui-live --locked -j 8 *> $logPath
        if ($LASTEXITCODE -ne 0) { Write-Host "CLI build failed; previous preview kept. See $logPath"; return $false }
        & cargo build -p $Package --locked -j 8 *>> $logPath
        if ($LASTEXITCODE -ne 0) { Write-Host "Build failed; previous preview kept. See $logPath"; return $false }
    } finally { Pop-Location }
    return $true
}

if (Test-Path -LiteralPath $sessionPath) { throw "A session manifest already exists at $sessionPath. Close that preview or choose another run before starting this watcher." }
if (Test-Path -LiteralPath $stopPath) { Remove-Item -LiteralPath $stopPath }
try {
    if (-not (Build-Preview)) { throw "Initial build failed. See $logPath" }
    if (-not (Start-Preview)) { throw 'Cannot start the initial preview' }
    $lastStamp = Get-SourceStamp
    while (-not (Test-Path -LiteralPath $stopPath)) {
        Start-Sleep -Milliseconds 400
        $currentStamp = Get-SourceStamp
        if ($currentStamp -ne $lastStamp) {
            Start-Sleep -Milliseconds 300
            $lastStamp = Get-SourceStamp
            $pendingBuild = Build-Preview
        }
        if ($pendingBuild) {
            $currentStatus = Get-PreviewStatus
            if ($currentStatus -and $currentStatus.dirty) {
                # Never discard an unsaved preview to replace the executable.
                continue
            }
            if (Start-Preview) { $pendingBuild = $false }
        }
    }
} finally {
    $stopped = Stop-Preview
    if ($stopped -and $liveExe -and (Test-Path -LiteralPath $liveExe)) {
        if ([IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($liveExe)) -ne $runDirectory) { throw 'Unexpected live executable path' }
        Remove-Item -LiteralPath $liveExe
    }
    Write-Host 'Source watcher stopped.'
}
