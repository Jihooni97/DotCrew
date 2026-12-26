# A console waits behind another window, or lies in the taskbar: the program brings it to the front.
param([string]$Program)
$ErrorActionPreference = 'Stop'
$app = Resolve-Path $Program
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class Front {
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr w, StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string kind, string title);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr w, int how);
    public static string Title() { var s = new StringBuilder(200); GetWindowText(GetForegroundWindow(), s, 200); return s.ToString(); }
    public static void Minimize(string title) { ShowWindow(FindWindow("ConsoleWindowClass", title), 6); }
}
'@
function Until($what, $check) {
    foreach ($i in 1..40) { if (& $check) { Write-Host "ok: $what"; return }; Start-Sleep -Milliseconds 250 }
    throw "not ok: $what; in front: $([Front]::Title())"
}
Start-Process conhost.exe -ArgumentList 'cmd.exe', '/k', 'title waiting-agent& ping -n 300 127.0.0.1 >nul'
Until 'the agent runs' { Get-CimInstance Win32_Process -Filter "Name='PING.EXE'" }
$agent = (Get-CimInstance Win32_Process -Filter "Name='PING.EXE'").ProcessId
foreach ($way in 'behind', 'minimized') {
    $other = Start-Process notepad.exe -PassThru
    Start-Sleep 2
    if ($way -eq 'minimized') { [Front]::Minimize((Get-Process -Id (Get-CimInstance Win32_Process -Filter "ProcessId=$agent").ParentProcessId).MainWindowTitle) }
    if ([Front]::Title() -like '*waiting-agent*') { throw 'it is in front already' }
    $p = Start-Process $app -ArgumentList '--go-to', $agent -PassThru -Wait
    if ($p.ExitCode) { throw 'no window was found' }
    Until "the terminal comes to the front ($way)" { [Front]::Title() -like '*waiting-agent*' }
    # With the person there, Codex asks by itself.
    $places, $front = (& $app --where $agent C:\none | Out-String).Trim() -split "`r?`n"
    if ($front -notmatch '"(\d+)"' -or -not $places.Contains($Matches[0])) { throw "the person is not seen there: $places $front" }
    Write-Host 'ok: the person is seen there'
    Stop-Process -Id $other.Id -ErrorAction SilentlyContinue
}
$p = Start-Process $app -ArgumentList '--go-to', '4' -PassThru -Wait
if (-not $p.ExitCode) { throw 'the system has no window' }
Stop-Process -Id $agent
Get-Process cmd -ErrorAction SilentlyContinue | Where-Object MainWindowTitle -like '*waiting-agent*' | Stop-Process
