import { assignmentOptions } from './effort.mjs'
import { execFileSync, execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { readFileSync, writeFileSync, mkdirSync, mkdtempSync } from 'node:fs'
import { join } from 'node:path'
import { homedir } from 'node:os'
const read = (path) => readFileSync(new URL(path, import.meta.url), 'utf8')
const roles = ['storage', 'interface']
const envs = ['.claude', '.claude-second'].map((dir) => ({
  ...process.env,
  CLAUDE_CONFIG_DIR: join(homedir(), dir),
}))
delete envs[0].CLAUDE_CONFIG_DIR
const expected = JSON.parse(read('accounts.local.json'))
if (
  expected.length !== 2 ||
  !expected.every((x) => typeof x === 'string' && x.includes('@')) ||
  expected[0] === expected[1]
)
  throw Error('Invalid local account mapping')
const phase2 = process.argv.includes('--phase2')
const coding = phase2 || process.argv.includes('--phase1')
const log = new URL(coding ? '../../.team/status.log' : './review-status.log', import.meta.url)
if (coding) mkdirSync(new URL('../../.team/', import.meta.url), { recursive: true })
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
const root = new URL(coding ? '../../.team/' : './reviews/', import.meta.url)
mkdirSync(root, { recursive: true })
const out = mkdtempSync(new URL('run-', root))
console.log(
  'Running ' +
    (phase2 ? 'Phase 2 coding' : coding ? 'Phase 1 coding' : 'reviews') +
    ' with Opus 5.6. Results in ' +
    out,
)
const shared = coding
  ? 'Write only the requested file blocks. Never claim tests were run.'
  : ['../../CLAUDE.md', '../../DEVELOPMENT.md', 'contract.md'].map(read).join('\n')
await Promise.all(
  roles.map(async (role, i) => {
    try {
      const brief = read(role + (phase2 ? '-phase2' : coding ? '-phase1' : '') + '.md')
      const { effort, args } = assignmentOptions(brief, { canWrite: coding })
      console.log(role + ' effort ' + effort)
      const cwd = join(out, role)
      mkdirSync(cwd)
      const task = promisify(execFile)(
        'claude',
        ['-p', ...args, '--tools', '', '--no-session-persistence', shared + '\n' + brief],
        { cwd, env: assigned[i], timeout: 900000 },
      )
      task.child.stdin.end()
      const { stdout } = await task
      if (!stdout.trim()) throw Error('Empty output')
      writeFileSync(join(out, role + '.md'), stdout, { flag: 'wx' })
      if (coding) {
        const names = phase2
          ? i === 0
            ? ['path_key.rs', 'path_tests.rs']
            : ['ImportFields.tsx', 'format.ts']
          : i === 0
            ? ['schema.sql', 'rows.rs']
            : ['ProfilePicker.tsx', 'order.ts']
        const blocks = [...stdout.matchAll(/^@@FILE ([\w.]+)\r?\n([\s\S]*?)^@@END\s*$/gm)]
        for (const name of names) {
          const matches = blocks.filter((m) => m[1] === name)
          if (matches.length !== 1) throw Error('Unexpected output')
          writeFileSync(join(cwd, name), matches[0][2], { flag: 'wx' })
        }
      }
      console.log(role + (coding ? ' code saved' : ' review saved'))
    } catch (err) {
      console.error(
        role + ' task failed (' + (err.killed ? 'timeout' : err.code || 'empty response') + ')',
      )
      process.exitCode = 1
    }
  }),
)
