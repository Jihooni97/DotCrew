# Pictures of every page with made-up sessions, for looking at the Windows version without a PC.
$ErrorActionPreference = 'Stop'
$app = Resolve-Path target/debug/dotcrew.exe
New-Item -ItemType Directory -Force pictures, "$env:APPDATA/DotCrew" | Out-Null
$out = Resolve-Path pictures
$env:DOTCREW_DEMO = '1'
foreach ($lang in 'Ko', 'En') {
    Set-Content "$env:APPDATA/DotCrew/settings.json" "{`"language`": `"$lang`"}"
    $running = foreach ($page in 'sessions', 'usage', 'stats', 'tools', 'settings') {
        $env:DOTCREW_TAB = $page
        Start-Process $app -ArgumentList '--screenshot', "$out/$page-$lang.png" -PassThru -NoNewWindow
    }
    $running | Wait-Process -Timeout 120
}
$env:DOTCREW_TAB = 'sessions'
$env:DOTCREW_DEMO = 'update'
Start-Process $app -ArgumentList '--screenshot', "$out/new-version.png" -Wait -NoNewWindow
& $app --screenshot-card "$out/taskbar-icon.png"
Remove-Item "$env:APPDATA/DotCrew/settings.json"
$made = (Get-ChildItem $out -Filter *.png).Count
if ($made -ne 12) { throw "only $made of 12 pictures" }
