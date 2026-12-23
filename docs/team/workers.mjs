import { execFileSync, spawn } from 'node:child_process'
import {
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  symlinkSync,
  writeFileSync,
} from 'node:fs'
import { join } from 'node:path'
import { createInterface } from 'node:readline'
import { fileURLToPath } from 'node:url'
import { assignmentOptions } from './effort.mjs'

const root = fileURLToPath(new URL('../../', import.meta.url))

export function workerOptions(brief) {
  const { args } = assignmentOptions(brief, { canWrite: true })
  return [
    '-p',
    ...args,
    '--tools',
    'default',
    '--permission-mode',
    'acceptEdits',
    '--allowedTools',
    'Bash',
    'WebFetch',
    'WebSearch',
    '--output-format',
    'stream-json',
    '--verbose',
    '--no-session-persistence',
  ]
}

function checkout(out, role, phase) {
  const cwd = join(out, role)
  execFileSync('git', ['clone', '--quiet', '--local', '--no-hardlinks', root, cwd])
  // Workers start from the last integrated commit plus this phase's contract.
  for (const file of [
    'CLAUDE.md',
    'ui/deployment.ts',
    'docs/team/' + role + '-phase' + phase + '.md',
  ]) {
    copyFileSync(join(root, file), join(cwd, file))
  }
  symlinkSync(join(root, 'node_modules'), join(cwd, 'node_modules'), 'dir')
  return cwd
}

async function run(role, phase, env, out) {
  const brief = readFileSync(join(root, 'docs/team/' + role + '-phase' + phase + '.md'), 'utf8')
  const cwd = checkout(out, role, phase)
  console.log(role + ' running with Opus 5.6, xhigh and the default Claude Code tools')
  const child = spawn('claude', workerOptions(brief), {
    cwd,
    env: { ...env, CARGO_HOME: join(root, '.local/cargo'), CARGO_NET_OFFLINE: 'true' },
    stdio: ['pipe', 'pipe', 'inherit'],
  })
  const finished = new Promise((resolve, reject) => {
    child.once('error', reject)
    child.once('close', resolve)
  })
  child.stdin.end(brief)
  let result
  const events = createInterface({ input: child.stdout })
  events.on('line', (line) => {
    let event
    try {
      event = JSON.parse(line)
    } catch {
      return
    }
    if (event.type === 'assistant') {
      for (const block of event.message?.content ?? []) {
        if (block.type === 'tool_use') console.log(role + ' • ' + block.name)
      }
    }
    if (event.type === 'result') result = event
  })
  const code = await finished
  if (result?.result) writeFileSync(join(out, role + '.md'), result.result, { flag: 'wx' })
  if (code !== 0 || !result || result.is_error)
    throw Error(role + ' failed, check its report and project copy')
  console.log(role + ' completed. Review the changes in ' + cwd)
}

export async function runWorkers(accounts, phase) {
  const team = join(root, '.team')
  mkdirSync(team, { recursive: true })
  const out = mkdtempSync(join(team, 'phase' + phase + '-'))
  console.log('Parallel checkouts in ' + out)
  const tasks = await Promise.allSettled(
    ['storage', 'interface'].map((role, i) => run(role, phase, accounts[i], out)),
  )
  for (const task of tasks) {
    if (task.status === 'rejected') {
      console.error(task.reason.message)
      process.exitCode = 1
    }
  }
}
