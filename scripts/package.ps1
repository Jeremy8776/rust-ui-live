$ErrorActionPreference = 'Stop'
$projectRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$output = Join-Path $projectRoot '.local\dist\rust-ui-live-windows-x64'
New-Item -ItemType Directory -Path $output -Force | Out-Null
foreach ($binary in @('rust-ui-live.exe', 'rust-ui-live-demo.exe', 'rust-ui-live-iced.exe')) {
    $source = Join-Path $projectRoot "target\debug\$binary"
    if (-not (Test-Path -LiteralPath $source)) { throw "Missing $binary. Build its targeted package first." }
    Copy-Item -LiteralPath $source -Destination (Join-Path $output $binary)
}
Copy-Item -LiteralPath (Join-Path $projectRoot 'examples\egui-preview\live.json') -Destination (Join-Path $output 'live.json')
Copy-Item -LiteralPath (Join-Path $projectRoot 'LICENSE') -Destination (Join-Path $output 'LICENSE')
foreach ($framework in @('egui', 'iced')) {
    $binary = if ($framework -eq 'egui') { 'rust-ui-live-demo.exe' } else { 'rust-ui-live-iced.exe' }
    $launcher = @"
@echo off
if not exist "%~dp0.local" mkdir "%~dp0.local"
echo Save live.json to change the preview. Use rust-ui-live.exe for direct controls.
"%~dp0$binary" --config "%~dp0live.json" --session "%~dp0.local\$framework.session.json" --status-file "%~dp0.local\$framework.status.json"
if errorlevel 1 pause
"@
    [IO.File]::WriteAllText((Join-Path $output "Start-$framework.cmd"), $launcher)
}
$instructions = @'
Rust UI Live - Windows x64 development build

Run Start-egui.cmd or Start-iced.cmd. Edit live.json in your normal editor and save.
The same configuration works in both previews. No Rust installation is needed for these binaries.

Direct controls, from this extracted folder:
  .\rust-ui-live.exe inspect --session .local\egui.session.json
  .\rust-ui-live.exe preview --session .local\egui.session.json --revision 1 --set sidebar_width=200

Use the actual revision returned by inspect. Commands: describe, inspect, preview, undo, revert, save, close.
Preview changes are temporary until save. Close requires a clean preview.

Session manifests contain a local access token. Keep them private. A normal close removes its manifest.
After a crash, remove a stale manifest only after checking the named process is no longer running.

These are tested development binaries, not a signed installer or a stability guarantee.
Ordinary Rust source changes still require compilation; the repository includes a source-save rebuild runner.
Repository and integration guide: https://github.com/Jeremy8776/rust-ui-live
'@
[IO.File]::WriteAllText((Join-Path $output 'START HERE.txt'), $instructions)
& python (Join-Path $PSScriptRoot 'notices.py') (Join-Path $output 'third-party')
if ($LASTEXITCODE -ne 0) { throw 'Dependency notice collection failed' }
$files = Get-ChildItem -LiteralPath $output -File | Select-Object -ExpandProperty FullName
$files = @($files) + @(Join-Path $output 'third-party')
$zip = "$output.zip"
Compress-Archive -LiteralPath $files -DestinationPath $zip -Force
$hash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
[IO.File]::WriteAllText("$zip.sha256", "$hash  $([IO.Path]::GetFileName($zip))`n")
Write-Output $zip
