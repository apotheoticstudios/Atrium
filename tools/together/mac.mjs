// The real Atrium with its four tools on a Mac, in a made-up world, to look at and to try.
//
//   node tools/together/mac.mjs start [new | large]   builds and opens it, and stays until it is closed.
//                                             `new` makes a new world, and `large` one like a long mod list
//   node tools/together/mac.mjs do "<script>"   runs a script in its window and prints what it returns
//   node tools/together/mac.mjs picture <png>   takes a picture of its window. It can be empty while the screen is locked
//   node tools/together/mac.mjs page            keeps what the window shows as a page without a program, to look at in
//                                             any browser, in any size. This works while the screen is locked too
//   node tools/together/mac.mjs check [light]   goes through all pages, and says which text or button is hard to read or use
//   node tools/together/mac.mjs play            leaves behind what a game would, for the clothes and looks saved before
//   node tools/together/mac.mjs stop
//
// Close it with `stop` as soon as the check is done. After ten minutes without a script or a picture it closes by
// itself, and also when the session or the terminal that opened it is gone.
//
// A script can use, all with await: press(name, where?), type(name, text), until(text), words(), sleep(ms),
// size(width, height).
//   do "await press('Tools'); await press('Run NPC clothing'); return words()"
// After a change of the pages: `npx vite build`, then do "location.reload()". After a change of the Rust part: start.
//
// It has its own folder in `target/mac`, its own name and its own home, so it never sees the real library, the
// real password store or a real Skyrim. Each checkout has its own port and name, so several can be open.
import { execFileSync, spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import {
  cpSync,
  existsSync,
  mkdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs'
import http from 'node:http'
import { extname, join, resolve } from 'node:path'
import { check } from './check.mjs'

const root = resolve(import.meta.dirname, '../..')
const home = join(root, 'target/mac')
const port = 4300 + (createHash('sha256').update(root).digest().readUInt16LE() % 600)
const at = `http://127.0.0.1:${port}`
const [command, given] = process.argv.slice(2)
const PATIENCE = 10 * 60_000

/** Runs in the window. It asks this program for scripts, because nothing can reach into a window of WebKit. */
async function driver() {
  // The server waits, since macOS nearly halts the timers of a window that nobody sees.
  const sleep = (ms) =>
    fetch('/try/sleep?' + ms).catch(() => new Promise((done) => setTimeout(done, ms)))
  const size = async (width, height) => {
    const value = { Logical: { width, height } }
    await __TAURI_INTERNALS__.invoke('plugin:window|set_size', { label: 'main', value })
    await sleep(500)
  }
  const front = () => [...document.querySelectorAll('dialog[open]')].at(-1) ?? document.body
  const words = () => front().innerText
  const faults = []
  addEventListener('error', (event) => faults.push(String(event.error?.stack ?? event.message)))
  addEventListener('unhandledrejection', ({ reason }) =>
    faults.push(String(reason?.stack ?? JSON.stringify(reason))),
  )
  async function wait(what, ask, seconds = 40) {
    for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(100)) {
      const found = ask()
      if (found) return found
    }
    throw new Error(`Waited ${seconds} s for ${what}. The window says:\n${words().slice(0, 600)}`)
  }
  const until = (text, seconds) => wait(`“${text}”`, () => words().includes(text), seconds)
  const named = (name) => (e) =>
    [
      e.getAttribute('aria-label'),
      e.innerText?.trim(),
      e.innerText?.split('\n')[0].trim(),
      e.placeholder,
    ].includes(name) && !e.disabled
  async function press(name, where = '') {
    const all = `${where} :is(button, a, summary, input, [role=tab], [role=option])`
    const one = await wait(`something named “${name}”`, () =>
      [...front().querySelectorAll(all)].find((e) => named(name)(e) && e.checkVisibility()),
    )
    one.scrollIntoView({ block: 'nearest' })
    const { x, y, width, height } = one.getBoundingClientRect()
    const place = { bubbles: true, clientX: x + width / 2, clientY: y + height / 2 }
    // What lies over it would get the click of a user.
    const hit = document.elementFromPoint(place.clientX, place.clientY)
    if (hit && !one.contains(hit) && !hit.contains(one))
      throw new Error(`“${name}” is covered by ${hit.outerHTML.slice(0, 200)}`)
    for (const kind of ['pointerdown', 'mousedown', 'pointerup', 'mouseup'])
      one.dispatchEvent(
        new (kind[0] === 'p' ? PointerEvent : MouseEvent)(kind, { ...place, cancelable: true }),
      )
    if (one.matches('input')) one.focus()
    one.click()
    await sleep(250)
  }
  async function type(name, text) {
    const field = await wait(`a field named “${name}”`, () =>
      [...front().querySelectorAll('input, textarea, select')].find(
        (e) => named(name)(e) || e.labels?.[0]?.innerText.trim() === name,
      ),
    )
    const kind = Object.getPrototypeOf(field)
    Object.getOwnPropertyDescriptor(kind, 'value').set.call(field, text)
    for (const event of ['input', 'change'])
      field.dispatchEvent(new Event(event, { bubbles: true }))
    await sleep(250)
  }
  const Script = Object.getPrototypeOf(driver).constructor
  for (;;) {
    const { id, script } = await fetch('/try/next')
      .then((answer) => answer.json())
      .catch(() => sleep(1000).then(() => ({})))
    if (!id) continue
    const answer = { id }
    const tools = { press, type, until, words, wait, sleep, size, front, faults }
    try {
      const run = new Script(...Object.keys(tools), script)
      answer.is = await run(...Object.values(tools))
    } catch (error) {
      answer.fault = String(error?.message ?? error)
    }
    if (faults.length) answer.faults = faults.splice(0)
    await fetch('/try/answer', { method: 'POST', body: JSON.stringify(answer) })
  }
}

const read = async (stream) => {
  let all = ''
  for await (const part of stream) all += part
  return all
}

/** The Claude session that this was started from, if there is one. */
function sessionOf(pid = process.ppid) {
  if (pid <= 1) return
  const said = execFileSync('ps', ['-o', 'ppid=,comm=', '-p', pid], { encoding: 'utf8' }).trim()
  return said.endsWith('/claude') ? pid : sessionOf(parseInt(said))
}
function isGone(pid) {
  try {
    return !process.kill(pid, 0)
  } catch {
    return true
  }
}

/** `world` is another one for each new world. What the page kept of the last one would mislead it. */
function serve(world, session) {
  const kinds = {
    '.html': 'text/html',
    '.js': 'text/javascript',
    '.css': 'text/css',
    '.svg': 'image/svg+xml',
    '.woff2': 'font/woff2',
    '.png': 'image/png',
  }
  const asked = []
  const waiting = new Map()
  let next, window
  let used = Date.now()
  const hand = () => {
    if (next && asked.length) {
      next.end(JSON.stringify(asked.shift()))
      next = undefined
    }
  }
  const server = http.createServer(async (question, answer) => {
    const path = new URL(question.url, at).pathname
    if (path === '/try/sleep')
      return setTimeout(() => answer.end(), Number(question.url.split('?')[1]))
    if (path === '/try/next') {
      next = answer
      // A page that loads again leaves its question behind.
      answer.on('close', () => {
        if (next === answer) next = undefined
      })
      return hand()
    }
    if (path === '/try/ask') {
      const id = crypto.randomUUID()
      waiting.set(id, answer)
      answer.on('close', () => {
        waiting.delete(id)
        used = Date.now()
      })
      asked.push({ id, script: await read(question) })
      return hand()
    }
    if (path === '/try/answer') {
      const said = await read(question)
      waiting.get(JSON.parse(said).id)?.end(said)
      return answer.end()
    }
    if (path === '/try/window') {
      used = Date.now()
      return answer.end(String(window.pid))
    }
    if (path === '/try/stop') {
      answer.end()
      return window.kill()
    }
    const file = join(root, 'dist', path === '/' ? 'index.html' : path)
    if (!existsSync(file)) return answer.writeHead(404).end()
    answer.setHeader('content-type', kinds[extname(file)] ?? 'application/octet-stream')
    answer.setHeader('cache-control', 'no-store')
    if (path !== '/') return answer.end(readFileSync(file))
    const fresh = `if (localStorage.world !== '${world}') {
      localStorage.clear()
      localStorage.world = '${world}'
    }`
    const script = `<script>${fresh}\naddEventListener('load', ${driver})</script></head>`
    answer.end(readFileSync(file, 'utf8').replace('</head>', () => script))
  })
  server.listen(port, '127.0.0.1')
  return (opened) => {
    window = opened
    window.on('exit', (code) => process.exit(code ?? 0))
    for (const signal of ['SIGHUP', 'SIGINT', 'SIGTERM']) process.on(signal, () => window.kill())
    const close = (why) => {
      console.log(`Atrium closes, since ${why}.`)
      window.kill()
    }
    setInterval(() => {
      if (session && isGone(session)) close('the session that opened it is gone')
      // A script that still runs is use too.
      else if (!waiting.size && Date.now() - used > PATIENCE)
        close('nobody used it for ten minutes')
    }, 10_000)
  }
}

function start() {
  // Before the build, while the shell that started this is still there.
  const session = sessionOf()
  const run = (program, args, env) =>
    execFileSync(program, args, { cwd: root, stdio: 'inherit', env: { ...process.env, ...env } })
  // Atrium only opens once for each name.
  const identifier = `studio.apotheotic.atrium.try${port}`
  // So that a script can also try the smallest window.
  const sizes = {
    identifier: 'try',
    windows: ['main'],
    permissions: ['core:window:allow-set-size'],
  }
  // It goes on behind other windows and on a locked screen, where macOS would halt it.
  const real = JSON.parse(readFileSync(join(root, 'src-tauri/tauri.conf.json'), 'utf8'))
  const windows = [{ ...real.app.windows[0], backgroundThrottling: 'disabled' }]
  const app = { windows, security: { capabilities: ['main', sizes] } }
  const config = JSON.stringify({
    identifier,
    productName: 'Atrium Try',
    build: { devUrl: at },
    app,
  })
  run('npx', ['vite', 'build', '--logLevel', 'warn'])
  const parts = ['outfits', 'clothing', 'looks', 'settings'].flatMap((tool) => [
    '-p',
    `atrium-${tool}`,
  ])
  run('cargo', ['build', '--locked', '-p', 'atrium', ...parts], { TAURI_CONFIG: config })
  run('cargo', ['build', '--locked', '-p', 'atrium-storage', '--example', 'bridge'])
  run('cargo', ['build', '--locked', '-p', 'atrium-clothing', '--example', 'mesh'])
  // The examples of Atrium's crate have the same names, so the programs get a folder of their own.
  const programs = join(home, 'programs')
  mkdirSync(programs, { recursive: true })
  for (const name of ['', '-outfits', '-clothing', '-looks', '-settings'])
    cpSync(join(root, `target/debug/atrium${name}`), join(programs, `atrium${name}`))
  // Only Windows can make the real ones. Here nothing loads them.
  for (const name of ['AtriumLooks.dll', 'AtriumSettings.dll'])
    writeFileSync(join(programs, name), 'made up')
  const library = join(home, 'home/Library/Application Support', identifier)
  if (given) rmSync(join(home, 'home'), { recursive: true, force: true })
  if (!existsSync(library)) {
    const examples = join(root, 'target/debug/examples')
    const world = join(import.meta.dirname, 'world.py')
    run('python3', [world, library, join(examples, 'bridge'), join(examples, 'mesh'), given ?? ''])
  }
  const opened = serve(statSync(library).birthtimeMs, session)
  opened(
    spawn(join(programs, 'atrium'), {
      stdio: 'inherit',
      env: { ...process.env, HOME: join(home, 'home') },
    }),
  )
  console.log(`Atrium is open. Port ${port}`)
}

/** The number of the window that belongs to a program, for `screencapture`. */
function windowOf(pid) {
  const script = `ObjC.import('CoreGraphics')
    const all = ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo(0, 0)))
    // It also has one that nobody sees, without a name.
    const own = all.filter((w) => w.kCGWindowOwnerPID === ${pid} && w.kCGWindowLayer === 0)
    ;(own.find((w) => w.kCGWindowIsOnscreen) ?? own.find((w) => w.kCGWindowName))?.kCGWindowNumber`
  return execFileSync('osascript', ['-l', 'JavaScript', '-e', script], { encoding: 'utf8' }).trim()
}

/** Runs in the window too. What somebody typed or chose is not in the text of a page. */
function still() {
  for (const e of document.querySelectorAll('input')) {
    e.setAttribute('value', e.value)
    e.toggleAttribute('checked', e.checked)
  }
  for (const e of document.querySelectorAll('textarea')) e.textContent = e.value
  for (const e of document.querySelectorAll('option')) e.toggleAttribute('selected', e.selected)
  const page = document.documentElement.cloneNode(true)
  for (const e of page.querySelectorAll('script')) e.remove()
  const open = document.createElement('script')
  open.textContent = `for (const e of document.querySelectorAll('dialog[open]')) {
    e.removeAttribute('open')
    e.showModal()
  }`
  page.querySelector('body').append(open)
  return '<!doctype html>' + page.outerHTML
}

/** Skyrim cannot run here, so these are its logs: 45 people came near, and all of them got something. */
function play() {
  const names = ['Hulda', 'Belethor', 'Carlotta', 'Ysolda', 'Whiterun Guard']
  const people = Array.from({ length: 45 }, (_, n) => [
    names[n % names.length],
    (0x1a000 + n).toString(16).toUpperCase().padStart(8, '0'),
  ])
  const clothes = people.flatMap(([name, id]) => [
    `[📦] Distribution for "${name}" [ACHR:${id}] (Base: "${name}" [NPC_:${id}])`,
    '[📦] \tOTFT',
    '[📦] \t\tSet "New" [OTFT:FE000801] @ ~Atrium clothing_DISTR.ini',
  ])
  const logs = {
    'po3_SpellPerkItemDistributor.log': [
      'po3_SpellPerkItemDistributor v7.3.3',
      '\tINI : Data\\~Atrium clothing_DISTR.ini',
      ...clothes,
    ].map((line) => `[21:40:07:123] ${line}`),
    'AtriumLooks.log': [
      'AtriumLooks v1.0.0',
      '2104 adults are known, and 1900 of them have a look.',
      ...people.map(([name, id]) => `${name} ${id}: shape "Slim"`),
    ].map((line) => `[21:40:07.123] [ 412 ] [I] ${line}`),
  }
  const folder = join(home, 'home/Documents/My Games/Skyrim Special Edition/SKSE')
  mkdirSync(folder, { recursive: true })
  for (const [name, lines] of Object.entries(logs))
    writeFileSync(join(folder, name), lines.map((line) => line + '\r\n').join(''))
}

if (command === 'start') start()
else if (command === 'play') play()
else if (command === 'page') {
  const answer = await fetch(`${at}/try/ask`, { method: 'POST', body: `return (${still})()` })
  writeFileSync(join(root, 'dist/page.html'), (await answer.json()).is)
  console.log(`${at}/page.html`)
} else if (command === 'do' || command === 'check') {
  const theme = given === 'light' ? given : 'dark'
  const all = `document.documentElement.dataset.theme = '${theme}'
    return (${check})({ press, sleep, wait, front })`
  const script = command === 'do' ? given : all
  const answer = await fetch(`${at}/try/ask`, { method: 'POST', body: script })
  const { is, fault, faults } = await answer.json()
  if (is !== undefined) console.log(typeof is === 'string' ? is : JSON.stringify(is, null, 1))
  if (faults) console.error('Faults in the page:\n' + faults.join('\n'))
  if (fault) console.error(fault)
  process.exitCode = fault || faults ? 1 : 0
} else if (command === 'picture') {
  const pid = await fetch(`${at}/try/window`).then((answer) => answer.text())
  execFileSync('screencapture', ['-x', '-o', `-l${windowOf(pid)}`, resolve(given)])
} else if (command === 'stop') await fetch(`${at}/try/stop`)
else
  console.error(
    'start [new | large] | do "<script>" | picture <png> | page | check [light] | play | stop',
  )
