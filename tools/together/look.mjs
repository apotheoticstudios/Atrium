// node look.mjs <atrium.exe> <folder for pictures>
// Starts the finished Atrium on Windows, opens each of the four tools as a user does, and takes pictures.
// It needs a library from world.py where Atrium looks for one, and this first, as an administrator, so that the
// window can be reached: reg add HKLM\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments
//   /v atrium.exe /d --remote-debugging-port=9222
import { spawn } from 'node:child_process'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'

const [program, folder] = process.argv.slice(2)
mkdirSync(folder, { recursive: true })
const PORT = 9222
const atrium = spawn(program, { stdio: 'inherit' })
const faults = []

async function until(what, ask, seconds = 40) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(200)) {
    const answer = await ask().catch(() => undefined)
    if (answer) return answer
  }
  throw new Error(`Waited ${seconds} s for ${what}`)
}

let there
const page = await until('the window of Atrium', async () => {
  there = await fetch(`http://127.0.0.1:${PORT}/json`).then((answer) => answer.json(), String)
  return there.find(({ type, url }) => type === 'page' && !/(sitebar|progress)\.html/.test(url))
}).catch((error) => {
  console.error('What is there:', there, 'Atrium has ended:', atrium.exitCode)
  atrium.kill()
  throw error
})
const socket = new WebSocket(page.webSocketDebuggerUrl)
await new Promise((open, fail) => ((socket.onopen = open), (socket.onerror = fail)))
const waiting = new Map()
let count = 0
socket.onmessage = ({ data }) => {
  const { id, result, error, method, params } = JSON.parse(data)
  if (method === 'Runtime.exceptionThrown')
    faults.push(params.exceptionDetails.exception?.description ?? params.exceptionDetails.text)
  if (method === 'Log.entryAdded' && params.entry.level === 'error')
    faults.push(`${params.entry.text} ${params.entry.url ?? ''}`)
  const [done, fail] = waiting.get(id) ?? []
  if (error) fail?.(new Error(error.message))
  else done?.(result)
}
const send = (method, params = {}) =>
  new Promise((done, fail) => {
    waiting.set(++count, [done, fail])
    socket.send(JSON.stringify({ id: count, method, params }))
  })
/** Runs `ask(...given)` in the page. */
async function inside(ask, ...given) {
  const expression = `(${ask})(...${JSON.stringify(given)})`
  const { result, exceptionDetails } = await send('Runtime.evaluate', {
    expression,
    awaitPromise: true,
    returnByValue: true,
  })
  if (exceptionDetails)
    throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text)
  return result.value
}
const words = () =>
  inside(() => ([...document.querySelectorAll('dialog[open]')].at(-1) ?? document.body).innerText)
const reads = (text) => until(`“${text}”`, async () => (await words()).includes(text))
/** Presses what has this name, with a real click, in the window that is in front. */
async function press(name, where = '') {
  const [x, y] = await until(`something to press named “${name}”`, () =>
    inside(
      (name, where) => {
        const front = [...document.querySelectorAll('dialog[open]')].at(-1) ?? document
        const named = (e) =>
          [
            e.getAttribute('aria-label'),
            e.innerText?.trim(),
            e.innerText?.split('\n')[0].trim(),
          ].includes(name)
        const one = [...front.querySelectorAll(`${where} :is(button, a)`)].find(
          (e) => named(e) && !e.disabled && e.checkVisibility(),
        )
        one?.scrollIntoView({ block: 'center' })
        const { x, y, width, height } = one?.getBoundingClientRect() ?? {}
        return one && [x + width / 2, y + height / 2]
      },
      name,
      where,
    ),
  )
  for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased'])
    await send('Input.dispatchMouseEvent', {
      type,
      x,
      y,
      button: type === 'mouseMoved' ? 'none' : 'left',
      clickCount: 1,
    })
  await sleep(300)
}
const windows = () => inside(() => document.querySelectorAll('dialog[open]').length)
/** Closes the window in front, not only what it says. It can fade away for a moment. */
async function close() {
  const before = await windows()
  await press('Close', 'footer')
  await until('the window to close', async () => (await windows()) < before)
}
async function picture(name) {
  await sleep(700)
  const { data } = await send('Page.captureScreenshot', { format: 'png' })
  writeFileSync(join(folder, `${name}.png`), Buffer.from(data, 'base64'))
  writeFileSync(join(folder, `${name}.txt`), await words())
}

let bad
try {
  await send('Runtime.enable')
  await send('Log.enable')
  await until('the page', () => inside(() => !!document.querySelector('nav')))
  await picture('0 start')
  await press('Tools')
  for (const tool of ['Outfit builder', 'NPC clothing', 'NPC looks', 'Mod settings'])
    await reads(tool)
  await picture('1 tools')
  await press('Run Outfit builder')
  await reads('All outfits')
  await picture('2 outfits')
  await press('All outfits')
  await picture('3 outfits, all of them')
  await close()

  await press('Run NPC clothing')
  await press('Dress everyone')
  await picture('4 clothing')
  await press('Save and deploy')
  await reads('Guards')
  await until('the deployment', async () => !(await words()).includes('Save and deploy'))
  await picture('5 clothing, saved')
  await press('Guards')
  await picture('6 clothing, guards')
  await press('People')
  await reads('Several people with one name')
  await picture('6 clothing, people')
  await press('All clothes')
  await reads('Press a type to see only that one')
  await picture('6 clothing, all clothes')
  await press('Your mods')
  await press('Guards of the Holds')
  await press('Turn Knight Set around')
  await reads('to come closer')
  await picture('7 clothing in 3D')
  await close()
  await close()

  await press('Run NPC looks')
  await press('Give everyone a look')
  await picture('8 looks')
  await press('Save and deploy')
  await until('the deployment', async () => !(await words()).includes('Save and deploy'))
  await picture('9 looks, saved')
  await press('Your mods')
  await picture('9 looks, types')
  await close()

  await press('Run Mod settings')
  await press('BetterCamera')
  await press('Enabled')
  await picture('10 settings')
  await press('Save')
  await picture('11 settings, saved')
  await close()
  await picture('12 tools after all of it')

  // As large as this window has room for, with the keys that a browser has for it.
  const wide = await inside(() => innerWidth)
  for (let i = 0; i < 5; i++)
    for (const type of ['keyDown', 'keyUp'])
      await send('Input.dispatchKeyEvent', { type, modifiers: 2, key: '+', code: 'NumpadAdd' })
  await until('the larger text', async () => (await inside(() => innerWidth)) < wide / 1.4)
  // The places for a real click are different now.
  const go = (name) =>
    inside((name) => {
      const all = [...document.querySelectorAll('button, a')]
      all.find((e) => [e.innerText.trim(), e.ariaLabel].includes(name)).click()
    }, name)
  await picture('13 larger, tools')
  await go('Mods')
  await picture('13 larger, mods')
  await go('Tools')
  await go('Run NPC looks')
  await reads('Shapes')
  await picture('13 larger, looks')
} catch (error) {
  bad = error
  await picture('failed').catch(() => {})
}
console.log(faults.length ? `Faults in the page:\n${faults.join('\n')}` : 'No faults in the page')
atrium.kill()
if (bad) console.error(bad)
process.exit(bad || faults.length ? 1 : 0)
