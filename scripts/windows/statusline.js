// Connects the finished program to Claude Code's settings, and starts the status line in every shell
// the way Claude Code 2.1 does it on Windows.
const { spawnSync } = require('child_process'), fs = require('fs'), os = require('os'), path = require('path');
const dir = path.join(os.tmpdir(), "it's a 폴더"), app = path.join(dir, 'DotCrew.exe');
fs.mkdirSync(dir, { recursive: true });
fs.copyFileSync(process.argv[2], app);
const settings = path.join(os.homedir(), '.claude', 'settings.json'), limits = path.join(process.env.APPDATA, 'DotCrew', 'claude-limits.json');
fs.mkdirSync(path.dirname(settings), { recursive: true });
const file = path.join(os.tmpdir(), 'line.ps1');
fs.writeFileSync(file, '\ufeff$j = $input | Out-String | ConvertFrom-Json; Write-Output "file:$($j.a)"');
const resets = Math.floor(Date.now() / 1000) + 9000, text = 'x "q" %s \\n $HOME 한글 🔥';
const input = JSON.stringify({ a: text, long: 'y'.repeat(9000), rate_limits: { five_hour: { used_percentage: 23.5, resets_at: resets }, seven_day: { used_percentage: 41.2, resets_at: resets } } }) + '\n';

const windows = `${process.env.SystemRoot}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe`, seven = 'C:\\Program Files\\PowerShell\\7\\pwsh.exe';
const powershell = (exe, before = '') => command => [exe, ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-Command', `${before}${command} ; if (-not $?) { if ($LASTEXITCODE -eq 2) { exit 2 } }`]];
const shells = {
  'Windows PowerShell': powershell(windows),
  'Windows PowerShell on a Korean PC': powershell(windows, '[Console]::OutputEncoding = [Text.Encoding]::GetEncoding(949)\n'),
  'PowerShell 7': powershell(seven),
  'Git Bash': command => ['C:\\Program Files\\Git\\bin\\bash.exe', ['-c', command]],
};
const slashed = file.replaceAll('\\', '/');
const lines = [
  { name: 'no status line', command: null, says: '5h 24%, week 41%' },
  { name: 'a PowerShell file', command: `powershell -NoProfile -File "${slashed}"`, says: `file:${text}` },
  { name: '$input in PowerShell', in: /PowerShell/, command: '$j = $input | Out-String | ConvertFrom-Json; "inline:" + $j.a # note', says: `inline:${text}` },
  { name: 'a Bash command', in: /Bash/, command: 'cat | cut -c1-9; echo " ok 한글" # note', says: '{"a":"x \\\n ok 한글' },
];
let bad = 0;
const check = (ok, what) => { console.log(`${ok ? 'ok' : 'NOT OK'}: ${what}`); if (!ok) bad++; };
const dotcrew = what => spawnSync(app, [what], { encoding: 'utf8' });

for (const line of lines) {
  const before = { model: 'opus', ...(line.command && { statusLine: { type: 'command', command: line.command, padding: 1 } }), last: [1] };
  fs.writeFileSync(settings, '\ufeff' + JSON.stringify(before));
  dotcrew('--connect-claude');
  const { command } = JSON.parse(fs.readFileSync(settings, 'utf8')).statusLine;
  for (const there of [true, false]) {
    if (!there) fs.renameSync(app, app + '.gone');
    for (const [shell, start] of Object.entries(shells)) {
      if (line.in && !line.in.test(shell)) continue;
      fs.rmSync(limits, { force: true });
      const [exe, args] = start(command), begin = Date.now();
      const r = spawnSync(exe, args, { input, windowsHide: true, timeout: 30000 });
      const said = r.stdout.toString().replaceAll('\r', '').trim(), saved = fs.existsSync(limits) && JSON.parse(fs.readFileSync(limits, 'utf8')).windows.map(w => w.used).join();
      // Without DotCrew it is what the old status line says alone, also where that cannot read Korean.
      const alone = () => spawnSync(...start(line.command), { input, windowsHide: true, timeout: 30000 }).stdout.toString().replaceAll('\r', '').trim();
      const right = said === (there ? line.says : line.command ? alone() : '') && (there ? saved === '23.5,41.2' : saved === false) && (r.status === 0 || !said);
      check(right, `${line.name} in ${shell}${there ? '' : ', DotCrew deleted'} (${Date.now() - begin} ms)`);
      if (!right) console.log({ status: r.status, said, saved, error: r.stderr.toString().slice(0, 600) });
    }
    if (!there) fs.renameSync(app + '.gone', app);
  }
  dotcrew('--disconnect-claude');
  check(JSON.stringify(JSON.parse(fs.readFileSync(settings, 'utf8'))) === JSON.stringify(before) && !fs.existsSync(limits), `${line.name}: the settings are as before`);
}
fs.writeFileSync(settings, JSON.stringify({ statusLine: { type: 'command', command: 'echo "#>"' } }));
const refused = dotcrew('--connect-claude');
check(/nothing was changed/.test(refused.stderr) && !fs.readFileSync(settings, 'utf8').includes('--limits'), 'a command that cannot be joined is left alone');
fs.rmSync(settings);
const newest = dotcrew('--newest');
check(newest.status === 0 && /-windows-trial\s*$/.test(newest.stdout), `GitHub names the newest version: ${newest.stdout.trim()} ${newest.stderr.trim()}`);
process.exit(bad ? 1 : 0);
