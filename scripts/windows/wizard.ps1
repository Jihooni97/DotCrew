# Goes through the finished setup program with the keyboard, and takes pictures. The app runs afterwards.
param([string]$Program)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force pictures | Out-Null
$out = Resolve-Path pictures
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$app = "$env:LOCALAPPDATA\Programs\DotCrew\DotCrew.exe"
function Screen($name) {
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $img = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    [System.Drawing.Graphics]::FromImage($img).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $img.Save("$out/$name.png")
}
function Until($what, $check) {
    foreach ($i in 1..60) { if (& $check) { Write-Host "ok: $what"; return }; Start-Sleep -Milliseconds 500 }
    Screen 'setup-failed'
    throw "not ok: $what"
}
function Wizard { Get-Process | Where-Object { $_.Name -like 'DotCrew-*' -and $_.MainWindowTitle } | Select-Object -First 1 }
# Only after setup has shown what it does, and only to its own window.
function Enter {
    if (-not (New-Object -ComObject WScript.Shell).AppActivate((Wizard).Id)) { throw 'setup is not in front' }
    Start-Sleep 1
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
}
foreach ($lang in 'en', 'ko') {
    Start-Process (Resolve-Path $Program) -ArgumentList "/LANG=$lang"
    Until "setup opens ($lang)" { Wizard }
    Start-Sleep 2
    Screen "setup-$lang-1"
    if (Test-Path $app) { throw 'it installs without being asked' }
    if ($lang -eq 'en') { Get-Process | Where-Object { $_.Name -like 'DotCrew-*' } | Stop-Process -Force; Start-Sleep 2; continue }
    Enter
    Until 'it installs the app' { Test-Path $app }
    Start-Sleep 4
    Screen "setup-$lang-2"
    Enter
}
Until 'the app opens at the end' { Get-Process DotCrew -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -like '*DotCrew' -and $_.Path -eq $app } }
Until 'setup has ended' { -not (Wizard) }
Start-Sleep 2
Screen 'setup-3-app'
Get-Process DotCrew | Stop-Process -Force
