// The real Claude Code asks for a permission, and the program gets the question and gives the answer. The model
// is a stand-in, so nobody has to log in. Run it after ask.js, which installs Claude Code. Only for GitHub's
// computer: it uses the settings of the person.
if (!process.env.GITHUB_ACTIONS) throw 'this would touch your own settings';
const { spawnSync, spawn, execSync } = require('child_process'), fs = require('fs'), os = require('os'), path = require('path'), http = require('http');
const app = path.resolve(process.argv[2]), base = path.join(process.env.RUNNER_TEMP, 'permission'), data = path.join(process.env.APPDATA, 'DotCrew');
const home = os.homedir(), settings = path.join(home, '.claude', 'settings.json'), asks = path.join(data, 'asks');
let bad = 0;
const check = (ok, what) => { console.log(`${ok ? 'ok' : 'NOT OK'}: ${what}`); if (!ok) bad++; };
const wait = ms => new Promise(done => setTimeout(done, ms));
const until = async (secs, what) => { for (let i = 0; i < secs * 5; i++) { const v = what(); if (v) return v; await wait(200); } };
fs.mkdirSync(base, { recursive: true });
execSync('npm install node-pty', { cwd: base, stdio: 'inherit' });
const pty = require(path.join(base, 'node_modules', 'node-pty'));

// The first answer asks for a command or asks the person something, the next one ends the turn.
let asksPerson = null, runs = null, plans = false, heard = '';
const PLAN = '# Make a file\n\n1. Make `made-by-click.txt`\n2. Say 끝\n';
const several = { questions: [{ question: 'Which size?', header: 'Size', multiSelect: false, options: [{ label: 'Small', description: '' }, { label: 'Large', description: '' }] },
  { question: 'Which snacks?', header: 'Snacks', multiSelect: true, options: [{ label: 'Nuts', description: '' }, { label: 'Cake', description: '' }, { label: 'Fruit', description: '' }] }] };
const single = { questions: [{ question: 'Which drink?', header: 'Drink', multiSelect: false, options: [{ label: 'Tea', description: 'Green' }, { label: 'Coffee', description: 'Black' }] }] };
const server = http.createServer((request, reply) => {
  let body = '';
  request.on('data', d => body += d).on('end', () => {
    const json = d => reply.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(d));
    if (request.method !== 'POST' || request.url.includes('count_tokens')) return json({ input_tokens: 10 });
    const r = JSON.parse(body || '{}'), names = (r.tools || []).map(t => t.name), last = JSON.stringify((r.messages || []).at(-1) || '');
    if (last.includes('tool_result')) heard = last;
    // In plan mode Claude writes its plan into a file, looks for the tool that shows it, and calls that.
    const made = (r.messages || []).flatMap(m => Array.isArray(m.content) ? m.content : []).filter(c => c.type === 'tool_use').map(c => c.name);
    const file = plans && (JSON.stringify(r.messages).match(/([A-Za-z]:(?:\\)+[^"`]*?plans(?:\\)+[\w.-]+\.md)/) || [])[1];
    const step = !plans || !r.stream || !names.length ? null : !made.includes('Write') && file ? ['Write', { file_path: JSON.parse(`"${file}"`), content: PLAN }]
      : !made.includes('ToolSearch') && !names.includes('ExitPlanMode') ? ['ToolSearch', { query: 'select:ExitPlanMode', max_results: 5 }] : !made.includes('ExitPlanMode') ? ['ExitPlanMode', {}] : null;
    const tool = plans ? step && step[0] : asksPerson ? names.find(n => n === 'AskUserQuestion') : names.includes('Bash') ? 'Bash' : names.includes('PowerShell') ? 'PowerShell' : null, call = tool && (plans || !last.includes('tool_result'));
    const id = Math.random().toString(36).slice(2), usage = { input_tokens: 5, output_tokens: 1 };
    const message = { id: 'msg_' + id, type: 'message', role: 'assistant', model: r.model, content: [], stop_reason: null, stop_sequence: null, usage };
    if (!r.stream) return json({ ...message, content: [{ type: 'text', text: 'ok' }], stop_reason: 'end_turn' });
    const command = runs || tool === 'Bash' && 'touch made-by-click.txt' || 'New-Item made-by-click.txt';
    const block = call ? { type: 'tool_use', id: 'toolu_' + id, name: tool, input: {} } : { type: 'text', text: '' };
    const delta = call ? { type: 'input_json_delta', partial_json: JSON.stringify(step ? step[1] : asksPerson || { command, description: 'make a file' }) } : { type: 'text_delta', text: 'All done.' };
    const events = [['message_start', { message }], ['content_block_start', { index: 0, content_block: block }], ['content_block_delta', { index: 0, delta }], ['content_block_stop', { index: 0 }],
      ['message_delta', { delta: { stop_reason: call ? 'tool_use' : 'end_turn', stop_sequence: null }, usage: { output_tokens: 9 } }], ['message_stop', {}]];
    reply.writeHead(200, { 'content-type': 'text/event-stream' }).end(events.map(([n, d]) => `event: ${n}\ndata: ${JSON.stringify({ type: n, ...d })}\n\n`).join(''));
  });
});

const requests = () => fs.existsSync(asks) ? fs.readdirSync(asks).filter(f => f.endsWith('.json')) : [];
const key = 'sk-ant-test-0000000000000';

// Runs Claude Code in a terminal; `act` sees the request, if there is one, and the keyboard.
async function run(name, act) {
  const work = path.join(base, name);
  fs.mkdirSync(work, { recursive: true });
  const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !/^(CLAUDE|ANTHROPIC)/.test(k)));
  Object.assign(env, { ANTHROPIC_BASE_URL: `http://127.0.0.1:${server.address().port}`, ANTHROPIC_API_KEY: key, CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: '1', DISABLE_AUTOUPDATER: '1' });
  const trusted = { hasTrustDialogAccepted: true, hasCompletedProjectOnboarding: true };
  const known = { hasCompletedOnboarding: true, theme: 'dark', customApiKeyResponses: { approved: [key.slice(-20)], rejected: [] }, projects: { [work.replaceAll('\\', '/')]: trusted, [work]: trusted } };
  fs.writeFileSync(path.join(home, '.claude.json'), JSON.stringify(known));
  const t = pty.spawn('cmd.exe', ['/c', 'claude', '--permission-mode', plans ? 'plan' : 'default', 'make the file'], { cwd: work, env, cols: 110, rows: 40 });
  let screen = '', ended = false;
  t.onData(d => screen += d);
  t.onExit(() => ended = true);
  const flat = () => screen.replace(/\x1b\[[0-9;?>=]*[a-zA-Z]|\x1b\][^\x07\x1b]*(\x07|\x1b\\)/g, ' ').replace(/\s+/g, '');
  const asks = () => /Which(drink|size)|Doyouwant|Wouldyouliketoproceed/.test(flat());
  await until(60, () => asks() || /Alldone/.test(flat()));
  const asked = asks();
  const file = path.join(work, 'made-by-click.txt');
  await act({ asked, t, file, flat, done: () => until(20, () => /Alldone|enied/.test(flat())) });
  if (bad) console.log(flat().slice(-1500));
  if (!ended) t.kill();
  await wait(1000);
}
const click = answer => {
  const name = requests()[0], request = JSON.parse(fs.readFileSync(path.join(asks, name), 'utf8')), to = path.join(asks, name.replace('.json', '.answer'));
  fs.writeFileSync(to + 'x', JSON.stringify({ ...answer, to: request }));
  fs.renameSync(to + 'x', to);
  return request;
};

server.listen(0, '127.0.0.1', async () => {
  fs.mkdirSync(path.dirname(settings), { recursive: true });
  fs.mkdirSync(data, { recursive: true });
  fs.writeFileSync(settings, '{"model": "opus"}');
  fs.writeFileSync(path.join(data, 'settings.json'), JSON.stringify({ language: 'Ko', claude_limits: false, look_for_updates: false, answer_here: true }));
  spawnSync(app, ['--connect-asks']);
  check(fs.readFileSync(settings, 'utf8').includes('PermissionRequest'), 'the questions are connected');
  const own = spawn(app, [], { stdio: 'ignore' });
  await until(20, () => fs.existsSync(path.join(asks, 'open')));

  await run('allow', async ({ asked, file, done }) => {
    check(asked, 'the terminal asks');
    check(await until(15, () => requests().length === 1), 'the program is asked as well');
    if (!requests().length) return;
    const request = click({ allow: true });
    check(JSON.stringify(request).includes('made-by-click'), 'with the whole command');
    check(await done() && fs.existsSync(file), '"Allow" runs it');
  });
  await run('deny', async ({ file, done }) => {
    if (!await until(15, () => requests().length)) return check(false, 'the program is asked again');
    click({ allow: false });
    check(await done() && !fs.existsSync(file), '"Deny" does not');
  });
  await run('typed', async ({ t, file, done }) => {
    if (!await until(15, () => requests().length)) return check(false, 'the program is asked a third time');
    t.write('1');
    check(await done() && fs.existsSync(file), 'an answer in the terminal counts');
    check(await until(15, () => !requests().length), 'and takes the question back');
  });
  // The rule that Claude Code suggests is for all scripts, so the second one runs without a question.
  const always = path.join(base, 'always'), make = `node -e "require('fs').writeFileSync('made-by-click.txt', '')"`;
  fs.mkdirSync(always, { recursive: true });
  fs.writeFileSync(path.join(always, 'package.json'), JSON.stringify({ name: 'always', scripts: { one: make, two: make } }));
  runs = 'npm run one';
  await run('always', async ({ asked, file, done }) => {
    check(asked, 'the terminal asks for a script');
    if (!await until(15, () => requests().length)) return check(false, 'the program is asked for a script');
    console.log(JSON.stringify(click({ allow: true, always: true }).later));
    check(await done() && fs.existsSync(file), '"Always allow" runs it');
    const saved = path.join(always, '.claude', 'settings.local.json'), rules = fs.existsSync(saved) ? fs.readFileSync(saved, 'utf8') : 'nothing';
    check(/\(npm run/.test(rules), `Claude Code has written it down: ${rules.replace(/\s+/g, ' ')}`);
    fs.rmSync(file, { force: true });
  });
  runs = 'npm run two';
  await run('always', async ({ asked, file, done }) => {
    check(await done() && fs.existsSync(file) && !asked && !requests().length, 'and does not ask for the next one');
  });
  runs = null;
  asksPerson = single;
  await run('pick', async ({ asked, done }) => {
    check(asked, 'the terminal shows the question of Claude');
    if (!await until(15, () => requests().length)) return check(false, 'the program gets the question');
    heard = '';
    click({ allow: false, pick: 1 });
    check(await done() && /Which drink\?\\*"=\\*"Coffee/.test(heard), 'the picked answer reaches Claude');
  });
  // As the version before wrote its answers, and then as this one does.
  asksPerson = several;
  await run('several', async ({ asked, done }) => {
    check(asked, 'the terminal shows several questions');
    if (!await until(15, () => requests().length)) return check(false, 'the program gets them all');
    heard = '';
    click({ allow: false, given: [{ picked: [], own: 'Huge, please' }, { picked: [0, 2], own: '' }] });
    const all = await done();
    check(all && /Which size\?\\*"=\\*"Huge, please/.test(heard) && /Which snacks\?\\*"=\\*"Nuts, Fruit/.test(heard), 'own words and several answers reach Claude');
    if (bad) console.log(heard);
  });
  // A plan: ahead with it, and back with some words.
  asksPerson = null;
  plans = true;
  await run('plan', async ({ asked, done, flat }) => {
    check(asked, 'the terminal shows the plan');
    if (!await until(15, () => requests().length)) return check(false, 'the program gets the plan');
    heard = '';
    check(click({ allow: true }).input.plan === PLAN, 'word for word');
    check(await done() && /Approved/.test(flat()) && /manualmode/.test(flat()), 'it goes ahead, and Claude Code still asks about each step');
  });
  await run('replan', async ({ done }) => {
    if (!await until(15, () => requests().length)) return check(false, 'the program gets the next plan');
    heard = '';
    click({ allow: false, given: [{ picked: [], own: 'Use another name, 부탁해요' }] });
    check(await done() && /Use another name, 부탁해요/.test(heard), 'the words about it reach Claude');
  });
  own.kill();
  spawnSync(app, ['--disconnect-asks']);
  check(fs.readFileSync(settings, 'utf8').replace(/\s/g, '') === '{"model":"opus"}', 'the settings are as before');
  fs.rmSync(data, { recursive: true });
  process.exit(bad ? 1 : 0);
});
