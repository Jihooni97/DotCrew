// DotCrew puts the words of the person into a file named after the session. This looks for it once a second and
// submits them as what they are: the person's own words. It reads and writes nothing outside of this folder.
const FOLDER = "@FOLDER@"
const LOOK_EVERY = 1000
// So often it says that this session takes words. DotCrew trusts that for a little longer.
const HERE_EVERY = 30
// Words that nobody took for so long are not what the person wants now.
const TOO_OLD = 60_000

let session = ''
let looks = 0
let isLooking = false
// DotCrew finds a session that it has just started by its folder.
let folder = ''

const place = (id, kind) => FOLDER + '/' + id + '.' + kind

async function say($, id, message, state, why) {
  const text = JSON.stringify({ id: message, state, why })
  await $.fs.write(place(id, 'saying'), text)
  await $.fs.rename(place(id, 'saying'), place(id, 'state'))
}

async function submit($, id, message) {
  let why
  try {
    const result = await $.prompt.submit({ text: message.text, asUser: true })
    why = result && result.drop
  } catch (e) {
    why = String(e)
  }
  await say($, id, message.id, why ? 'refused' : 'begun', why)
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
      await $.fs.write(place(id, 'here'), folder)
    }
    looks += 1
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
    }
    return next(e)
  })
  on('session.end', async ($, e, next) => {
    await $.fs.remove(place(e.sessionId, 'here')).catch(() => {})
    return next(e)
  })
}
