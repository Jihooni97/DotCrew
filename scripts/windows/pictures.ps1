# Pictures of every page with made-up sessions, for looking at the Windows version without a PC.
$ErrorActionPreference = 'Stop'
$app = Resolve-Path target/debug/dotcrew.exe
New-Item -ItemType Directory -Force pictures, "$env:APPDATA/DotCrew" | Out-Null
$out = Resolve-Path pictures
# On some of GitHub's computers a window waits a quarter of a second for each picture on the screen and does nothing
# meanwhile, so several of them can wait at the same time. Each keeps the variables with which it was started.
$running = @()
function Wait-Until($most) { while (@($script:running | Where-Object { -not $_.HasExited }).Count -gt $most) { Start-Sleep -Milliseconds 100 } }
function Shoot($name) {
    Wait-Until 4
    $script:running += Start-Process $app -ArgumentList '--screenshot', "$out/$name.png" -PassThru -NoNewWindow
}
$env:DOTCREW_DEMO = '1'
foreach ($lang in 'Ko', 'En') {
    Set-Content "$env:APPDATA/DotCrew/settings.json" "{`"language`": `"$lang`"}"
    foreach ($page in 'sessions', 'usage', 'stats', 'tools', 'settings') {
        $env:DOTCREW_TAB = $page
        Shoot "$page-$lang"
    }
    # The other kinds of settings.
    $env:DOTCREW_TAB = 'settings'
    foreach ($kind in 'list', 'chat', 'tell', 'app') {
        $env:DOTCREW_KIND = $kind
        Shoot "settings-$kind-$lang"
    }
    Remove-Item Env:DOTCREW_KIND
    $env:DOTCREW_TAB = 'sessions'
    foreach ($scene in @{ guide = '1'; 'guide-notes' = '2'; 'guide-answers' = '3'; 'guide-icon' = '4'; 'guide-chat' = '5' }.GetEnumerator()) {
        $env:DOTCREW_GUIDE = $scene.Value
        Shoot "$($scene.Key)-$lang"
    }
    Remove-Item Env:DOTCREW_GUIDE
    # A chat with a question in it.
    $env:DOTCREW_DEMO = 'ask'
    $env:DOTCREW_SEND = '1'
    $env:DOTCREW_CHAT = 'demo-payment-server-3'
    $env:DOTCREW_SAYINGS = 'Run the tests|Commit this'
    Shoot "chat-$lang"
    Remove-Item Env:DOTCREW_SEND, Env:DOTCREW_SAYINGS
    $env:DOTCREW_DEMO = '1'
    $env:DOTCREW_EDITS = '1'
    Shoot "changes-$lang"
    Remove-Item Env:DOTCREW_EDITS
    # What the session is to do next, halted by an error.
    $env:DOTCREW_SEND = '1'
    $env:DOTCREW_LINE = 'failed'
    $env:DOTCREW_CHAT = 'demo-payment-server-7'
    Shoot "queue-$lang"
    # And waiting for a limit.
    $env:DOTCREW_LINE = 'waits'
    Shoot "waiting-$lang"
    Remove-Item Env:DOTCREW_LINE
    # With a terminal beside it, and with the browser.
    $env:DOTCREW_SIDE_ALL = '1'
    foreach ($side in 'shell', 'web', 'info', 'notes', 'note') {
        $env:DOTCREW_SIDE = $side
        Shoot "side-$side-$lang"
    }
    Remove-Item Env:DOTCREW_SIDE, Env:DOTCREW_SIDE_ALL
    # The other colours.
    foreach ($theme in 'Ink', 'Night', 'Paper') {
        $env:DOTCREW_THEME = $theme
        Shoot "chat-$theme-$lang"
    }
    Remove-Item Env:DOTCREW_CHAT, Env:DOTCREW_SEND
    $env:DOTCREW_TAB = 'settings'
    Shoot "settings-Paper-$lang"
    $env:DOTCREW_TAB = 'sessions'
    Remove-Item Env:DOTCREW_THEME
    $env:DOTCREW_FIND = 'API'
    Shoot "find-$lang"
    Remove-Item Env:DOTCREW_FIND
    # The next language is in the same file.
    Wait-Until 0
}
$env:DOTCREW_TAB = 'sessions'
$env:DOTCREW_DEMO = 'update'
Shoot "new-version"
Wait-Until 0
& $app --screenshot-card "$out/taskbar-icon.png"
& $app --screenshot-board "$out/card.png" 1
& $app --screenshot-board "$out/card-150.png" 1.5
$env:DOTCREW_THEME = 'Paper'
& $app --screenshot-board "$out/card-Paper.png" 1
Remove-Item Env:DOTCREW_THEME
Remove-Item "$env:APPDATA/DotCrew/settings.json"
# Those of the whole screen come from the other checks.
$made = (Get-ChildItem $out -Filter *.png | Where-Object Name -NotLike 'screen-*').Count
if ($made -ne 61) { throw "$made pictures instead of 61" }
