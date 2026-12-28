# The terminal and the browser beside a chat, with real keys and a real page.
param([string]$Program)
$ErrorActionPreference = 'Stop'
$app = Resolve-Path $Program
New-Item -ItemType Directory -Force pictures | Out-Null
$out = Resolve-Path pictures
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Keys2 {
    [DllImport("user32.dll")] static extern void keybd_event(byte k, byte s, uint f, IntPtr x);
    public static void WinH() { keybd_event(0x5B,0,0,IntPtr.Zero); keybd_event(0x48,0,0,IntPtr.Zero); keybd_event(0x48,0,2,IntPtr.Zero); keybd_event(0x5B,0,2,IntPtr.Zero); }
}
'@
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
function Press-Keys($keys) { [System.Windows.Forms.SendKeys]::SendWait($keys) }

$project = "$env:USERPROFILE\Side App"
$stored = "$env:USERPROFILE\.claude\projects\" + ($project -replace '[^A-Za-z0-9]', '-')
New-Item -ItemType Directory -Force $project, $stored, "$env:APPDATA/DotCrew" | Out-Null
$now = (Get-Date).ToUniversalTime().AddSeconds(-20).ToString('yyyy-MM-ddTHH:mm:ss.fffZ')
$common = @{ timestamp = $now; cwd = $project; sessionId = 'side'; entrypoint = 'cli' }
$ask = $common + @{ type = 'user'; uuid = 's1'; message = @{ role = 'user'; content = 'Make a page' } }
$said = $common + @{ type = 'assistant'; uuid = 's2'; message = @{
        id = 'm9'; role = 'assistant'; model = 'claude-opus-5-6'; stop_reason = 'end_turn'
        content = @(@{ type = 'text'; text = 'It is there.' }); usage = @{ input_tokens = 10; output_tokens = 10 } } }
$lines = ($ask, $said | ForEach-Object { $_ | ConvertTo-Json -Depth 9 -Compress }) -join "`n"
[IO.File]::WriteAllText("$stored\side.jsonl", "$lines`n")
[IO.File]::WriteAllText("$env:APPDATA\DotCrew\settings.json", '{"language": "Ko", "show_resting": true, "send_tasks": true}')
New-Item -ItemType Directory -Force "$env:APPDATA\DotCrew\words" | Out-Null
[IO.File]::WriteAllText("$env:APPDATA\DotCrew\words\side.here", $project)
New-Item -ItemType Directory -Force "$env:RUNNER_TEMP/fake" | Out-Null
Copy-Item "$env:SystemRoot\System32\PING.EXE" "$env:RUNNER_TEMP/fake/claude.exe" -Force
Start-Process $app '--connect-send' -Wait -NoNewWindow
$agent = Start-Process "$env:RUNNER_TEMP/fake/claude.exe" -ArgumentList '-n', '600', '127.0.0.1' -WorkingDirectory $project -PassThru -WindowStyle Hidden
Start-ThreadJob { while ($true) { (Get-Item "$env:APPDATA\DotCrew\words\side.here").LastWriteTime = Get-Date; Start-Sleep 1 } } | Out-Null

# A page that tells its server what was typed into it.
$listener = [System.Net.HttpListener]::new()
$listener.Prefixes.Add('http://localhost:8123/')
$listener.Start()
Start-ThreadJob {
    $l = $using:listener
    while ($l.IsListening) {
        $c = $l.GetContext(); $path = $c.Request.Url.PathAndQuery
        [IO.File]::AppendAllText("$using:project\asked.txt", "$path`n")
        $html = '<!doctype html><meta charset=utf-8><title>Trial page</title><body style="margin:0"><textarea style="width:100%;height:400px" oninput="fetch(`/typed?${encodeURIComponent(this.value)}`)"></textarea><script>fetch("/runs")</script>'
        $b = [Text.Encoding]::UTF8.GetBytes($html); $c.Response.ContentType = 'text/html'
        $c.Response.OutputStream.Write($b, 0, $b.Length); $c.Response.Close()
    }
} | Out-Null
function Asked($what) { (Test-Path "$project\asked.txt") -and (Get-Content "$project\asked.txt" -Raw).Contains($what) }

# The app puts the path together with these strokes.
$env:DOTCREW_CHAT = "$env:USERPROFILE\.claude/projects\$(Split-Path $stored -Leaf)\side.jsonl"
$app1 = Start-Process $app -PassThru
try {
    Until 'the window opens' { [Side]::Main($app1.Id) -ne [IntPtr]::Zero }
    $window = [Side]::Main($app1.Id)
    # All of it has to be on the small screen of the test machine.
    [Side]::SetWindowPos($window, [IntPtr]::Zero, 0, 0, 1016, 710, 0x40) | Out-Null
    Get-Process | Where-Object { $_.MainWindowTitle } | ForEach-Object { Write-Host "window: $($_.ProcessName) $($_.MainWindowTitle)" }
    # The first questions of a new Windows cover the whole screen. They are closed without an answer.
    Get-Process WWAHost, UserOOBEBroker, CloudExperienceHostBroker, WebExperienceHostApp, SystemSettings -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "closes: $($_.ProcessName)"; Stop-Process $_ -Force }
    Start-Sleep 3
    [Side]::SetForegroundWindow($window) | Out-Null
    $in = [Side]::Inside($window)
    Screen "winh-0"
    [Side]::Press($in[0] + $in[2] - 230, $in[1] + $in[3] - 62)
    Press-Keys 'abc '
    Start-Sleep 1
    Screen "winh-0b"
    [Side]::Press($in[0] + $in[2] - 130, $in[1] + $in[3] - 62)
    Start-Sleep 6
    Screen "winh-1"
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    $walk = [System.Windows.Automation.TreeWalker]::ControlViewWalker
    $e = $walk.GetFirstChild([System.Windows.Automation.AutomationElement]::RootElement)
    while ($e) { $c = $e.Current; Write-Host "runs: top '$($c.Name)' $($c.ClassName) $((Get-Process -Id $c.ProcessId).ProcessName) $($c.BoundingRectangle)"
        if ((Get-Process -Id $c.ProcessId).ProcessName -eq 'TextInputHost') { $e.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { Write-Host "runs:   '$($_.Current.Name)' $($_.Current.ClassName)" } }
        $e = $walk.GetNextSibling($e) }
    Get-Process | Where-Object ProcessName -match 'TextInput|Voice|Speech|InputApp' | ForEach-Object { Write-Host "runs: process $($_.ProcessName)" }
    # Its microphone, below its own text.
    [Side]::Press(512, 638)
    Start-Sleep 4
    Screen "winh-1b"
    Get-Process | Where-Object { $_.ProcessName -match 'TextInput|Voice|Speech' } | ForEach-Object { Write-Host "runs: $($_.ProcessName)" }
    powershell -NoProfile -Command "Add-Type -AssemblyName System.Speech; `$s = New-Object System.Speech.Synthesis.SpeechSynthesizer; `$s.Speak('Please change the color of the button and run the tests again.')"
    Start-Sleep 5
    Screen "winh-2"
    [Keys2]::WinH()
    Start-Sleep 3
    Screen "winh-3"
    # The same in a program of Windows, to compare.
    Start-Process notepad; Start-Sleep 5
    [Keys2]::WinH(); Start-Sleep 6
    powershell -NoProfile -Command "Add-Type -AssemblyName System.Speech; `$s = New-Object System.Speech.Synthesis.SpeechSynthesizer; `$s.Speak('Please change the color of the button and run the tests again.')"
    Start-Sleep 5
    Screen "winh-4"
} finally { Stop-Process $app1 -Force -ErrorAction SilentlyContinue; $listener.Stop() }
