// Only explicitly non-coding tasks may use a lower effort.
export function effortFor(types, { canWrite = false } = {}) {
  if (canWrite || !types.length) return 'xhigh'
  const levels = ['low', 'medium', 'high', 'xhigh']
  const rank = types.map((type) => {
    switch (type) {
      case 'status':
      case 'summary':
        return 0
      case 'documentation':
      case 'research':
        return 1
      case 'planning':
      case 'review':
      case 'design':
        return 2
      default:
        return 3
    }
  })
  return levels[Math.max(...rank)]
}

export function assignmentOptions(brief, permissions) {
  const tags =
    /^Task types: (.+)$/m
      .exec(brief)?.[1]
      .split(',')
      .map((s) => s.trim()) ?? []
  const effort = effortFor(tags, permissions)
  return { effort, args: ['--model', 'claude-opus-5-6', '--effort', effort] }
}
