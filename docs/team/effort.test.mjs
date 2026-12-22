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

test('both Phase 1 source assignments receive extra high effort', () => {
  for (const role of ['storage', 'interface']) {
    const brief = readFileSync(new URL(role + '-phase1.md', import.meta.url), 'utf8')
    assert.equal(assignmentOptions(brief, { canWrite: true }).effort, 'xhigh')
  }
})
