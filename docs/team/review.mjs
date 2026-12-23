import { runWorkers } from './workers.mjs'
import { execFileSync } from 'node:child_process'
import { readFileSync, writeFileSync, mkdirSync, existsSync } from 'node:fs'
import { join } from 'node:path'
import { homedir } from 'node:os'
const read = (path) => readFileSync(new URL(path, import.meta.url), 'utf8')
const roles = ['storage', 'interface']
const envs = ['.claude', '.claude-second'].map((dir) => ({
  ...process.env,
  CLAUDE_CONFIG_DIR: join(homedir(), dir),
}))
delete envs[0].CLAUDE_CONFIG_DIR
const phase = 4
const running = process.argv.includes('--run')
if (running) {
  if (!process.argv.includes('--phase' + phase)) stop('That assignment is archived.')
  if (readFileStatus('phase' + phase + '.started')) stop('This team assignment already started.')
}
function readFileStatus(file) {
  return existsSync(new URL('../../.team/' + file, import.meta.url))
}
const expected = JSON.parse(read('accounts.local.json'))
if (
  expected.length !== 2 ||
  !expected.every((x) => typeof x === 'string' && x.includes('@')) ||
  expected[0] === expected[1]
)
  throw Error('Invalid local account mapping')
const log = new URL('../../.team/status.log', import.meta.url)
mkdirSync(new URL('../../.team/', import.meta.url), { recursive: true })
if (process.argv.includes('--run')) {
  writeFileSync(log, new Date().toISOString() + '\n')
  const report = (message) => {
    writeFileSync(log, message + '\n', { flag: 'a' })
    process.stdout.write(message + '\n')
  }
  console.log = console.error = report
}
function identify(env, i) {
  try {
    const status = JSON.parse(
      execFileSync('claude', ['auth', 'status', '--json'], {
        env,
        stdio: ['ignore', 'pipe', 'pipe'],
      }),
    )
    if (!status.loggedIn) return console.error(['Default', 'Second'][i] + ' signed out')
    if (!status.email)
      return console.error(['Default', 'Second'][i] + ' signed in but email unavailable')
    console.log(['Default', 'Second'][i] + ' signed in')
    return status.email.trim().toLowerCase()
  } catch (e) {
    console.error(
      ['Default', 'Second'][i] +
        (e.code === 'ENOENT'
          ? ' Claude CLI missing'
          : e.stdout?.toString().includes('"loggedIn": false')
            ? ' signed out'
            : ' status check failed'),
    )
  }
}
let ids = envs.map(identify)
function stop(message) {
  console.error(message + ' No tasks sent.')
  process.exit(1)
}
for (const [i, target] of expected.entries()) {
  if (ids.includes(target)) continue
  if (!process.argv.includes('--login') || !process.stdin.isTTY)
    stop('Missing ' + roles[i] + ' account.')
  const slot = ids[0] === ids[1] && ids[0] ? 1 : ids.findIndex((id) => !id)
  if (slot < 0 || (ids[slot] && !expected.includes(ids[slot])))
    stop('Unrecognised account. Please choose a separate profile.')
  const prior = ids[1 - slot]
  process.stdout.write(
    'Sign in for ' +
      roles[i] +
      ' as ' +
      target +
      '. Use a private window if the browser selected another account.\n',
  )
  try {
    execFileSync('claude', ['auth', 'login', '--email', target], {
      env: envs[slot],
      stdio: 'inherit',
    })
  } catch {
    stop('Login incomplete.')
  }
  ids = envs.map(identify)
  if (prior && prior !== ids[1 - slot]) stop('Other profile changed during login.')
  if (ids[slot] !== target) stop('Wrong account for ' + roles[i] + '.')
}
const assigned = expected.map((target) => envs[ids.indexOf(target)])
if (assigned.some((env) => !env)) stop('Account verification failed.')
console.log('Verified storage and interface accounts by email.')
if (!process.argv.includes('--run')) {
  console.log('Two accounts verified.')
  process.exit(0)
}
const marker = new URL('../../.team/phase' + phase + '.started', import.meta.url)
writeFileSync(marker, new Date().toISOString(), { flag: 'wx' })
await runWorkers(assigned, phase)
