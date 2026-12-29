// DotCrew puts the words of the person into a file named after the session. This looks for it once a second and
// submits them as what they are: the person's own words. It also ends a turn when they click "Stop", and runs the
// commands that they send. While they look at the chat, what Claude writes goes into another file as it comes.
// Claude can ask DotCrew to show a web page beside the chat. It reads and writes nothing outside of this folder.
const FOLDER = "@FOLDER@"
const LOOK_EVERY = 1000
// So often it says that this session takes words. DotCrew trusts that for a little longer.
const HERE_EVERY = 30
// Stands below the folder and tells DotCrew what this mod can do. An older one had no such line.
const ABLE = 'stop now live commands'
// DotCrew says every few seconds that somebody looks at the chat.
const WATCHED_FOR = 12_000
// So often the words that are being written go out.
const LIVE_EVERY = 250
// Words that nobody took for so long are not what the person wants now.
const TOO_OLD = 60_000

// So long DotCrew has to say what became of a page. It looks every two seconds, and a page needs a moment to load.
const PAGE_WITHIN = 14_000

// Commands of Claude Code itself that only start work. Others open a window of their own in the terminal, and
// then the session takes nothing until somebody closes it there.
const FINE = new Set(
  ('compact init plan review recap rename code-review simplify security-review deep-research debug verify batch insights ' +
    'loop claude-api dataviz').split(' '),
)

// Some of its commands come in plugins that are part of it, for example /diff in cc-plugin-diff.
const isItsOwn = (c) => c.source === 'builtin' || String(c.plugin || '').startsWith('cc-plugin-')

let session = ''
let looks = 0
let isLooking = false
// DotCrew finds a session that it has just started by its folder.
let folder = ''
// The turn of the conversation itself that runs now. Those of helpers do not count.
let turn = ''
let watched = 0
let writes = { isBusy: false, at: 0, text: '', wanted: '' }

const place = (id, kind) => FOLDER + '/' + id + '.' + kind

async function say($, id, message, state, why) {
  const text = JSON.stringify({ id: message, state, why })
  await $.fs.write(place(id, 'saying'), text)
  await $.fs.rename(place(id, 'saying'), place(id, 'state'))
}

async function submit($, id, message) {
  let why
  try {
    if (message.command) {
      const [, command, args] = /^\/(\S+)\s*([^]*)$/.exec(message.text)
      await $.command.run({ command, args })
    } else {
      // With "now" they go into the turn that runs, after the tools that are at work.
      const result = await $.prompt.submit({ text: message.text, asUser: true, ...(message.now && turn ? { wait: false } : {}) })
      why = result && result.drop
    }
  } catch (e) {
    why = String(e)
  }
  await say($, id, message.id, why ? 'refused' : 'begun', why)
}

async function stop($, id) {
  const wish = JSON.parse(await $.fs.read(place(id, 'stop')))
  await $.fs.remove(place(id, 'stop'))
  if (turn && (await $.clock.now()) - wish.at < TOO_OLD) await $.turn.abort({ turnId: turn })
}

async function noteStop($) {
  if (session && (await $.fs.exists(FOLDER))) await $.fs.write(place(session, 'stopped'), String(await $.clock.now()))
}

// Whether somebody looks at the chat, and for them the commands that this session knows.
async function watch($, id) {
  if (!(await $.fs.exists(place(id, 'watch')))) return (watched = 0)
  const at = Number(await $.fs.read(place(id, 'watch'))) || 0
  const isNew = !watched
  watched = (await $.clock.now()) - at < WATCHED_FOR ? at : 0
  if (!watched || (!isNew && looks % HERE_EVERY !== 1)) return
  const fine = (await $.command.list()).filter((c) => FINE.has(c.name) || !isItsOwn(c))
  const all = fine.map((c) => ({ name: c.name, about: String(c.description || '').slice(0, 200) }))
  await $.fs.write(place(id, 'listing'), JSON.stringify(all))
  await $.fs.rename(place(id, 'listing'), place(id, 'commands'))
}

// The words that Claude is writing. Never waits for the disk: the newest ones go out once the last are there.
async function show($, text) {
  writes.wanted = text
  if (writes.isBusy || !watched) return
  writes.isBusy = true
  try {
    while (writes.wanted !== writes.text && watched) {
      const pause = writes.at + LIVE_EVERY - (await $.clock.now())
      if (pause > 0) await $.clock.sleep(pause)
      writes.text = writes.wanted
      writes.at = await $.clock.now()
      await $.fs.write(place(session, 'living'), JSON.stringify({ at: writes.at, text: writes.text }))
      await $.fs.rename(place(session, 'living'), place(session, 'live'))
    }
  } catch {
    // The transcript has the words as soon as they are complete.
  } finally {
    writes.isBusy = false
  }
}

async function look($) {
  if (isLooking) return
  isLooking = true
  try {
    const id = await $.session.id()
    if (id !== session || looks % HERE_EVERY === 0) {
      // Switched off in DotCrew while this session is open. Writing would bring the folder back.
      if (!(await $.fs.exists(FOLDER))) return
      // After /clear the same process goes on with another session.
      if (session && id !== session) await $.fs.remove(place(session, 'here')).catch(() => {})
      session = id
      await $.fs.write(place(id, 'here'), folder + '\n' + ABLE)
    }
    looks += 1
    if (await $.fs.exists(place(id, 'stop'))) await stop($, id).catch(() => {})
    await watch($, id).catch(() => {})
    if (!(await $.fs.exists(place(id, 'json')))) return
    // Only one side can take the file away. If DotCrew was first, the person has the words back.
    await $.fs.rename(place(id, 'json'), place(id, 'taken'))
    const message = JSON.parse(await $.fs.read(place(id, 'taken')))
    await $.fs.remove(place(id, 'taken'))
    if ((await $.clock.now()) - message.at > TOO_OLD) return await say($, id, message.id, 'refused', 'too old')
    await say($, id, message.id, 'taken')
    // Resolves when the turn begins, which is after the one that runs now.
    void submit($, id, message)
  } catch {
    // The next look tries again.
  } finally {
    isLooking = false
  }
}

const ANSWERS = {
  shown: 'The page is open in the browser beside this chat in DotCrew, and the person can see it.',
  loading: 'The page is open in the browser beside this chat in DotCrew. It is still loading.',
  later: 'DotCrew has the page. The person sees it as soon as they look at this chat in DotCrew.',
  silent: 'DotCrew shows the address, but no server answers there yet. The page opens by itself once one does.',
  trouble: 'DotCrew could not open its browser on this computer.',
  wrong: 'This is not a web address. Only http and https can be opened.',
  unknown: 'DotCrew does not know this session yet. Try again in a moment.',
}

// Asks DotCrew to show a page, and waits for what became of it.
async function openPage($, url) {
  if (typeof url !== 'string' || !url.trim()) return { deny: ANSWERS.wrong }
  const id = await $.session.id()
  if (!(await $.fs.exists(FOLDER))) return { deny: 'Sending to sessions is switched off in DotCrew, so it cannot be reached.' }
  const start = await $.clock.now()
  const wish = start + '-' + Math.random().toString(36).slice(2, 8)
  await $.fs.write(place(id, 'asking'), JSON.stringify({ id: wish, at: start, url: url.trim() }))
  await $.fs.rename(place(id, 'asking'), place(id, 'page'))
  while ((await $.clock.now()) - start < PAGE_WITHIN) {
    await $.clock.sleep(300)
    let answer
    try {
      if (!(await $.fs.exists(place(id, 'opened')))) continue
      answer = JSON.parse(await $.fs.read(place(id, 'opened')))
    } catch {
      continue
    }
    if (answer.id !== wish) continue
    await $.fs.remove(place(id, 'opened')).catch(() => {})
    const text = ANSWERS[answer.state] || ANSWERS.loading
    if (answer.state === 'wrong' || answer.state === 'trouble' || answer.state === 'unknown') return { deny: text }
    return { result: answer.title ? text + ' Its title: ' + answer.title : text }
  }
  await $.fs.remove(place(id, 'page')).catch(() => {})
  return { deny: 'DotCrew did not answer. It is probably not running.' }
}

async function offerPages($) {
  await $.tool.register({
    name: 'open_page',
    title: 'Open a page in DotCrew',
    description:
      'Shows a web page in the browser beside this chat in DotCrew, the app in which the person follows and answers ' +
      'this session. Use it when they ask to open, show or look at a page or a browser "here" or in DotCrew, or to show ' +
      'them the page of a development server that you have started. It only shows the page to the person: you cannot ' +
      'read or click in it.',
    inputSchema: {
      type: 'object',
      properties: { url: { type: 'string', description: 'The address, for example http://localhost:3000 or https://example.com' } },
      required: ['url'],
      additionalProperties: false,
    },
    isDeferred: false,
  })
}

// The Claude app and VS Code show sessions without a terminal. Nobody writes to a script, or to a Claude that
// another one has started.
async function isInApp($) {
  const from = (await $.env.get('CLAUDE_CODE_ENTRYPOINT')) || 'sdk'
  return !from.startsWith('sdk') && (await $.env.get('CLAUDE_CODE_CHILD_SESSION')) !== '1'
}

export function register(on) {
  on('session.start', async ($, e, next) => {
    // Without this folder there is no DotCrew any more.
    if ((e.isInteractive || (await isInApp($))) && (await $.fs.exists(FOLDER).catch(() => false))) {
      folder = e.cwd || ''
      $.clock.every(LOOK_EVERY, () => look($))
      // Without this tool the words of the person get here all the same.
      await offerPages($).catch(() => {})
    }
    return next(e)
  })
  on('turn.start', ($, e, next) => {
    if (e.agentId === undefined) turn = e.turnId
    return next(e)
  })
  on('turn.complete', async ($, e, next) => {
    if (e.agentId === undefined) {
      turn = ''
      // The transcript says nothing about a turn that was ended from here.
      if (e.isAborted) await noteStop($).catch(() => {})
    }
    return next(e)
  })
  on('turn.step', async function* ($, e, next) {
    if (e.agentId !== undefined) return yield* next(e)
    // This mod may have come in the middle of the turn.
    turn = e.turnId
    const answer = next(e)
    let [block, text] = [-1, '']
    for await (const piece of answer) {
      if (piece.kind === 'text') {
        text = piece.index === block ? text + piece.text : piece.text
        block = piece.index
        void show($, text)
      }
      yield piece
    }
    return await answer.result
  })
  on('tool.run', { tool: 'mcp__dotcrew__open_page' }, ($, e) => openPage($, e.url))
  on('session.end', async ($, e, next) => {
    for (const kind of ['here', 'live', 'commands']) await $.fs.remove(place(e.sessionId, kind)).catch(() => {})
    return next(e)
  })
}
