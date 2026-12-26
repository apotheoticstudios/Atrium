import { workerOptions } from './workers.mjs'
import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { assignmentOptions, effortFor } from './effort.mjs'

test('non-coding tasks use the highest assigned level', () => {
  assert.equal(effortFor(['summary']), 'low')
  assert.equal(effortFor(['research', 'status']), 'medium')
  assert.equal(effortFor(['review', 'documentation']), 'high')
})
test('coding and unspecified work always receive xhigh', () => {
  for (const tag of ['coding', 'debugging', 'refactoring', 'tests', 'recovery', 'unknown']) {
    assert.equal(effortFor(['summary', tag]), 'xhigh')
  }
  assert.equal(assignmentOptions('no tags').effort, 'xhigh')
  assert.equal(assignmentOptions('Task types: status', { canWrite: true }).effort, 'xhigh')
})
test('role briefs independently set model and effort', () => {
  for (const [role, level] of [
    ['storage', 'xhigh'],
    ['interface', 'high'],
  ]) {
    const brief = readFileSync(new URL(role + '.md', import.meta.url), 'utf8')
    assert.deepEqual(assignmentOptions(brief).args, [
      '--model',
      'claude-opus-5-6',
      '--effort',
      level,
    ])
  }
})

for (const phase of [1, 2, 3, 4, 5]) {
  test('both Phase ' + phase + ' source assignments receive extra high effort', () => {
    for (const role of ['storage', 'interface']) {
      const brief = readFileSync(new URL(role + '-phase' + phase + '.md', import.meta.url), 'utf8')
      assert.deepEqual(assignmentOptions(brief, { canWrite: true }).args, [
        '--model',
        'claude-opus-5-6',
        '--effort',
        'xhigh',
      ])
    }
  })
}

test('Claude coding workers can use the default tools, edit and run tests', () => {
  const args = workerOptions('Task types: coding')
  assert.equal(args[args.indexOf('--tools') + 1], 'default')
  assert.equal(args[args.indexOf('--permission-mode') + 1], 'acceptEdits')
  assert.ok(args.includes('Bash'))
  assert.ok(!args.includes('--dangerously-skip-permissions'))
  assert.equal(args[args.indexOf('--effort') + 1], 'xhigh')
})
