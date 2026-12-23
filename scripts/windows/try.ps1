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

$app1 = Start-Process $app -PassThru
try {
    Until 'the window opens' { [Win]::IsWindowVisible([Win]::Main($app1.Id)) }
    Until 'the session waits for the person' { (Get-Process -Id $app1.Id).MainWindowTitle -like '* 1 *' }
    Start-Sleep 3
    Screen "screen-with-window"
    $window = [Win]::Main($app1.Id)
    [Win]::PostMessage($window, 0x10, 0, 0) | Out-Null
    Until 'closing hides the window' { -not [Win]::IsWindowVisible($window) }
    Start-Sleep 5
    if ($app1.HasExited) { throw 'closing the window ended the program' }
    $cpu = (Get-Process -Id $app1.Id).TotalProcessorTime
    Start-Sleep 10
    $p = Get-Process -Id $app1.Id
    Write-Host ("hidden: {0:N1} s of processor time in 10 s, {1:N0} MB" -f ($p.TotalProcessorTime - $cpu).TotalSeconds, ($p.WorkingSet64 / 1MB))
    Screen "screen-hidden"
    $app2 = Start-Process $app -PassThru
    if (-not $app2.WaitForExit(20000)) { $app2.Kill(); throw 'a second one stays' }
    Until 'starting it again shows the window' { [Win]::IsWindowVisible($window) }
    Start-Sleep 2
    Screen "screen-back"
    if ($app1.HasExited) { throw 'the first one ended' }
    $name = Get-ItemProperty 'HKCU:\Software\Classes\AppUserModelId\Jihooni97.DotCrew'
    if ($name.DisplayName -ne 'DotCrew' -or -not (Test-Path $name.IconUri)) { throw 'the name for notifications is missing' }
    Write-Host 'ok: name and picture for notifications'
}
finally {
    $app1, $agent | Where-Object { -not $_.HasExited } | Stop-Process -Force
}
