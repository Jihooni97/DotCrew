// The real Codex asks for a permission, and the program gets the question and gives the answer. The model is a
// stand-in, so nobody has to log in. Only for GitHub's computer: it uses the settings of the person.
if (!process.env.GITHUB_ACTIONS) throw 'this would touch your own settings';
const { spawnSync, spawn, execSync } = require('child_process'), fs = require('fs'), os = require('os'), path = require('path'), http = require('http');
const given = path.resolve(process.argv[2]), base = path.join(process.env.RUNNER_TEMP, 'codex'), app = path.join(base, 'My 앱', 'DotCrew.exe'), data = path.join(process.env.APPDATA, 'DotCrew');
const codex = path.join(os.homedir(), '.codex'), hooks = path.join(codex, 'hooks.json'), config = path.join(codex, 'config.toml'), asks = path.join(data, 'asks');
let bad = 0;
const check = (ok, what) => { console.log(`${ok ? 'ok' : 'NOT OK'}: ${what}`); if (!ok) bad++; };
const wait = ms => new Promise(done => setTimeout(done, ms));
const until = async (secs, what) => { for (let i = 0; i < secs * 5; i++) { const v = what(); if (v) return v; await wait(200); } };
// Many people have a space or other letters in the name of their folder.
fs.mkdirSync(path.dirname(app), { recursive: true });
fs.copyFileSync(given, app);
execSync('npm install node-pty @openai/codex', { cwd: base, stdio: 'inherit' });
const pty = require(path.join(base, 'node_modules', 'node-pty')), start = path.join(base, 'node_modules', '.bin', 'codex.cmd');

// The first answer asks for a command, the next one ends the turn.
const server = http.createServer((request, reply) => {
  let body = '';
  request.on('data', d => body += d).on('end', () => {
    if (request.method !== 'POST') return reply.writeHead(200, { 'content-type': 'application/json' }).end('{"data":[],"models":[]}');
    const r = JSON.parse(body || '{}'), id = 'r' + Math.random().toString(36).slice(2), names = (r.tools || []).map(t => t.name);
    const name = ['exec_command', 'shell_command'].find(n => names.includes(n)), answered = (r.input || []).some(i => i.type === 'function_call_output');
    const args = { [name === 'exec_command' ? 'cmd' : 'command']: 'New-Item made-by-click.txt # 파일', sandbox_permissions: 'require_escalated', justification: 'make a file' };
    const item = name && !answered ? { type: 'function_call', call_id: 'c' + id, name, arguments: JSON.stringify(args) } : { type: 'message', role: 'assistant', id: 'm' + id, content: [{ type: 'output_text', text: 'All done.' }] };
    const usage = { input_tokens: 1, input_tokens_details: null, output_tokens: 1, output_tokens_details: null, total_tokens: 2 };
    const events = [{ type: 'response.created', response: { id } }, { type: 'response.output_item.done', item }, { type: 'response.completed', response: { id, usage } }];
    reply.writeHead(200, { 'content-type': 'text/event-stream' }).end(events.map(e => `event: ${e.type}\ndata: ${JSON.stringify(e)}\n\n`).join(''));
  });
});
const requests = () => fs.existsSync(asks) ? fs.readdirSync(asks).filter(f => f.endsWith('.json')) : [];
const click = allow => {
  const name = requests()[0], request = JSON.parse(fs.readFileSync(path.join(asks, name), 'utf8')), to = path.join(asks, name.replace('.json', '.answer'));
  fs.writeFileSync(to + 'x', JSON.stringify({ allow, to: request }));
  fs.renameSync(to + 'x', to);
  return request;
};
const folder = name => { const work = path.join(base, name); fs.mkdirSync(work, { recursive: true }); return work; };

// Runs Codex in a terminal and gives it something to do. The first time it asks whether the hooks are to be trusted.
async function run(name, act) {
  const work = folder(name), file = path.join(work, 'made-by-click.txt');
  const t = pty.spawn('cmd.exe', ['/c', start], { cwd: work, env: process.env, cols: 110, rows: 40 });
  let screen = '', ended = false, reviewed = false;
  t.onData(d => screen += d);
  t.onExit(() => ended = true);
  const flat = () => screen.replace(/\x1b\[[0-9;?>=]*[a-zA-Z]|\x1b\][^\x07\x1b]*(\x07|\x1b\\)/g, ' ').replace(/\s+/g, '');
  const shows = (secs, what) => until(secs, () => what.test(flat()));
  // The field to write in is there before Codex has looked at the hooks, and a key would answer the wrong thing.
  // Codex draws only what changes, so a letter can be missing in what comes: look for words that are new as a whole.
  for (let i = 0; i < 4 && await shows(40, /Trustallandcontinue|Doyoutrust|AskCodextodo/); i++) {
    await shows(8, /Trustallandcontinue|Doyoutrust/);
    const now = flat();
    await wait(800);
    if (/Trustallandcontinue/.test(now)) { reviewed = true; t.write('2'); await wait(600); t.write('\r'); }
    else if (/Doyoutrust/.test(now)) t.write('\r');
    else break;
    await wait(1500);
    screen = '';
    if (reviewed) break;
  }
  await wait(1000);
  t.write('make the file');
  await wait(800);
  t.write('\r');
  const before = bad;
  await act({ t, file, reviewed, shows, done: () => shows(25, /Alldone/) });
  if (bad > before) console.log(flat().slice(-2500));
  if (!ended) t.kill();
  await wait(1000);
}

server.listen(0, '127.0.0.1', async () => {
  const other = { hooks: { PermissionRequest: [{ hooks: [{ type: 'command', command: 'exit 0' }] }] } }, names = ['allow', 'deny', 'nobody', 'script'];
  fs.mkdirSync(codex, { recursive: true });
  fs.mkdirSync(data, { recursive: true });
  fs.writeFileSync(hooks, JSON.stringify(other));
  const trusted = names.flatMap(n => [folder(n), folder(n).toLowerCase()]).map(f => `[projects.'${f}']\ntrust_level = "trusted"\n`).join('');
  fs.writeFileSync(config, `model = "gpt-test"\nmodel_provider = "fake"\napproval_policy = "on-request"\napprovals_reviewer = "user"\nsandbox_mode = "workspace-write"\ncheck_for_update_on_startup = false
[windows]\nsandbox = "unelevated"\n[analytics]\nenabled = false\n[model_providers.fake]\nname = "fake"\nbase_url = "http://127.0.0.1:${server.address().port}/v1"\nwire_api = "responses"\nrequires_openai_auth = false\nsupports_websockets = false\n${trusted}`);
  fs.writeFileSync(path.join(data, 'settings.json'), JSON.stringify({ language: 'Ko', claude_limits: false, look_for_updates: false, answer_codex: true }));
  spawnSync(app, ['--connect-codex']);
  check(fs.readFileSync(hooks, 'utf8').includes('--ask-codex'), 'the questions are connected');
  const own = spawn(app, [], { stdio: 'ignore' });
  await until(20, () => fs.existsSync(path.join(asks, 'open')));
  // The person does something else.
  const elsewhere = spawn('notepad.exe', [], { stdio: 'ignore' });
  await wait(2000);
  console.log(spawnSync(app, ['--where', String(process.pid), folder('allow')], { encoding: 'utf8' }).stdout);

  await run('allow', async ({ reviewed, file, done }) => {
    check(reviewed, 'Codex asks whether the hook is to be trusted');
    if (!await until(20, () => requests().length)) return check(false, 'the program is asked');
    const request = click(true);
    check(JSON.stringify(request).includes('New-Item made-by-click.txt # 파일'), 'the program is asked, with the whole command');
    check(await done() && fs.existsSync(file), '"Allow" runs it');
  });
  const place = fs.readFileSync(config, 'utf8').split(/\r?\n/).filter(l => l.startsWith('[hooks.state.'));
  check(place.some(l => l.replaceAll('\\\\', '\\').slice(14, -2) === `${hooks}:permission_request:1:0`), `Codex has written down the trust: ${place.join(' ')}`);
  await run('deny', async ({ reviewed, file, done }) => {
    check(!reviewed, 'the trust stays');
    if (!await until(20, () => requests().length)) return check(false, 'the program is asked again');
    click(false);
    check(await done() && !fs.existsSync(file), '"Deny" does not');
  });
  await run('nobody', async ({ t, file, shows, done }) => {
    if (!await until(20, () => requests().length)) return check(false, 'the program is asked a third time');
    check(await shows(45, /Wouldyoulike|Yes,proceed|Pressentertoconfirm/) && !requests().length, 'Codex asks by itself when it is not known where it runs');
    t.write('y');
    check(await done() && fs.existsSync(file), 'and takes the answer there');
  });
  // Codex takes the shell that it finds. The same line has to work in each of them.
  const line = JSON.parse(fs.readFileSync(hooks, 'utf8')).hooks.PermissionRequest[1].hooks[0].command, id = 'aaaa-bbbb';
  const log = path.join(codex, 'sessions', '2026', '01', '01', `rollout-2026-01-01T00-00-00-${id}.jsonl`);
  fs.mkdirSync(path.dirname(log), { recursive: true });
  fs.writeFileSync(log, [{ type: 'session_meta', payload: { id, source: 'cli', originator: 'codex-tui' } }, { type: 'turn_context', payload: { approvals_reviewer: 'user' } }].map(l => JSON.stringify(l) + '\n').join(''));
  const event = JSON.stringify({ hook_event_name: 'PermissionRequest', session_id: id, transcript_path: log, cwd: base, tool_name: 'Bash', tool_input: { command: 'echo 파일' } });
  for (const [shell, args] of [['cmd.exe', ['/C', `"${line}"`]], ['powershell.exe', ['-NoProfile', '-Command', line]], ['pwsh.exe', ['-NoProfile', '-Command', line]]]) {
    const hook = spawn(shell, args, { stdio: ['pipe', 'pipe', 'inherit'], windowsVerbatimArguments: shell === 'cmd.exe', windowsHide: true });
    let out = '', code = null;
    hook.stdout.on('data', d => out += d);
    hook.on('close', c => code = c);
    hook.stdin.end(event);
    const asked = await until(10, () => requests().length) && click(true);
    await until(10, () => code !== null);
    check(asked && asked.input.command === 'echo 파일' && code === 0 && /"allow"/.test(out), `the line works in ${shell}: ${code} ${out.trim()} ${JSON.stringify(asked && asked.input)}`);
  }
  let seen = 0;
  const count = setInterval(() => seen += requests().length, 100);
  const script = spawn('cmd.exe', ['/c', start, 'exec', '--skip-git-repo-check', 'make the file'], { cwd: folder('script'), stdio: ['ignore', 'pipe', 'pipe'] });
  let said = '', ended = false;
  script.stdout.on('data', d => said += d);
  script.on('exit', () => ended = true);
  check(await until(40, () => ended) && /All done/.test(said) && !seen, 'a script is left alone');
  clearInterval(count);
  own.kill();
  elsewhere.kill();
  spawnSync(app, ['--disconnect-codex']);
  check(JSON.stringify(JSON.parse(fs.readFileSync(hooks, 'utf8'))) === JSON.stringify(other), 'the other hook is as before');
  fs.rmSync(data, { recursive: true });
  process.exit(bad ? 1 : 0);
});
