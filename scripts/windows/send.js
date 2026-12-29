// The real Claude Code takes words that DotCrew hands over, as the person's own. The model is a stand-in, so nobody
// has to log in. Run it after permission.js, which installs node-pty. Only for GitHub's computer: it uses the
// settings of the person.
if (!process.env.GITHUB_ACTIONS) throw 'this would touch your own settings';
const { spawnSync, spawn } = require('child_process'), fs = require('fs'), os = require('os'), path = require('path'), http = require('http');
const app = path.resolve(process.argv[2]), base = path.join(process.env.RUNNER_TEMP, 'permission'), data = path.join(process.env.APPDATA, 'DotCrew');
const home = os.homedir(), mod = path.join(home, '.claude', 'skills', 'dotcrew'), words = path.join(data, 'words'), work = path.join(base, 'send');
let bad = 0;
const check = (ok, what) => { console.log(`${ok ? 'ok' : 'NOT OK'}: ${what}`); if (!ok) bad++; };
const wait = ms => new Promise(done => setTimeout(done, ms));
const until = async (secs, what) => { for (let i = 0; i < secs * 5; i++) { const v = what(); if (v) return v; await wait(200); } };
const pty = require(path.join(base, 'node_modules', 'node-pty'));

const heard = [];
const textOf = c => typeof c === 'string' ? c : c.map(p => p.text || '').join('\n');
const server = http.createServer((request, reply) => {
  let body = '';
  request.on('data', d => body += d).on('end', async () => {
    const json = d => reply.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(d));
    if (request.method !== 'POST' || request.url.includes('count_tokens')) return json({ input_tokens: 10 });
    const r = JSON.parse(body || '{}'), id = Math.random().toString(36).slice(2);
    const message = { id: 'msg_' + id, type: 'message', role: 'assistant', model: r.model, content: [], stop_reason: null, stop_sequence: null, usage: { input_tokens: 5, output_tokens: 1 } };
    if (!r.stream || !(r.tools || []).length) return json({ ...message, content: [{ type: 'text', text: 'ok' }], stop_reason: 'end_turn' });
    const last = textOf(r.messages.at(-1).content);
    heard.push({ text: last, at: Date.now() });
    if (last.includes('take your time')) await wait(6000);
    const events = [['message_start', { message }], ['content_block_start', { index: 0, content_block: { type: 'text', text: '' } }], ['content_block_delta', { index: 0, delta: { type: 'text_delta', text: 'All done.' } }],
      ['content_block_stop', { index: 0 }], ['message_delta', { delta: { stop_reason: 'end_turn', stop_sequence: null }, usage: { output_tokens: 9 } }], ['message_stop', {}]];
    reply.writeHead(200, { 'content-type': 'text/event-stream' }).end(events.map(([n, d]) => `event: ${n}\ndata: ${JSON.stringify({ type: n, ...d })}\n\n`).join(''));
  });
});

const files = kind => fs.existsSync(words) ? fs.readdirSync(words).filter(f => f.endsWith('.' + kind)) : [];
// As the program writes it: under another name first.
function send(session, id, text) {
  const to = path.join(words, session + '.json');
  fs.writeFileSync(to + 'x', JSON.stringify({ id, at: Date.now(), text }));
  fs.renameSync(to + 'x', to);
}
const state = (session, id) => { try { const s = JSON.parse(fs.readFileSync(path.join(words, session + '.state'), 'utf8')); return s.id === id ? s.state : ''; } catch { return ''; } };

server.listen(0, '127.0.0.1', async () => {
  fs.mkdirSync(work, { recursive: true });
  fs.mkdirSync(path.join(home, '.claude'), { recursive: true });
  fs.mkdirSync(data, { recursive: true });
  fs.writeFileSync(path.join(home, '.claude', 'settings.json'), '{"model": "opus"}');
  fs.writeFileSync(path.join(data, 'settings.json'), JSON.stringify({ language: 'Ko', claude_limits: false, look_for_updates: false, send_tasks: true }));
  spawnSync(app, ['--connect-send']);
  const script = path.join(mod, 'hooks', 'register.js');
  check(fs.existsSync(script) && fs.readFileSync(script, 'utf8').includes(JSON.stringify(words.replaceAll('\\', '/'))), 'the mod is there and knows the folder');
  fs.appendFileSync(script, '// from an older version\n');
  const own = spawn(app, [], { stdio: 'ignore' });
  check(await until(20, () => !fs.readFileSync(script, 'utf8').includes('older version')), 'the program brings it up to date when it starts');

  const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !/^(CLAUDE|ANTHROPIC)/.test(k))), key = 'sk-ant-test-0000000000000';
  Object.assign(env, { ANTHROPIC_BASE_URL: `http://127.0.0.1:${server.address().port}`, ANTHROPIC_API_KEY: key, CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: '1', DISABLE_AUTOUPDATER: '1' });
  const trusted = { hasTrustDialogAccepted: true, hasCompletedProjectOnboarding: true };
  fs.writeFileSync(path.join(home, '.claude.json'), JSON.stringify({ hasCompletedOnboarding: true, theme: 'dark', customApiKeyResponses: { approved: [key.slice(-20)], rejected: [] }, projects: { [work.replaceAll('\\', '/')]: trusted, [work]: trusted } }));
  const t = pty.spawn('cmd.exe', ['/c', 'claude', 'hello'], { cwd: work, env, cols: 110, rows: 40 });
  let screen = '', ended = false;
  t.onData(d => screen += d);
  t.onExit(() => ended = true);

  const here = await until(60, () => files('here')[0]);
  check(here, 'the session says that it is there');
  if (here) {
    const real = f => { try { return fs.realpathSync.native(f).toLowerCase(); } catch { return f; } };
    check(real(fs.readFileSync(path.join(words, here), 'utf8').split('\n')[0]) === real(work), 'and in which folder');
    const session = here.replace('.here', ''), text = '첫 줄 "따옴표"\n둘째 줄 `C:\\work` %PATH%';
    await until(30, () => heard.length);
    await wait(2000);
    send(session, 'one', text);
    check(await until(20, () => state(session, 'one') === 'begun'), 'it takes the words and begins');
    check(await until(5, () => heard.some(h => h.text.includes(text))), 'Claude gets them word for word');
    check(!files('json').length && !files('taken').length, 'and no copy of them stays');
    await wait(1500);
    send(session, 'two', 'take your time');
    await until(20, () => heard.some(h => h.text.includes('take your time')));
    send(session, 'three', 'and then this');
    check(await until(5, () => state(session, 'three') === 'taken') && !heard.some(h => h.text.includes('and then this')), 'while it works, the next words wait');
    check(await until(20, () => heard.some(h => h.text.includes('and then this'))) && await until(5, () => state(session, 'three') === 'begun'), 'and begin after that');
    await wait(1500);
    // As long as a message of DotCrew can be.
    const long = Array.from({ length: 5000 }, (_, i) => `  "${i}": "값 ${i}",`).join('\n').slice(0, 100000);
    send(session, 'four', 'look at this\n' + long);
    check(await until(20, () => heard.some(h => h.text.includes(long))) && await until(5, () => state(session, 'four') === 'begun'), `a long text arrives whole: ${long.length} characters`);
    await wait(1500);
    t.write('/exit');
    await wait(700);
    t.write('\r');
    check(await until(20, () => !files('here').length), 'a session that ends says goodbye');
  }
  if (bad) console.log(screen.replace(/\x1b\[[0-9;?>=]*[a-zA-Z]|\x1b\][^\x07\x1b]*(\x07|\x1b\\)/g, ' ').replace(/\s+/g, ' ').slice(-2500), heard.map(h => h.text.slice(-300)));
  if (!ended) t.kill();
  own.kill();
  await wait(1000);
  spawnSync(app, ['--disconnect-send']);
  check(!fs.existsSync(mod) && !fs.existsSync(words), 'switched off, nothing of it is left');
  fs.rmSync(data, { recursive: true });
  process.exit(bad ? 1 : 0);
});
