// Lets the finished program ask Claude Code for its limits: one that npm has installed, one that only
// the Claude app has brought along, and at last the real one, which is not logged in here.
const { spawnSync, execSync } = require('child_process'), fs = require('fs'), os = require('os'), path = require('path');
const app = path.resolve(process.argv[2]), limits = path.join(process.env.APPDATA, 'DotCrew', 'claude-limits.json');
let bad = 0;
const check = (ok, what) => { console.log(`${ok ? 'ok' : 'NOT OK'}: ${what}`); if (!ok) bad++; };
const ask = () => { const r = spawnSync(app, ['--ask-claude'], { encoding: 'utf8' }); return (r.stdout + r.stderr).trim(); };

const soon = new Date(Date.now() + 9e6).toISOString();
const rows = [{ kind: 'session', percent: 23, resets_at: soon }, { kind: 'weekly_all', percent: 41, resets_at: soon }];
const answer = [{ type: 'system', long: '한글'.repeat(60000) }, { type: 'assistant', usage_report: { rate_limits: { limits: rows } } }];
const script = path.join(os.tmpdir(), 'claude.js');
fs.writeFileSync(script, `const a = process.argv.slice(2);
if (a[0] !== '-p' || a[1] !== '/usage' || !a.includes('--safe-mode')) process.exit(3);
for (const l of ${JSON.stringify(answer)}) console.log(JSON.stringify(l));`);

check(/none[^]*NoCommand/.test(ask()), 'no Claude Code: ' + ask());

const npm = path.join(process.env.APPDATA, 'npm', 'claude.cmd');
fs.mkdirSync(path.dirname(npm), { recursive: true });
fs.writeFileSync(npm, `@echo off\r\n"${process.execPath}" "${script}" %*\r\n`);
let said = ask();
check(said.includes('Fine 5h 23%, week 41%') && said.includes('claude.cmd'), 'installed with npm: ' + said);
check(JSON.parse(fs.readFileSync(limits, 'utf8')).windows.length === 2, 'the numbers are kept');
fs.rmSync(npm);

// Any program will do to see that this place is found; this one does not understand the question.
const own = path.join(process.env.LOCALAPPDATA, 'Packages', 'Claude_test', 'LocalCache', 'Roaming', 'Claude', 'claude-code', '2.1.0', 'claude.exe');
fs.mkdirSync(path.dirname(own), { recursive: true });
fs.copyFileSync(path.join(process.env.SystemRoot, 'System32', 'where.exe'), own);
said = ask();
check(said.includes('Claude_test') && said.includes('NoAnswer'), 'only in the Claude app: ' + said);
fs.rmSync(path.join(process.env.LOCALAPPDATA, 'Packages', 'Claude_test'), { recursive: true });

execSync('npm install --global @anthropic-ai/claude-code', { stdio: 'inherit' });
console.log(execSync('claude --version', { encoding: 'utf8' }).trim());
const start = Date.now();
said = ask();
check(said.includes('NoLimits'), `the real one, not logged in, after ${Date.now() - start} ms: ${said}`);
process.exit(bad ? 1 : 0);
