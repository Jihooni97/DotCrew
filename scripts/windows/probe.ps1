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
    public static void Move(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(20); }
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
$app1 = Start-Process $app -PassThru -RedirectStandardError "$out\trace.txt"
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
    function Trace { $f = [IO.File]::Open("$out\trace.txt", 'Open', 'Read', 'ReadWrite'); $t = [IO.StreamReader]::new($f).ReadToEnd(); $f.Close(); $t -split "`n" }
    Write-Host "RESULT processor $((Get-CimInstance Win32_Processor).Name)"
    function Middle($from, $which) { $all = @(Trace | Select-Object -Skip $from | Where-Object { $_ -match '^F (\d+) (\d+)' } | ForEach-Object { $null = $_ -match '^F (\d+) (\d+)'; [int]$Matches[$which] } | Sort-Object); if ($all.Count) { "$($all[[int]($all.Count / 2)]) most $($all[-1]) of $($all.Count)" } }
    foreach ($round in 1..2) {
        $from = (Trace).Count
        foreach ($i in 1..500) { [Side]::Move($left + 40 + $i % 200, $in[1] + 300 + $i % 90) }
        Write-Host "RESULT picture every $(Middle $from 1) ms, own work $(Middle $from 2) ms"
    }
    $good = 0
    foreach ($n in 1..12) {
        $before = @(Trace | Where-Object { $_ -match 'T dropped true' }).Count
        [Side]::Pull($left + 130, $in[1] + 28, $left + 230, $in[1] + $in[3] - 40)
        Start-Sleep -Milliseconds 1200
        if (@(Trace | Where-Object { $_ -match 'T dropped true' }).Count -gt $before) { $good++ } else { if ($n -le 2) { Screen "pull-$n" }; Write-Host "FAIL pull $n"; continue }
        [Side]::Press($left + 109, $in[1] + 28)
        Start-Sleep -Milliseconds 1500
        if ($n -eq 1) { Screen 'pull-menu' }
        [Side]::Press($left + 200, $in[1] + 123)
        Start-Sleep -Milliseconds 1500
    }
    Write-Host "RESULT pulled $good of 12"
    Screen 'probe'
}
finally {
    if ($beats) { $beats | Stop-Job }
    if ($agent) { $agent | Stop-Process -Force -ErrorAction SilentlyContinue }
    if (-not $app1.HasExited) { $app1 | Stop-Process -Force }
    $listener.Stop()
    Remove-Item Env:DOTCREW_CHAT, Env:DOTCREW_SIDE, Env:DOTCREW_TAB, Env:DOTCREW_UPDATES -ErrorAction SilentlyContinue
    
    # The next checks begin without this session.
    Remove-Item -Recurse -Force $stored, $storedOther, "$env:APPDATA/DotCrew" -ErrorAction SilentlyContinue
}
