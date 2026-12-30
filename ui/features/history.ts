import type { Difference, Event, Verdict } from '../history'
import { count, fileName, lasted } from './words'

/** What the numbers in the record of a profile say. */
const numbers: [string, (n: number) => string][] = [
  ['added', (n) => count(n, 'mod') + ' added'],
  ['removed', (n) => count(n, 'mod') + ' removed'],
  ['on', (n) => count(n, 'mod') + ' enabled'],
  ['off', (n) => count(n, 'mod') + ' disabled'],
  ['updated', (n) => count(n, 'other version')],
  ['moved', (n) => count(n, 'mod') + ' moved'],
  ['rules', (n) => count(n, 'rule') + ' changed'],
  ['winners', (n) => count(n, 'file') + ' decided'],
  ['hidden', (n) => count(n, 'file') + ' hidden'],
  ['shown', (n) => count(n, 'file') + ' shown'],
  ['pluginsAdded', (n) => count(n, 'plugin') + ' added'],
  ['pluginsRemoved', (n) => count(n, 'plugin') + ' removed'],
  ['pluginsOn', (n) => count(n, 'plugin') + ' enabled'],
  ['pluginsOff', (n) => count(n, 'plugin') + ' disabled'],
  ['pluginsMoved', (n) => count(n, 'plugin') + ' moved'],
]
const actions: Record<string, string> = {
  created: 'Created',
  deleted: 'Deleted',
  restored: 'Restored',
  found: 'First record',
  'changed by Skyrim': 'Changed by Skyrim',
  'brought over': 'Brought over',
}
/** What an event did to a profile. */
export function profileWords({ details }: Event) {
  const action = String(details.action)
  const first = action === 'renamed' ? `Renamed from ${String(details.from)}` : actions[action]
  const all = numbers.flatMap(([key, say]) => (details[key] ? say(Number(details[key])) : []))
  return [...(first ? [first] : []), ...all].join(', ') || 'Changed'
}

const number = (value: unknown) => Number(value) || 0
/** What the person sees of an event: what it was once done, what it was before that, and more. */
const words: Record<string, (event: Event) => [done: string, doing: string, more?: string]> = {
  profile: (event) => {
    const { subject, details } = event
    const [first = '', ...rest] = profileWords(event).split(', ')
    const whole = ['Created', 'Deleted', 'Restored'].includes(first)
    if (whole) return [`${first} ${subject}`, '', rest.join(', ')]
    const more = first === 'Changed' ? undefined : [first, ...rest].join(', ')
    return [details.action === 'renamed' ? `Renamed ${subject}` : `Changed ${subject}`, '', more]
  },
  import: ({ subject, details }) => [
    `Imported ${subject}${details.known ? ' again' : ''}`,
    `Importing ${subject}`,
    details.repaired ? 'Repaired its files' : undefined,
  ],
  setup: ({ subject, details }) =>
    details.deleted
      ? ['Deleted the folder of a tool', 'Deleting the folder of a tool']
      : [`Set up ${subject}`, `Setting up ${subject}`],
  remove: ({ subject }) => [`Deleted ${subject}`, `Deleting ${subject}`],
  bring: ({ details }) => [
    'Brought over the mods of another manager',
    'Bringing over the mods of another manager',
    details.mods ? count(number(details.mods), 'mod') : undefined,
  ],
  capture: ({ subject }) => [`Made ${subject} from new files`, `Making ${subject} from new files`],
  deploy: ({ subject }) => [`Deployed ${subject}`, `Deploying ${subject}`],
  purge: ({ subject }) => [`Purged ${subject}`, `Purging ${subject}`],
  recover: ({ subject }) => [
    `Undid a deploy${subject && ' of ' + subject}`,
    `Undoing a deploy${subject && ' of ' + subject}`,
  ],
  target: ({ subject }) => ['Chose a deploy folder', '', subject],
  forget: ({ subject }) => ['Let go of the deploy folder', '', subject],
  resolve: ({ details }) => {
    const files = count(number(details.count), 'file')
    const own = (details.paths as string[] | undefined)?.map(fileName).join(', ')
    return [
      details.action === 'keep' ? `Kept ${files} as they were changed` : `Took back ${files}`,
      '',
      own,
    ]
  },
  library: () => ['Moved the library', 'Moving the library'],
  check: ({ details }) => [
    'Checked every file',
    'Checking every file',
    details.damaged ? count(number(details.damaged), 'damaged file') : 'Nothing damaged',
  ],
  settings: ({ profileId }) =>
    profileId
      ? ['Gave Skyrim the settings of the profile', 'Giving Skyrim the settings of the profile']
      : ['Gave Skyrim its own settings back', 'Giving Skyrim its own settings back'],
  search: ({ details }) => [
    { begun: 'Began a search for a broken mod', ended: 'Ended the search for a broken mod' }[
      String(details.action)
    ] ?? 'Went on with the search for a broken mod',
    '',
    count(number(details.suspects), 'suspect'),
  ],
  outside: () => ['Files changed outside of Atrium', ''],
}
/** A run of Skyrim or of a tool. */
export const isRun = ({ kind }: Event) => kind === 'game' || kind === 'tool'
/** Whether its files can become a mod. */
export const writes = (event: Event) => isRun(event) || event.kind === 'outside'
export const verdicts: Record<Verdict, string> = {
  good: 'Went well',
  crashed: 'Crashed',
  hung: 'Stopped responding',
  notStarted: 'Did not start',
  failed: 'Ended with an error',
  unclear: 'Unclear',
}
/** How a run went. What the person says counts more. */
export const verdictOf = ({ details }: Event) =>
  (details.said ?? details.verdict) as Verdict | undefined
export const isBad = (event: Event) =>
  isRun(event) && !['good', 'unclear', undefined].includes(verdictOf(event))
const outcomes = {
  failed: 'Failed',
  cancelled: 'Cancelled',
  undone: 'Undone',
  stopped: 'Cut short',
}
/** Which sign an event gets, if any. */
export const signOf = (event: Event) =>
  event.outcome === 'failed' || isBad(event)
    ? 'cross'
    : // Nobody saw the end of a run, but it did run.
      event.outcome === 'stopped' && !isRun(event)
      ? 'warning'
      : undefined
/** The message of a failure without its code. */
export const why = (event: Event) => event.failure?.replace(/^[A-Z_0-9]+: /, '')

/** What an event was, how it ended if that is not as planned, and what else to know. */
export function eventWords(event: Event) {
  const { kind, subject, outcome, details } = event
  const more = why(event)
  if (isRun(event)) {
    if (!outcome) return { title: 'Running ' + subject, state: undefined, more }
    if (outcome === 'failed' || outcome === 'cancelled')
      return { title: 'Starting ' + subject, state: outcomes[outcome], more }
    const time = number(details.milliseconds)
    return {
      title: (verdictOf(event) === 'notStarted' ? 'Starting ' : 'Ran ') + subject,
      state: isBad(event) ? verdicts[verdictOf(event)!] : undefined,
      more: time > 999 ? lasted(time) : undefined,
    }
  }
  const [done, doing, about] = words[kind]?.(event) ?? [subject || kind, '']
  if (!outcome) return { title: doing || done, state: 'Running', more }
  if (outcome === 'done') return { title: done, state: undefined, more: about }
  return { title: doing || done, state: outcomes[outcome], more }
}

/** How two moments of a profile differ, with the names behind each line. */
export function differences(d: Difference): { label: string; names: string[] }[] {
  const over = (rules: [string, string][]) => rules.map(([low, high]) => `${high} over ${low}`)
  const files = (all: [string, string][]) => all.map(([mod, path]) => `${path} of ${mod}`)
  return [
    { label: 'Mods added', names: d.mods.added },
    { label: 'Mods removed', names: d.mods.removed },
    { label: 'Mods enabled', names: d.mods.on },
    { label: 'Mods disabled', names: d.mods.off },
    { label: 'Versions', names: d.updated.map((u) => `${u.name} from ${u.from} to ${u.to}`) },
    { label: 'Mods moved', names: d.mods.moved },
    { label: 'Rules added', names: over(d.rulesAdded) },
    { label: 'Rules removed', names: over(d.rulesRemoved) },
    {
      label: 'File winners',
      names: d.winners.map(({ path, to }) => `${path}, ${to ?? 'by the order'}`),
    },
    { label: 'Files hidden', names: files(d.hidden) },
    { label: 'Files shown', names: files(d.shown) },
    { label: 'Plugins added', names: d.plugins.added },
    { label: 'Plugins removed', names: d.plugins.removed },
    { label: 'Plugins enabled', names: d.plugins.on },
    { label: 'Plugins disabled', names: d.plugins.off },
    { label: 'Plugins moved', names: d.plugins.moved },
  ].filter(({ names }) => names.length)
}
