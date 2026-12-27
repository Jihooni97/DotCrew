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
    $env:DOTCREW_TAB = 'sessions'
    foreach ($scene in @{ guide = '1'; 'guide-notes' = '2'; 'guide-answers' = '3'; 'guide-icon' = '4'; 'guide-chat' = '5' }.GetEnumerator()) {
        $env:DOTCREW_GUIDE = $scene.Value
        Start-Process $app -ArgumentList '--screenshot', "$out/$($scene.Key)-$lang.png" -Wait -NoNewWindow
    }
    Remove-Item Env:DOTCREW_GUIDE
    # A chat with a question in it.
    $env:DOTCREW_DEMO = 'ask'
    $env:DOTCREW_SEND = '1'
    $env:DOTCREW_CHAT = 'demo-payment-server-3'
    $env:DOTCREW_SAYINGS = 'Run the tests|Commit this'
    Start-Process $app -ArgumentList '--screenshot', "$out/chat-$lang.png" -Wait -NoNewWindow
    Remove-Item Env:DOTCREW_SEND, Env:DOTCREW_SAYINGS
    $env:DOTCREW_DEMO = '1'
    $env:DOTCREW_EDITS = '1'
    Start-Process $app -ArgumentList '--screenshot', "$out/changes-$lang.png" -Wait -NoNewWindow
    Remove-Item Env:DOTCREW_EDITS
    # What the session is to do next, halted by an error.
    $env:DOTCREW_SEND = '1'
    $env:DOTCREW_LINE = 'failed'
    $env:DOTCREW_CHAT = 'demo-payment-server-7'
    Start-Process $app -ArgumentList '--screenshot', "$out/queue-$lang.png" -Wait -NoNewWindow
    # And waiting for a limit.
    $env:DOTCREW_LINE = 'waits'
    Start-Process $app -ArgumentList '--screenshot', "$out/waiting-$lang.png" -Wait -NoNewWindow
    Remove-Item Env:DOTCREW_LINE
    # With a terminal beside it, and with the browser.
    $env:DOTCREW_SIDE_ALL = '1'
    foreach ($side in 'shell', 'web') {
        $env:DOTCREW_SIDE = $side
        Start-Process $app -ArgumentList '--screenshot', "$out/side-$side-$lang.png" -Wait -NoNewWindow
    }
    Remove-Item Env:DOTCREW_SIDE, Env:DOTCREW_SIDE_ALL
    # The other colours.
    foreach ($theme in 'Ink', 'Night', 'Paper') {
        $env:DOTCREW_THEME = $theme
        Start-Process $app -ArgumentList '--screenshot', "$out/chat-$theme-$lang.png" -Wait -NoNewWindow
    }
    Remove-Item Env:DOTCREW_CHAT, Env:DOTCREW_SEND
    $env:DOTCREW_TAB = 'settings'
    Start-Process $app -ArgumentList '--screenshot', "$out/settings-Paper-$lang.png" -Wait -NoNewWindow
    $env:DOTCREW_TAB = 'sessions'
    Remove-Item Env:DOTCREW_THEME
    $env:DOTCREW_FIND = 'API'
    Start-Process $app -ArgumentList '--screenshot', "$out/find-$lang.png" -Wait -NoNewWindow
    Remove-Item Env:DOTCREW_FIND
}
$env:DOTCREW_TAB = 'sessions'
$env:DOTCREW_DEMO = 'update'
Start-Process $app -ArgumentList '--screenshot', "$out/new-version.png" -Wait -NoNewWindow
& $app --screenshot-card "$out/taskbar-icon.png"
& $app --screenshot-board "$out/card.png" 1
& $app --screenshot-board "$out/card-150.png" 1.5
$env:DOTCREW_THEME = 'Paper'
& $app --screenshot-board "$out/card-Paper.png" 1
Remove-Item Env:DOTCREW_THEME
Remove-Item "$env:APPDATA/DotCrew/settings.json"
# Those of the whole screen come from the other checks.
$made = (Get-ChildItem $out -Filter *.png | Where-Object Name -NotLike 'screen-*').Count
if ($made -ne 47) { throw "$made pictures instead of 47" }
