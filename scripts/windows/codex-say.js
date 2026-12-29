// Words from the chat of DotCrew reach the real Codex, which has the session open. The model is a stand-in, so nobody
// has to log in. It needs a debug build, whose keys can be pressed without a person: DOTCREW_KEYS. Only for GitHub's
// computer: it uses the settings of the person.
if (!process.env.GITHUB_ACTIONS) throw 'this would touch your own settings';
const { spawn, execSync } = require('child_process'), fs = require('fs'), os = require('os'), path = require('path'), http = require('http');
const app = path.resolve(process.argv[2]), base = path.join(process.env.RUNNER_TEMP, 'codex-say'), work = path.join(base, 'My 앱'), data = path.join(process.env.APPDATA, 'DotCrew'), codex = path.join(os.homedir(), '.codex');
let bad = 0;
const check = (ok, what) => { console.log(`${ok ? 'ok' : 'NOT OK'}: ${what}`); if (!ok) bad++; };
const wait = ms => new Promise(done => setTimeout(done, ms));
const until = async (secs, what) => { for (let i = 0; i < secs * 5; i++) { const v = what(); if (v) return v; await wait(200); } };
fs.mkdirSync(work, { recursive: true });
execSync('npm install @openai/codex', { cwd: base, stdio: 'inherit' });
// The program itself, as the app of OpenAI has it, and not the script around it.
const files = d => fs.readdirSync(d, { withFileTypes: true }).flatMap(e => e.isDirectory() ? files(path.join(d, e.name)) : [path.join(d, e.name)]);
const program = files(path.join(base, 'node_modules', '@openai')).find(f => path.basename(f) === 'codex.exe');
console.log(program, String(execSync(`"${program}" --version`)).trim());

// Each answer takes six seconds, so that words can come in the middle of a turn.
const server = http.createServer((request, reply) => {
  request.resume().on('end', async () => {
    if (request.method !== 'POST') return reply.writeHead(200, { 'content-type': 'application/json' }).end('{"data":[],"models":[]}');
    await wait(6000);
    const id = 'r' + Math.random().toString(36).slice(2), item = { type: 'message', role: 'assistant', id: 'm' + id, content: [{ type: 'output_text', text: 'All done.' }] };
    const usage = { input_tokens: 1, input_tokens_details: null, output_tokens: 1, output_tokens_details: null, total_tokens: 2 };
    const events = [{ type: 'response.created', response: { id } }, { type: 'response.output_item.done', item }, { type: 'response.completed', response: { id, usage } }];
    reply.writeHead(200, { 'content-type': 'text/event-stream' }).end(events.map(e => `event: ${e.type}\ndata: ${JSON.stringify(e)}\n\n`).join(''));
  });
});

server.listen(0, '127.0.0.1', async () => {
  fs.mkdirSync(codex, { recursive: true });
  fs.mkdirSync(data, { recursive: true });
  fs.writeFileSync(path.join(codex, 'config.toml'), `model = "gpt-test"\nmodel_provider = "fake"\ncheck_for_update_on_startup = false\n[windows]\nsandbox = "unelevated"\n[analytics]\nenabled = false
[model_providers.fake]\nname = "fake"\nbase_url = "http://127.0.0.1:${server.address().port}/v1"\nwire_api = "responses"\nrequires_openai_auth = false\nsupports_websockets = false\n`);
  fs.writeFileSync(path.join(data, 'settings.json'), JSON.stringify({ language: 'Ko', claude_limits: false, look_for_updates: false, show_resting: true }));
  const holder = spawn(program, ['app-server'], { cwd: work, stdio: ['pipe', 'pipe', 'ignore'] });
  let said = '', count = 0, own;
  holder.stdout.on('data', d => said += d);
  const tell = what => holder.stdin.write(JSON.stringify(what) + '\n');
  const ask = async (method, params) => {
    const id = ++count;
    tell({ id, method, params });
    return until(20, () => said.split('\n').slice(0, -1).map(l => JSON.parse(l)).find(a => a.id === id && !a.method));
  };
  try {
    await ask('initialize', { clientInfo: { name: 'trial', version: '1' }, capabilities: { experimentalApi: true } });
    tell({ method: 'initialized' });
    const thread = (await ask('thread/start', { cwd: work })).result.thread.id;
    await ask('turn/start', { threadId: thread, input: [{ type: 'text', text: 'the first task' }] });
    const sessions = path.join(codex, 'sessions'), log = await until(20, () => fs.existsSync(sessions) && files(sessions).find(f => f.includes(thread)));
    const lines = () => fs.readFileSync(log, 'utf8').split('\n').filter(Boolean).map(l => { try { return JSON.parse(l); } catch { return {}; } });
    const ended = () => lines().filter(l => l.payload?.type === 'task_complete').length;
    const mine = () => lines().map(l => l.payload?.item).filter(i => i?.client_id?.startsWith('dotcrew-')).map(i => i.content[0].text);
    check(await until(30, () => ended() === 1), 'Codex has the session open and rests');

    // The app puts the path together with these strokes.
    const env = { ...process.env, DOTCREW_CHAT: path.join(os.homedir(), '.codex/sessions').replace(/\\sessions$/, '/sessions') + log.slice(sessions.length) };
    env.DOTCREW_KEYS = '8 say 로그인 고쳐줘|9 Enter|12 say and then the tests|13 paste 3000|14 Enter|40 say too late|50 Enter|54 .';
    const long = Array.from({ length: 3000 }, (_, i) => `  "${i}": "value",`).join('\n');
    let out = '';
    own = spawn(app, [], { env, stdio: ['ignore', 'ignore', 'pipe'] });
    own.stderr.on('data', d => out += d);
    const started = Date.now();
    check(await until(40, () => mine().length >= 1) && mine()[0] === '로그인 고쳐줘', `the words reach Codex: ${mine()}`);
    check(await until(40, () => mine().length >= 2 && ended() === 3) && mine()[1] === 'and then the tests' + long, `and so do the next ones, with all of a long text that was pasted: ${mine()[1]?.length} of ${18 + long.length} characters`);
    // The person writes while Codex is still there, and sends after it has gone.
    await until(60, () => Date.now() - started > 44000);
    holder.stdin.end();
    check(await until(20, () => holder.exitCode !== null), 'Codex ends');
    await until(90, () => Date.now() - started > 58000);
    check(/54s/.test(out) && mine().length === 2 && /draft Some\("too late"\)/.test(out.split('54s').pop()), 'without Codex the words stay in the field');
    execSync(`tasklist /FI "IMAGENAME eq codex.exe"`).toString().includes('codex.exe') ? check(false, 'a Codex of DotCrew still runs') : check(true, 'nothing of Codex is left');
    if (bad) console.log(out.slice(-4000));
  } catch (e) {
    check(false, e.stack || e);
  }
  own?.kill();
  holder.kill();
  await wait(1000);
  fs.rmSync(data, { recursive: true, force: true });
  fs.rmSync(path.join(codex, 'sessions'), { recursive: true, force: true });
  process.exit(bad ? 1 : 0);
});
