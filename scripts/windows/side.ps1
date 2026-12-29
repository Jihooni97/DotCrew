# The terminal and the browser beside a chat, with real keys and a real page.
param([string]$Program)
$ErrorActionPreference = 'Stop'
$app = Resolve-Path $Program
New-Item -ItemType Directory -Force pictures | Out-Null
$out = Resolve-Path pictures
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class Side {
    delegate bool Each(IntPtr w, IntPtr x);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each f, IntPtr x);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr w, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr w, [Out] int[] r);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr w, [In, Out] int[] p);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr w, IntPtr after, int x, int y, int width, int height, uint how);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint what, uint x, uint y, uint data, IntPtr extra);
    public static IntPtr Main(int wanted) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((w, x) => {
            uint pid; GetWindowThreadProcessId(w, out pid);
            var s = new StringBuilder(200); GetWindowText(w, s, 200);
            if (pid == wanted && s.ToString().EndsWith("DotCrew") && IsWindowVisible(w)) found = w;
            return true;
        }, IntPtr.Zero);
        return found;
    }
    // Left, top, width and height of what is inside of the window.
    public static int[] Inside(IntPtr w) {
        var r = new int[4]; GetClientRect(w, r);
        var p = new int[2]; ClientToScreen(w, p);
        return new[] { p[0], p[1], r[2], r[3] };
    }
    public static void Twice(int x, int y) {
        SetCursorPos(x, y); System.Threading.Thread.Sleep(300);
        foreach (var i in new[] { 1, 2 }) {
            mouse_event(2, 0, 0, 0, IntPtr.Zero); System.Threading.Thread.Sleep(40);
            mouse_event(4, 0, 0, 0, IntPtr.Zero); System.Threading.Thread.Sleep(60);
        }
        System.Threading.Thread.Sleep(300);
    }
    // Pulls something from one place to another, in steps as a hand does it.
    public static void Pull(int x, int y, int toX, int toY) {
        SetCursorPos(x, y); System.Threading.Thread.Sleep(300);
        mouse_event(2, 0, 0, 0, IntPtr.Zero); System.Threading.Thread.Sleep(150);
        for (int i = 1; i <= 20; i++) { SetCursorPos(x + (toX - x) * i / 20, y + (toY - y) * i / 20); System.Threading.Thread.Sleep(40); }
        System.Threading.Thread.Sleep(400);
        mouse_event(4, 0, 0, 0, IntPtr.Zero); System.Threading.Thread.Sleep(300);
    }
    public static void Press(int x, int y) {
        SetCursorPos(x, y); System.Threading.Thread.Sleep(300);
        mouse_event(2, 0, 0, 0, IntPtr.Zero); System.Threading.Thread.Sleep(80); mouse_event(4, 0, 0, 0, IntPtr.Zero);
        System.Threading.Thread.Sleep(300);
    }
}
'@
function Screen($name) {
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $img = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    [System.Drawing.Graphics]::FromImage($img).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $img.Save("$out/$name.png")
}
function Until($what, $check, $times = 60) {
    foreach ($i in 1..$times) { if (& $check) { Write-Host "ok: $what"; return }; Start-Sleep -Milliseconds 500 }
    Screen 'failed-side'
    throw "not ok: $what"
}
# The most bright pixels in a row next to each other. DotCrew itself is dark, and the voice typing of Windows is light.
function Bright($in) {
    $img = New-Object System.Drawing.Bitmap $in[2], $in[3]
    [System.Drawing.Graphics]::FromImage($img).CopyFromScreen($in[0], $in[1], 0, 0, $img.Size)
    $most = 0
    for ($y = 5; $y -lt $in[3]; $y += 20) {
        $run = 0
        for ($x = 0; $x -lt $in[2]; $x += 4) {
            if ($img.GetPixel($x, $y).GetBrightness() -gt 0.85) { $run += 4; $most = [Math]::Max($most, $run) } else { $run = 0 }
        }
    }
    $img.Dispose()
    $most
}
# What was open stands there again after a start, and the last section tries that. The others begin with nothing open.
function Forget-Open {
    $app1.WaitForExit()
    Remove-Item -Force "$env:APPDATA\DotCrew\left.json" -ErrorAction SilentlyContinue
}
function Press-Keys($keys) { [System.Windows.Forms.SendKeys]::SendWait($keys) }

$project = "$env:USERPROFILE\Side App"
$stored = "$env:USERPROFILE\.claude\projects\" + ($project -replace '[^A-Za-z0-9]', '-')
$other = "$env:USERPROFILE\Other App"
$storedOther = "$env:USERPROFILE\.claude\projects\" + ($other -replace '[^A-Za-z0-9]', '-')
New-Item -ItemType Directory -Force $project, $stored, "$env:APPDATA/DotCrew" | Out-Null
$now = (Get-Date).ToUniversalTime().AddSeconds(-20).ToString('yyyy-MM-ddTHH:mm:ss.fffZ')
$common = @{ timestamp = $now; cwd = $project; sessionId = 'side'; entrypoint = 'cli' }
$ask = $common + @{ type = 'user'; uuid = 's1'; message = @{ role = 'user'; content = 'Make a page' } }
$said = $common + @{ type = 'assistant'; uuid = 's2'; message = @{
        id = 'm9'; role = 'assistant'; model = 'claude-opus-5-6'; stop_reason = 'end_turn'
        content = @(@{ type = 'text'; text = 'It is there.' }); usage = @{ input_tokens = 10; output_tokens = 10 } } }
$lines = ($ask, $said | ForEach-Object { $_ | ConvertTo-Json -Depth 9 -Compress }) -join "`n"
[IO.File]::WriteAllText("$stored\side.jsonl", "$lines`n")
[IO.File]::WriteAllText("$env:APPDATA\DotCrew\settings.json", '{"language": "Ko", "show_resting": true}')

# A page that tells its server what was typed into it.
$listener = [System.Net.HttpListener]::new()
$listener.Prefixes.Add('http://localhost:8123/')
$listener.Start()
Start-ThreadJob {
    $l = $using:listener
    while ($l.IsListening) {
        $c = $l.GetContext(); $path = $c.Request.Url.PathAndQuery
        [IO.File]::AppendAllText("$using:project\asked.txt", "$path`n")
        $html = '<!doctype html><meta charset=utf-8><title>Trial page</title><body style="margin:0"><textarea style="width:100%;height:400px" oninput="fetch(`/typed?${encodeURIComponent(this.value)}`)"></textarea><button onclick="fetch(`/clicked`)">Go on</button><input type=password value="keep-this"><script>fetch("/runs")</script>'
        $b = [Text.Encoding]::UTF8.GetBytes($html); $c.Response.ContentType = 'text/html'
        $c.Response.OutputStream.Write($b, 0, $b.Length); $c.Response.Close()
    }
} | Out-Null
function Asked($what) { (Test-Path "$project\asked.txt") -and (Get-Content "$project\asked.txt" -Raw).Contains($what) }

# The app puts the path together with these strokes.
$env:DOTCREW_CHAT = "$env:USERPROFILE\.claude/projects\$(Split-Path $stored -Leaf)\side.jsonl"
$env:DOTCREW_SIDE = 'http://localhost:8123/'
$app1 = Start-Process $app -PassThru
try {
    Until 'the window opens' { [Side]::Main($app1.Id) -ne [IntPtr]::Zero }
    $window = [Side]::Main($app1.Id)
    # All of it has to be on the small screen of the test machine.
    [Side]::SetWindowPos($window, [IntPtr]::Zero, 0, 0, 1016, 710, 0x40) | Out-Null
    Until 'the page is loaded and its script runs' { Asked '/runs' } 120
    [Side]::SetForegroundWindow($window) | Out-Null
    $in = [Side]::Inside($window)
    Write-Host "inside of the window: $in"
    # The right half of what is next to the bar with the pages.
    $left = $in[0] + $in[2] - [int][Math]::Max(300, [Math]::Round(($in[2] - 84) / 2))
    Start-Sleep 2
    Screen 'screen-side-page'
    [Side]::Press($left + 150, $in[1] + 250)
    Press-Keys 'abc'
    Until 'the page gets the keys' { Asked '/typed?abc' }
    Set-Clipboard 'copied-elsewhere'
    Press-Keys '^a'
    Press-Keys '^v'
    Until 'the page takes what was copied elsewhere' { Asked '/typed?copied-elsewhere' }
    Set-Clipboard 'http://localhost:8123/pasted'
    [Side]::Press($left + 240, $in[1] + 70)
    Press-Keys '^v'
    Start-Sleep 1
    Press-Keys '{ENTER}'
    Until 'the address field takes it as well' { Asked '/pasted' }
    # A terminal from the menu behind the plus: the page makes room for the menu, and the keys have to come back from it.
    [Side]::Press($left + 109, $in[1] + 28)
    Start-Sleep 2
    Screen 'screen-side-menu'
    [Side]::Press($left + 200, $in[1] + 73)
    Start-Sleep 8
    Press-Keys 'Set-Content -Encoding UTF8 typed.txt "한글 $PWD"{ENTER}'
    Until 'PowerShell gets the keys, in the folder of the project' { (Test-Path "$project\typed.txt") -and (Get-Content "$project\typed.txt" -Raw).Contains('한글') -and (Get-Content "$project\typed.txt" -Raw).Contains('Side App') }
    Set-Clipboard 'Set-Content pasted.txt yes'
    Press-Keys '^v'
    Start-Sleep 1
    Press-Keys '{ENTER}'
    Until 'and so does the terminal' { Test-Path "$project\pasted.txt" }
    # The first word on the screen, which is the one of the prompt.
    [Side]::Twice($left + 17, $in[1] + 73)
    Press-Keys '^c'
    Until 'a marked word gets out of the terminal' { (Get-Clipboard) -eq 'PS' }
    Press-Keys 'ping -n 300 127.0.0.1{ENTER}'
    Start-Sleep 3
    Screen 'screen-side-terminal'
    $shell = Get-CimInstance Win32_Process -Filter "ParentProcessId = $($app1.Id) AND Name = 'powershell.exe'"
    if (-not $shell) { throw 'the shell is not a child of DotCrew' }
    $ping = Get-CimInstance Win32_Process -Filter "ParentProcessId = $($shell.ProcessId) AND Name = 'PING.EXE'"
    if (-not $ping) { throw 'ping does not run in the terminal' }
    # The cross of the tab, which is the second one, asks once more, because something runs.
    [Side]::Press($left + 169, $in[1] + 28)
    Start-Sleep 1
    Screen 'screen-side-end'
    if (-not (Get-Process -Id $ping.ProcessId -ErrorAction SilentlyContinue)) { throw 'one click has ended what runs' }
    [Side]::Press($left + 60, $in[1] + 99)
    Until 'the second click ends the shell and what runs in it' { -not (Get-Process -Id $shell.ProcessId, $ping.ProcessId -ErrorAction SilentlyContinue) }
    if ($app1.HasExited) { throw 'DotCrew has ended as well' }

    # A second terminal, pulled by its tab to the lower edge: then the page and the terminal are both there, one above the other.
    [Side]::Press($left + 109, $in[1] + 28)
    Start-Sleep 2
    [Side]::Press($left + 200, $in[1] + 73)
    Start-Sleep 8
    [Side]::Pull($left + 130, $in[1] + 28, $left + 230, $in[1] + $in[3] - 40)
    Start-Sleep 3
    Screen 'screen-side-divided'
    [Side]::Press($left + 150, $in[1] + 200)
    Press-Keys 'above'
    Until 'the page above gets the keys after a tab was pulled' { (Get-Content "$project\asked.txt" -Raw) -match '/typed\?\S*above' }
    [Side]::Press($left + 150, $in[1] + [int]($in[3] * 0.8))
    Press-Keys 'Set-Content below.txt yes{ENTER}'
    Until 'and so does the terminal below' { Test-Path "$project\below.txt" }

    # The microphone of a chat with a session that is open and takes words. There is no sound on this machine, so only
    # the window of Windows can be seen.
    $app1 | Stop-Process -Force
    Forget-Open
    Remove-Item Env:DOTCREW_SIDE
    Start-Process $app '--connect-send' -Wait -NoNewWindow
    [IO.File]::WriteAllText("$env:APPDATA\DotCrew\settings.json", '{"language": "Ko", "show_resting": true, "send_tasks": true}')
    New-Item -ItemType Directory -Force "$env:RUNNER_TEMP/fake", "$env:APPDATA\DotCrew\words" | Out-Null
    Copy-Item "$env:SystemRoot\System32\PING.EXE" "$env:RUNNER_TEMP/fake/claude.exe" -Force
    $agent = Start-Process "$env:RUNNER_TEMP/fake/claude.exe" -ArgumentList '-n', '600', '127.0.0.1' -WorkingDirectory $project -PassThru -WindowStyle Hidden
    $here = "$env:APPDATA\DotCrew\words\side.here"
    [IO.File]::WriteAllText($here, $project)
    $beats = Start-ThreadJob { while ($true) { (Get-Item $using:here).LastWriteTime = Get-Date; Start-Sleep 1 } }
    $app1 = Start-Process $app -PassThru
    Until 'the window opens again' { [Side]::Main($app1.Id) -ne [IntPtr]::Zero }
    $window = [Side]::Main($app1.Id)
    [Side]::SetWindowPos($window, [IntPtr]::Zero, 0, 0, 1016, 710, 0x40) | Out-Null
    [Side]::SetForegroundWindow($window) | Out-Null
    Start-Sleep 5
    $in = [Side]::Inside($window)
    $before = Bright $in
    if ($before -gt 100) { Screen 'failed-side'; throw "something bright is already there: $before" }
    [Side]::Press($in[0] + $in[2] - 139, $in[1] + $in[3] - 73)
    Until 'the microphone opens the voice typing of Windows' { (Bright $in) -gt 100 }
    Screen 'screen-voice'
    # It would stay open over the next checks.
    Stop-Process -Name TextInputHost -Force -ErrorAction SilentlyContinue

    # Claude uses a page. What the mod would write is written here, and the click on "Allow" is a real one in the app of this trial.
    $app1 | Stop-Process -Force
    Forget-Open
    $words = "$env:APPDATA\DotCrew\words"
    function Wish($id, $wish) {
        $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        [IO.File]::WriteAllText("$words\side.asking", (@{ id = $id; at = $now; until = $now + 28000 } + $wish | ConvertTo-Json -Compress))
        Move-Item -Force "$words\side.asking" "$words\side.page"
    }
    function Answered($id, $state) {
        $a = try { Get-Content "$words\side.opened" -Raw -ErrorAction Stop | ConvertFrom-Json } catch { $null }
        if ($a.id -ne $id) { return $false }
        Write-Host "    $($a.state): $($a.text)"
        if ($a.state -ne $state) { Screen 'failed-side'; throw "$id was answered with $($a.state), not $state" }
        $script:answer = $a
        $true
    }
    $app1 = Start-Process $app -PassThru
    Until 'the window opens for the page' { [Side]::Main($app1.Id) -ne [IntPtr]::Zero }
    $window = [Side]::Main($app1.Id)
    [Side]::SetWindowPos($window, [IntPtr]::Zero, 0, 0, 1016, 710, 0x40) | Out-Null
    [Side]::SetForegroundWindow($window) | Out-Null
    Start-Sleep 5
    $in = [Side]::Inside($window)
    Wish 'open' @{ url = 'http://localhost:8123/claude' }
    Until 'Claude shows a page' { Answered 'open' 'shown' }
    Wish 'read' @{ 'do' = 'read' }
    Start-Sleep 3
    Screen 'screen-side-asks'
    if (Answered 'read' 'done') { throw 'it was read before anybody has allowed it' }
    [Side]::Press($left + 62, $in[1] + 172)
    Until 'once the person allows it, Claude reads it' { Answered 'read' 'done' }
    if ($answer.text -notmatch 'Go on' -or $answer.text -match 'keep-this') { throw "read: $($answer.text)" }
    Wish 'type' @{ 'do' = 'type'; element = 1; text = 'from-claude' }
    Until 'types into it' { (Answered 'type' 'done') -and (Asked '/typed?from-claude') }
    Wish 'click' @{ 'do' = 'click'; element = 2 }
    Until 'clicks a button' { (Answered 'click' 'done') -and (Asked '/clicked') }
    Wish 'secret' @{ 'do' = 'type'; element = 3; text = 'x' }
    Until 'leaves a password alone' { Answered 'secret' 'failed' }
    Wish 'see' @{ 'do' = 'see' }
    Until 'and gets a picture' { (Answered 'see' 'done') -and $answer.picture -and (Get-Item "$words\side.jpg").Length -gt 3000 }
    Copy-Item "$words\side.jpg" "$out/screen-side-seen.jpg"
    Screen 'screen-side-used'

    # The button that asks for a new version, while the daily question is off: only the click can write the file.
    # The app of the checks above has asked by itself, as its settings allow. That answer has to go first.
    $app1 | Stop-Process -Force
    Forget-Open
    Remove-Item -Force "$env:APPDATA\DotCrew\update.json" -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force "$project\web" | Out-Null
    [IO.File]::WriteAllText("$project\web\releases.json", '[{"tag_name": "v99.0.0-windows-trial", "draft": false, "prerelease": true, "assets": [{"name": "DotCrew-99.0.0-windows-trial.zip"}]}]')
    [IO.File]::WriteAllText("$env:APPDATA\DotCrew\settings.json", '{"language": "Ko", "look_for_updates": false}')
    Remove-Item Env:DOTCREW_CHAT
    $env:DOTCREW_TAB = 'settings'
    $env:DOTCREW_UPDATES = ([Uri](Resolve-Path "$project\web").Path).AbsoluteUri
    $app1 = Start-Process $app -PassThru
    Until 'the window opens with the settings' { [Side]::Main($app1.Id) -ne [IntPtr]::Zero }
    $window = [Side]::Main($app1.Id)
    [Side]::SetWindowPos($window, [IntPtr]::Zero, 0, 0, 1016, 710, 0x40) | Out-Null
    [Side]::SetForegroundWindow($window) | Out-Null
    Start-Sleep 5
    $in = [Side]::Inside($window)
    if (Test-Path "$env:APPDATA\DotCrew\update.json") { throw 'it has asked by itself' }
    Screen 'screen-check-before'
    # "App" in the list at the left, then the button.
    [Side]::Press($in[0] + 160, $in[1] + 234)
    Start-Sleep 2
    Screen 'screen-check-app'
    [Side]::Press($in[0] + 901, $in[1] + 117)
    Until 'a click asks for a new version and finds it' { (Test-Path "$env:APPDATA\DotCrew\update.json") -and (Get-Content "$env:APPDATA\DotCrew\update.json" -Raw).Contains('v99.0.0-windows-trial') }
    Start-Sleep 1
    Screen 'screen-check-found'

    # After a sudden end the next start stands where the person was. First the app keeps it by itself.
    $app1 | Stop-Process -Force
    $app1.WaitForExit()
    $agent | Stop-Process -Force
    $beats | Stop-Job
    Remove-Item Env:DOTCREW_TAB, Env:DOTCREW_UPDATES
    [IO.File]::WriteAllText("$env:APPDATA\DotCrew\settings.json", '{"language": "Ko", "claude_limits": false, "look_for_updates": false}')
    $kept = "$env:APPDATA\DotCrew\left.json"
    Remove-Item -Force $kept -ErrorAction SilentlyContinue
    $env:DOTCREW_CHAT = "$env:USERPROFILE\.claude/projects\$(Split-Path $stored -Leaf)\side.jsonl"
    $env:DOTCREW_SIDE = 'http://localhost:8123/kept'
    $app1 = Start-Process $app -PassThru
    Until 'the app keeps which chat and which page are open' { (Test-Path $kept) -and (Get-Content $kept -Raw).Contains('8123/kept') -and (Get-Content $kept -Raw).Contains('side.jsonl') }
    $app1 | Stop-Process -Force
    $app1.WaitForExit()
    Remove-Item Env:DOTCREW_CHAT, Env:DOTCREW_SIDE

    # Two chats have stopped with it. A stand-in for Claude Code writes down how it was started.
    New-Item -ItemType Directory -Force $other, $storedOther, "$env:RUNNER_TEMP\stand-in" | Out-Null
    [IO.File]::WriteAllText("$storedOther\second.jsonl", "$lines`n".Replace('"side"', '"second"').Replace('Side App', 'Other App'))
    [IO.File]::WriteAllText("$env:RUNNER_TEMP\stand-in\claude.cmd", "@if not `"%1`"==`"--resume`" exit /b 1`r`n@echo %*>>went-on.txt`r`n@ping -n 300 127.0.0.1 >nul`r`n")
    $env:PATH = "$env:RUNNER_TEMP\stand-in;$env:PATH"
    $left1 = Get-Content $kept -Raw | ConvertFrom-Json
    $left1.stopped = @(@{ key = "$stored\side.jsonl"; place = $project; title = 'Make a page' }, @{ key = "$storedOther\second.jsonl"; place = $other; title = 'Another one' })
    [IO.File]::WriteAllText($kept, ($left1 | ConvertTo-Json -Depth 30))
    Remove-Item -Force "$project\asked.txt"
    $app1 = Start-Process $app -PassThru
    Until 'the window opens after the sudden end' { [Side]::Main($app1.Id) -ne [IntPtr]::Zero }
    $window = [Side]::Main($app1.Id)
    [Side]::SetWindowPos($window, [IntPtr]::Zero, 0, 0, 1016, 710, 0x40) | Out-Null
    [Side]::SetForegroundWindow($window) | Out-Null
    Until 'the page is there again' { Asked '/kept' }
    Start-Sleep 4
    Screen 'screen-again'
    if ((Test-Path "$project\went-on.txt") -or (Test-Path "$other\went-on.txt")) { throw 'an agent was started without the person' }
    $in = [Side]::Inside($window)
    $left = $in[0] + $in[2] - [int][Math]::Max(300, [Math]::Round(($in[2] - 84) / 2))
    [Side]::Press($left - 128, $in[1] + 82)
    function Went($folder, $id) { (Test-Path "$folder\went-on.txt") -and (Get-Content "$folder\went-on.txt" -Raw).Trim() -eq "--resume $id" }
    Until 'one click goes on with both chats, each in its folder and only once' { (Went $project 'side') -and (Went $other 'second') }
    Start-Sleep 12
    Screen 'screen-again-runs'
    $left1 = Get-Content $kept -Raw | ConvertFrom-Json
    if (($left1.stopped.place | Sort-Object) -join '|' -ne "$other|$project") { throw "not kept for the next time: $(Get-Content $kept -Raw)" }
    if (-not ((Went $project 'side') -and (Went $other 'second'))) { throw 'an agent was started twice' }
    Write-Host 'ok: and both would be offered again'
}
finally {
    if ($beats) { $beats | Stop-Job }
    if ($agent) { $agent | Stop-Process -Force -ErrorAction SilentlyContinue }
    if (-not $app1.HasExited) { $app1 | Stop-Process -Force }
    $listener.Stop()
    Remove-Item Env:DOTCREW_CHAT, Env:DOTCREW_SIDE, Env:DOTCREW_TAB, Env:DOTCREW_UPDATES -ErrorAction SilentlyContinue
    Start-Process $app '--disconnect-send' -Wait -NoNewWindow
    # The next checks begin without this session.
    Remove-Item -Recurse -Force $stored, $storedOther, "$env:APPDATA/DotCrew" -ErrorAction SilentlyContinue
}
