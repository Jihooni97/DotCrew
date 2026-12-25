# An agent runs as an administrator and DotCrew does not, as in a terminal opened with "Run as administrator".
# GitHub's account is an administrator, so the program under test gets a token without these rights.
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'this is for the computer of GitHub' }
Add-Type @'
using System; using System.ComponentModel; using System.Runtime.InteropServices; using System.Text;
public static class Plain {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct Startup {
        public int cb; public string a, desktop, title; public int x, y, w, h, cw, ch, fill, flags; public short show, b;
        public IntPtr c, input, output, error;
    }
    [StructLayout(LayoutKind.Sequential)] struct Started { public IntPtr process, thread; public int pid, tid; }
    [StructLayout(LayoutKind.Sequential)] struct Label { public IntPtr sid; public uint attributes; }
    [DllImport("advapi32.dll", SetLastError = true)] static extern bool SaferCreateLevel(uint scope, uint level, uint flags, out IntPtr made, IntPtr x);
    [DllImport("advapi32.dll", SetLastError = true)] static extern bool SaferComputeTokenFromLevel(IntPtr level, IntPtr from, out IntPtr token, uint flags, IntPtr x);
    [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool ConvertStringSidToSid(string text, out IntPtr sid);
    [DllImport("advapi32.dll")] static extern int GetLengthSid(IntPtr sid);
    [DllImport("advapi32.dll", SetLastError = true)] static extern bool SetTokenInformation(IntPtr token, int what, ref Label label, int size);
    [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool CreateProcessAsUser(IntPtr token, string app, StringBuilder line,
        IntPtr a, IntPtr b, bool inherit, uint flags, IntPtr env, string folder, ref Startup s, out Started p);
    [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
    [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr h, out int code);
    static void Must(bool done) { if (!done) throw new Win32Exception(); }
    // Runs a command line with the rights of a normal person, and waits for it.
    public static int Run(string line) {
        IntPtr level, token, sid; Started p; int code;
        Must(SaferCreateLevel(2, 0x20000, 1, out level, IntPtr.Zero));
        Must(SaferComputeTokenFromLevel(level, IntPtr.Zero, out token, 0, IntPtr.Zero));
        // Medium integrity: what an administrator runs has a higher one and cannot be read.
        Must(ConvertStringSidToSid("S-1-16-8192", out sid));
        var label = new Label { sid = sid, attributes = 0x20 };
        Must(SetTokenInformation(token, 25, ref label, Marshal.SizeOf(label) + GetLengthSid(sid)));
        var s = new Startup(); s.cb = Marshal.SizeOf(s);
        Must(CreateProcessAsUser(token, null, new StringBuilder(line), IntPtr.Zero, IntPtr.Zero, false, 0x08000000, IntPtr.Zero, null, ref s, out p));
        if (WaitForSingleObject(p.process, 90000) != 0) return -1;
        GetExitCodeProcess(p.process, out code);
        return code;
    }
}
'@
$folder = "$env:RUNNER_TEMP\admin app"
New-Item -ItemType Directory -Force $folder | Out-Null
Copy-Item "$env:SystemRoot\System32\PING.EXE" "$folder\claude.exe"
$tests = cargo test --locked --no-run --message-format=json 2>$null | ConvertFrom-Json | Where-Object { $_.executable -and $_.profile.test } | Select-Object -First 1 -ExpandProperty executable
$agent = Start-Process "$folder\claude.exe" -ArgumentList '-n', '200', '127.0.0.1' -WorkingDirectory $folder -WindowStyle Hidden -PassThru
Start-Sleep 1
$env:DOTCREW_ADMIN = $folder
$said = "$env:RUNNER_TEMP\admin.txt"
$code = [Plain]::Run("cmd.exe /c `"`"$tests`" an_agent_of_an_administrator --ignored --nocapture > `"$said`" 2>&1`"")
Get-Content $said
Stop-Process -Id $agent.Id
if ($code -or -not (Select-String -Path $said -Pattern '1 passed' -Quiet)) { throw "not ok: $code" }
Write-Host 'ok: an agent of an administrator is seen'
