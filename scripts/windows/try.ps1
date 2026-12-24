# Uses the program like a person: a session in a project folder, closing the window, starting it twice.
param([string]$Program)
$ErrorActionPreference = 'Stop'
$app = Resolve-Path $Program
New-Item -ItemType Directory -Force pictures | Out-Null
$out = Resolve-Path pictures
Remove-Item Env:DOTCREW_DEMO, Env:DOTCREW_TAB -ErrorAction SilentlyContinue

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class Win {
    delegate bool Each(IntPtr w, IntPtr x);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each f, IntPtr x);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr w, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr w, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, IntPtr x);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    public static IntPtr Tray(int wanted) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((w, x) => {
            uint pid; GetWindowThreadProcessId(w, out pid);
            var s = new StringBuilder(200); GetClassName(w, s, 200);
            if (pid == wanted && s.ToString() == "tray_icon_app") found = w;
            return true;
        }, IntPtr.Zero);
        return found;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string kind, string title);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr w, [Out] int[] r);
    [DllImport("user32.dll")] static extern void mouse_event(uint what, uint x, uint y, uint data, IntPtr extra);
    // Left, top, right and bottom of the open card, or nothing.
    public static int[] Card() {
        IntPtr w = FindWindow("DotCrewCard", null);
        if (w == IntPtr.Zero || !IsWindowVisible(w)) return null;
        var r = new int[4]; GetWindowRect(w, r); return r;
    }
    // A real click of the mouse.
    public static void Press(int x, int y) {
        SetCursorPos(x, y); System.Threading.Thread.Sleep(300);
        mouse_event(2, 0, 0, 0, IntPtr.Zero); mouse_event(4, 0, 0, 0, IntPtr.Zero);
    }
    public static IntPtr Main(int wanted) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((w, x) => {
            uint pid; GetWindowThreadProcessId(w, out pid);
            var s = new StringBuilder(200); GetWindowText(w, s, 200);
            if (pid == wanted && s.ToString().EndsWith("DotCrew")) found = w;
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
'@

function Screen($name) {
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $img = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    [System.Drawing.Graphics]::FromImage($img).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $img.Save("$out/$name.png")
}
function Cost($what) {
    $before = (Get-Process -Id $app1.Id).TotalProcessorTime
    Start-Sleep 10
    $p = Get-Process -Id $app1.Id
    $used = ($p.TotalProcessorTime - $before).TotalSeconds
    Write-Host ("{0}: {1:N1} s of processor time in 10 s, {2:N0} MB" -f $what, $used, ($p.WorkingSet64 / 1MB))
    $used
}
# What Windows sends when the person clicks the icon next to the clock.
function Click($button) {
    $tray = [Win]::Tray($app1.Id)
    if ($tray -eq [IntPtr]::Zero) { throw 'no icon next to the clock' }
    [Win]::SetCursorPos(700, 700) | Out-Null
    foreach ($m in @{ left = 0x201, 0x202; right = 0x204, 0x205 }[$button]) { [Win]::PostMessage($tray, 6002, 0, $m) | Out-Null }
}
function Until($what, $check) {
    foreach ($i in 1..60) { if (& $check) { Write-Host "ok: $what"; return }; Start-Sleep -Milliseconds 500 }
    Screen 'failed'
    Get-Process | Where-Object { $_.MainWindowTitle } | ForEach-Object { Write-Host "$($_.Name): $($_.MainWindowTitle)" }
    Write-Host "agent runs: $(-not $agent.HasExited)"
    throw "not ok: $what"
}

# A session that waits for a permission, with a process called claude.exe in the project folder.
$project = "$env:USERPROFILE\Trial App"
$stored = "$env:USERPROFILE\.claude\projects\" + ($project -replace '[^A-Za-z0-9]', '-')
New-Item -ItemType Directory -Force $project, $stored, "$env:APPDATA/DotCrew", "$env:RUNNER_TEMP/fake" | Out-Null
Copy-Item "$env:SystemRoot\System32\PING.EXE" "$env:RUNNER_TEMP/fake/claude.exe" -Force
$agent = Start-Process "$env:RUNNER_TEMP/fake/claude.exe" -ArgumentList '-n', '600', '127.0.0.1' -WorkingDirectory $project -PassThru -WindowStyle Hidden
$now = (Get-Date).ToUniversalTime().AddSeconds(-90).ToString('yyyy-MM-ddTHH:mm:ss.fffZ')
$common = @{ timestamp = $now; cwd = $project; sessionId = 'one'; entrypoint = 'cli' }
$ask = $common + @{ type = 'user'; uuid = 'u1'; message = @{ role = 'user'; content = 'Clean up' } }
$call = $common + @{ type = 'assistant'; uuid = 'a1'; message = @{
        id = 'm1'; role = 'assistant'; model = 'claude-opus-5-6'; stop_reason = 'tool_use'
        content = @(@{ type = 'tool_use'; id = 't1'; name = 'Bash'; input = @{ command = 'npm run clean' } })
        usage = @{ input_tokens = 10; output_tokens = 1000 } } }
$lines = ($ask, $call | ForEach-Object { $_ | ConvertTo-Json -Depth 9 -Compress }) -join "`n"
[IO.File]::WriteAllText("$stored\one.jsonl", "$lines`n")
[IO.File]::WriteAllText("$env:APPDATA\DotCrew\settings.json", '{"language": "Ko", "lights": "glitter"}')
# As if GitHub had just told about a newer version.
$asked = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
[IO.File]::WriteAllText("$env:APPDATA\DotCrew\update.json", "{`"asked_at`": $asked, `"found`": {`"tag`": `"v9.0.0-windows-trial`"}}")

$app1 = Start-Process $app -PassThru
try {
    Until 'the window opens' { [Win]::IsWindowVisible([Win]::Main($app1.Id)) }
    Until 'the session waits for the person' { (Get-Process -Id $app1.Id).MainWindowTitle -like '* 1 *' }
    Start-Sleep 3
    Screen "screen-with-window"
    Until 'a new version is announced' { (Test-Path "$env:APPDATA\DotCrew\store.json") -and (Get-Content "$env:APPDATA\DotCrew\store.json" | ConvertFrom-Json).update_told -eq '9.0.0' }
    $window = [Win]::Main($app1.Id)
    [Win]::PostMessage($window, 0x10, 0, 0) | Out-Null
    Until 'closing hides the window' { -not [Win]::IsWindowVisible($window) }
    Start-Sleep 5
    if ($app1.HasExited) { throw 'closing the window ended the program' }
    if ((Cost 'hidden') -gt 3) { throw 'too much work while the window is hidden' }
    Click right
    Until 'a right click opens the card' { [Win]::Card() }
    $c = [Win]::Card()
    $screen = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
    Write-Host "card at $c, screen without the taskbar $screen"
    if ($c[0] -lt $screen.Left -or $c[1] -lt $screen.Top - 16 -or $c[2] -gt $screen.Right + 16 -or $c[3] -gt $screen.Bottom + 16) { throw 'the card is not on the screen' }
    # On the session, so that it lights up.
    [Win]::SetCursorPos($c[0] + 150, $c[1] + 50) | Out-Null
    Start-Sleep 2
    Screen "screen-menu"
    if ((Cost 'card open') -gt 3) { throw 'too much work while the card is open' }
    [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
    Until 'Esc closes the card' { -not [Win]::Card() }
    Start-Sleep 1
    Click right
    Until 'the card opens again' { [Win]::Card() }
    [Win]::Press($screen.Left + 300, $screen.Top + 300)
    Until 'a click elsewhere closes the card' { -not [Win]::Card() }
    Start-Sleep 1
    Click right
    Until 'the card opens a third time' { [Win]::Card() }
    $c = [Win]::Card()
    [Win]::Press($c[0] + 70, $c[3] - 42)
    Until '"Open DotCrew" on the card shows the window' { [Win]::IsWindowVisible($window) }
    Until 'and closes the card' { -not [Win]::Card() }
    [Win]::PostMessage($window, 0x10, 0, 0) | Out-Null
    Until 'the window is hidden again' { -not [Win]::IsWindowVisible($window) }
    Click left
    Until 'a click on the icon shows the window' { [Win]::IsWindowVisible($window) }
    Cost 'visible' | Out-Null
    [Win]::PostMessage($window, 0x10, 0, 0) | Out-Null
    Until 'closing hides it again' { -not [Win]::IsWindowVisible($window) }
    $app2 = Start-Process $app -PassThru
    if (-not $app2.WaitForExit(20000)) { $app2.Kill(); throw 'a second one stays' }
    Until 'starting it again shows the window' { [Win]::IsWindowVisible($window) }
    Start-Sleep 2
    Screen "screen-back"
    if ($app1.HasExited) { throw 'the first one ended' }
    $name = Get-ItemProperty 'HKCU:\Software\Classes\AppUserModelId\Jihooni97.DotCrew'
    if ($name.DisplayName -ne 'DotCrew' -or -not (Test-Path $name.IconUri)) { throw 'the name for notifications is missing' }
    Write-Host 'ok: name and picture for notifications'
    Start-Process $app -ArgumentList '--test-notification' -Wait
    # The list of notifications: Windows-N.
    foreach ($k in 0x5B, 0x4E) { [Win]::keybd_event($k, 0, 0, 0) }
    foreach ($k in 0x4E, 0x5B) { [Win]::keybd_event($k, 0, 2, 0) }
    Start-Sleep 3
    Screen "screen-notification"
    [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
    Start-Sleep 1
    Click right
    Until 'the card opens for the last time' { [Win]::Card() }
    # The keys go on from the line under the pointer, so it must not be on the card.
    [Win]::SetCursorPos(300, 300) | Out-Null
    Start-Sleep 1
    [System.Windows.Forms.SendKeys]::SendWait('{UP}{ENTER}')
    Until 'Quit on the card ends the program' { $app1.HasExited }
}
finally {
    $app1, $agent | Where-Object { -not $_.HasExited } | Stop-Process -Force
}
