# Installs, updates and removes DotCrew with its setup program. Only for GitHub's computer: it uses the
# settings of the person. Run it after update.ps1, which leaves the programs and updates to try.
#   1  a copy of 0.1.3 from the zip runs, starts at login, and gets the limits of Claude: setup takes over
#   2  "Update now" works in the installed place, and the list of apps shows the new version
#   3  setup runs while the app does; an update that fails leaves everything as it was
#   4  removing it leaves nothing but the settings
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'this would touch your own settings' }
$work = Join-Path $env:RUNNER_TEMP '업데이트 시험'
$data = "$env:APPDATA\DotCrew"
$home1 = "$env:LOCALAPPDATA\Programs\DotCrew"
$listed = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Jihooni97.DotCrew_is1'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$link = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\DotCrew.lnk"
$claude = "$env:USERPROFILE\.claude\settings.json"
$own = (& "$work/old.exe" --version | Out-String).Trim()

function Until($what, $check) {
    foreach ($i in 1..120) { if (& $check) { Write-Host "ok: $what"; return }; Start-Sleep -Milliseconds 500 }
    Get-Process DotCrew* -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "$($_.Id) $($_.Path)" }
    Get-ItemProperty $listed, $run -ErrorAction SilentlyContinue | Out-String | Write-Host
    Get-ChildItem -Recurse "$env:LOCALAPPDATA\Programs\DotCrew*", $data -ErrorAction SilentlyContinue | ForEach-Object { Write-Host $_.FullName }
    Get-ChildItem "$work/*.log", "$work/run-*.txt" -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "== $_"; Get-Content $_ -Tail 40 | Write-Host }
    throw "not ok: $what"
}
function Install($log) {
    $p = Start-Process "$work/setup-try.exe" -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', "/LOG=`"$work\$log.log`"" -PassThru
    if (-not $p.WaitForExit(120000)) { $p.Kill(); throw 'setup does not end' }
    if ($p.ExitCode -ne 0) { Get-Content "$work\$log.log" | Write-Host; throw "setup: $($p.ExitCode)" }
}
function Is($file) { (& $file --version | Out-String).Trim() }
function Shown { (Get-ItemProperty $listed -ErrorAction SilentlyContinue).DisplayVersion }
function AtLogin { (Get-ItemProperty $run -ErrorAction SilentlyContinue).DotCrew }
function Said($log, $what) { (Get-Content -Raw "$work\$log.log") -match $what }
function Window($where) { Get-Process DotCrew -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$where*" -and $_.MainWindowTitle -like '*DotCrew' } }

# The program that is tried, in a setup program of its own.
New-Item -ItemType Directory -Force "$work/from", "$work/loose", $data, "$env:USERPROFILE\.claude" | Out-Null
Copy-Item "$work/old.exe" "$work/from/DotCrew.exe"
Copy-Item scripts/windows/README.txt "$work/from/README.txt"
foreach ($f in 'LICENSE.txt', 'LICENSES.txt') { Copy-Item LICENSE "$work/from/$f" }
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" /Q "/DVersion=$own" "/DFrom=$work\from" "/O$work" /Fsetup-try scripts\windows\setup.iss
if ($LASTEXITCODE) { throw 'no setup program' }
Remove-Item Env:DOTCREW_UPDATES -ErrorAction SilentlyContinue

# 1
Invoke-WebRequest https://github.com/Jihooni97/DotCrew/releases/download/v0.1.3-windows-trial/DotCrew-0.1.3-windows-trial.zip -OutFile "$work/0.1.3.zip"
Expand-Archive "$work/0.1.3.zip" "$work/loose" -Force
[IO.File]::WriteAllText("$data\settings.json", '{"language": "Ko", "claude_limits": false, "look_for_updates": false, "launch_at_login": true}')
# A new computer may not have this key yet.
if (-not (Test-Path $run)) { New-Item $run | Out-Null }
Set-ItemProperty $run DotCrew "`"$work\loose\DotCrew.exe`""
[IO.File]::WriteAllText($claude, '{"model": "opus", "statusLine": {"type": "command", "command": "echo mine"}}')
Start-Process "$work/loose/DotCrew.exe" -ArgumentList '--connect-claude' -Wait
if ((Get-Content -Raw $claude) -notmatch 'loose') { throw 'the old copy is not connected' }
Start-Process "$work/loose/DotCrew.exe"
Until 'a copy of 0.1.3 runs' { Window "$work\loose" }
Install one
Until 'setup ended it' { -not (Get-Process DotCrew -ErrorAction SilentlyContinue) }
Until 'the app is in its place' { (Is "$home1\DotCrew.exe") -eq $own -and (Test-Path $link) -and (Shown) -eq $own }
Start-Process $link
Until 'it runs from the start menu' { Window $home1 }
Until 'it starts at login now, and not the old copy' { (AtLogin) -eq "`"$home1\DotCrew.exe`"" }
Until 'and gets the limits of Claude' { $c = Get-Content -Raw $claude; $c -match 'Programs' -and $c -notmatch 'loose' -and $c -match 'echo mine' }

# 2
Install two
if (-not (Said two 'quit by itself')) { throw 'the app did not quit when asked' }
Write-Host 'ok: the app quits when setup asks'
[IO.File]::WriteAllText("$data\settings.json", '{"language": "Ko", "claude_limits": false, "launch_at_login": true}')
$env:DOTCREW_UPDATE_KEY = (Get-Content -Raw "$work/public").Trim()
$env:DOTCREW_UPDATES = ([Uri](Resolve-Path "$work/web-good").Path).AbsoluteUri
Start-Process "$home1\DotCrew.exe" -RedirectStandardError "$work/run-good.txt"
Until 'an update takes its place' { (Test-Path "$home1\DotCrew.exe") -and (Is "$home1\DotCrew.exe") -eq '9.0.0' -and (Window $home1) }
Until 'the list of apps shows the new version' { (Shown) -eq '9.0.0' }
Until 'and nothing is left over' { -not (Test-Path "$home1\DotCrew-*.exe") }

# 3
Install three
Until 'setup puts its own version back' { (Is "$home1\DotCrew.exe") -eq $own -and (Shown) -eq $own }
Remove-Item "$data\update*" -Recurse -Force -ErrorAction SilentlyContinue
$env:DOTCREW_UPDATES = ([Uri](Resolve-Path "$work/web-crash").Path).AbsoluteUri
Start-Process "$home1\DotCrew.exe" -RedirectStandardError "$work/run-crash.txt"
Until 'an update that does not start stops' { (Get-Content -Raw "$work/run-crash.txt") -match 'update: Start' }
Until 'and the installed version is back' { (Test-Path "$home1\DotCrew.exe") -and (Is "$home1\DotCrew.exe") -eq $own -and (Shown) -eq $own -and (Window $home1) }

# 4
Start-Process "$home1\DotCrew.exe" -ArgumentList '--connect-asks' -Wait
if ((Get-Content -Raw $claude) -notmatch 'PermissionRequest') { throw 'the permission questions are not connected' }
Start-Process "$home1\unins000.exe" -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', "/LOG=`"$work\gone.log`""
Until 'removing it ends it' { -not (Get-Process DotCrew -ErrorAction SilentlyContinue) }
Until 'its folder, the start menu and the list of apps are clean' { -not (Test-Path $home1) -and -not (Test-Path $link) -and -not (Test-Path $listed) }
Until 'it no longer starts at login' { -not (AtLogin) }
Until 'Windows forgets its name' { -not (Test-Path 'HKCU:\Software\Classes\AppUserModelId\Jihooni97.DotCrew') }
Until 'the status line of Claude Code is as before' { $c = Get-Content -Raw $claude | ConvertFrom-Json; $c.statusLine.command -eq 'echo mine' -and $c.model -eq 'opus' }
Until 'and it keeps its permission questions' { (Get-Content -Raw $claude) -notmatch 'PermissionRequest|DotCrew' }
Until 'the settings are still there' { Test-Path "$data\settings.json" }
Remove-Item -Recurse -Force $data, $claude
