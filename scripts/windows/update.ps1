# Lets a debug build update itself to a made-up version 9.0.0. Only for GitHub's computer: it uses the
# settings folder of the person, and changes the version in Cargo.toml for a moment.
#   good      the new version runs in the place of the old one
#   changed   the file is not the one that was signed: the old version stays
#   crash     the new version ends at once: the old version comes back
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'this would touch your own settings' }
$PSNativeCommandUseErrorActionPreference = $true
# With a letter that is not in every code page, as in the names of many people.
$work = Join-Path $env:RUNNER_TEMP '업데이트 시험'
$data = "$env:APPDATA\DotCrew"
New-Item -ItemType Directory -Force $work | Out-Null

cargo build --locked --bin dotcrew --example sign_update
Copy-Item target/debug/dotcrew.exe "$work/old.exe"
$own = (& "$work/old.exe" --version | Out-String).Trim()
$toml = [IO.File]::ReadAllText("$PWD/Cargo.toml"); $lock = [IO.File]::ReadAllText("$PWD/Cargo.lock")
try {
    [IO.File]::WriteAllText("$PWD/Cargo.toml", ([regex]'(?m)^version = ".*?"').Replace($toml, 'version = "9.0.0"', 1))
    cargo build --bin dotcrew
    Copy-Item target/debug/dotcrew.exe "$work/good.exe"
}
finally {
    [IO.File]::WriteAllText("$PWD/Cargo.toml", $toml); [IO.File]::WriteAllText("$PWD/Cargo.lock", $lock)
    # The next steps use the real version again.
    Copy-Item "$work/old.exe" target/debug/dotcrew.exe -Force
}
Copy-Item "$work/good.exe" "$work/changed.exe"
'fn main() { if std::env::args().nth(1).as_deref() == Some("--version") { println!("9.0.0") } else { std::process::exit(3) } }' | Set-Content "$work/crash.rs"
rustc -o "$work/crash.exe" "$work/crash.rs"
$sign = Resolve-Path target/debug/examples/sign_update.exe
$key = (& $sign new-key "$work/key" | Out-String).Trim()
# For setup.ps1.
$key | Set-Content "$work/public"
'{"version": "9.0.0", "windows": {"ko": ["a"], "en": ["a"]}}' | Set-Content "$work/notes.json"

function Until($what, $check) {
    foreach ($i in 1..120) { if (& $check) { Write-Host "ok: $what"; return }; Start-Sleep -Milliseconds 500 }
    Get-ChildItem -Recurse $data, "$work/apps-$case" | ForEach-Object { Write-Host $_.FullName }
    Get-Content "$work/log-$case.txt" | Write-Host
    throw "not ok: $what"
}

foreach ($case in 'good', 'changed', 'crash') {
    $apps = "$work/apps-$case"; $web = "$work/web-$case"; $zip = "$web/DotCrew-9.0.0-windows.zip"
    New-Item -ItemType Directory -Force $apps, $web, "$work/pack-$case" | Out-Null
    if (Test-Path $data) { Remove-Item -Recurse -Force $data }
    New-Item -ItemType Directory $data | Out-Null
    [IO.File]::WriteAllText("$data\settings.json", '{"claude_limits": false}')
    Copy-Item "$work/old.exe" "$apps/DotCrew.exe"
    Copy-Item "$work/$case.exe" "$work/pack-$case/DotCrew.exe"
    Compress-Archive "$work/pack-$case/*" $zip
    $env:DOTCREW_UPDATE_KEY = $key
    & $sign "$work/key" windows 9.0.0 $zip "$work/notes.json" "$web/DotCrew-9.0.0-windows.update"
    if ($case -eq 'changed') { $b = [IO.File]::ReadAllBytes($zip); $b[2000] = $b[2000] -bxor 1; [IO.File]::WriteAllBytes($zip, $b) }
    '[{"tag_name": "v9.0.0", "prerelease": true, "draft": false, "assets": [{"name": "DotCrew-9.0.0-windows.zip"}, {"name": "DotCrew-9.0.0-windows.update"}]}]' | Set-Content "$web/releases.json"
    $env:DOTCREW_UPDATES = ([Uri](Resolve-Path $web).Path).AbsoluteUri
    $app = Start-Process "$apps/DotCrew.exe" -PassThru -RedirectStandardError "$work/log-$case.txt"
    if ($case -eq 'good') {
        Until 'the old version ends' { $app.HasExited }
        Until 'the new version runs and has a window' { Get-Process DotCrew -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -like '*DotCrew' } }
        Until 'and has the place of the old one' { (& "$apps/DotCrew.exe" --version | Out-String).Trim() -eq '9.0.0' }
    }
    else {
        $reason = @{ changed = 'Signature'; crash = 'Start' }[$case]
        Until "${case}: the update stops ($reason)" { (Get-Content -Raw "$work/log-$case.txt") -match "update: $reason" }
        Until "${case}: the old version is in its place" { (Test-Path "$apps/DotCrew.exe") -and (& "$apps/DotCrew.exe" --version | Out-String).Trim() -eq $own }
        if ($app.HasExited) { throw 'the old version ended' }
    }
    Until "${case}: nothing is left over" { @(Get-ChildItem $apps).Count -eq 1 -and -not (Test-Path "$data\update") }
    Get-Process DotCrew -ErrorAction SilentlyContinue | Where-Object { $_.Path -like '*apps-*' } | Stop-Process -Force
    Start-Sleep 2
}
Remove-Item -Recurse -Force $data
