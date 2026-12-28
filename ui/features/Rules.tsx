import { useId, useState, type FormEvent } from 'react'
import { Icon } from '../icons'
import type { Collected, LootChange, LootReport, Rule } from '../loot'
import { Confirm, Dialog } from './Dialog'
import { failure } from './failure'
import { hint } from './Hint'
import { parts, type Loot } from './loot'
import { Sign } from './Mods'
import type { Nexus } from './nexus'
import { Two } from './Settings'
import { count } from './words'

/** One rule as a sentence. */
type Sentence = {
  who: string
  how: string
  what: string
  /** Who made it, unless that is the person. */
  from?: string
  /** The change without it, for one of the person. */
  gone?: LootChange
}
type Kind = 'rules' | 'groups'

const ruleOf = (plugin: string, rule: Rule | null): LootChange & { type: 'rule' } => ({
  ...{ type: 'rule', plugin },
  ...{ group: rule?.group ?? null, after: rule?.after ?? [] },
})
const said = (who: string, { group, after, collection: from }: Collected): Sentence[] => [
  ...(group && group !== who ? [{ who, how: 'is in', what: group, from }] : []),
  ...after.map((what) => ({ who, how: 'loads after', what, from })),
]

/** Every rule about plugins, first those of the person. */
export function rulesOf({ plugins }: LootReport): Sentence[] {
  const own = plugins.flatMap(({ name, rule }): Sentence[] => {
    if (!rule) return []
    const old = ruleOf(name, rule)
    return [
      ...(rule.group
        ? [{ who: name, how: 'is in', what: rule.group, gone: { ...old, group: null } }]
        : []),
      ...rule.after.map((what) => ({
        ...{ who: name, how: 'loads after', what },
        gone: { ...old, after: rule.after.filter((other) => other !== what) },
      })),
    ]
  })
  return [
    ...own,
    ...plugins.flatMap(({ name, collected }) => collected.flatMap((c) => said(name, c))),
  ]
}
/** Every rule about groups, first those of the person. */
export function groupsOf({ groups, ownGroups, collectedGroups }: LootReport): Sentence[] {
  const own = ownGroups.flatMap(({ name, after }) =>
    after.map((what): Sentence => {
      const rest = ownGroups.map((group) =>
        group.name === name ? { name, after: after.filter((other) => other !== what) } : group,
      )
      // A group is there as long as something says where it loads.
      const groups = rest.filter((group) => group.after.length)
      return { who: name, how: 'loads after', what, gone: { type: 'groups', groups } }
    }),
  )
  const collected = collectedGroups.flatMap((c) => said(c.group!, c))
  const key = ({ who, what }: Sentence) => who + '\n' + what
  const known = new Set([...own, ...collected].map(key))
  const listed = groups.flatMap(({ name, after }) =>
    after.map((what) => ({ who: name, how: 'loads after', what, from: 'LOOT' })),
  )
  return [...own, ...collected, ...listed.filter((sentence) => !known.has(key(sentence)))]
}

/** All rules about plugins or groups, and a line to add another one. */
export function Rules({
  kind,
  loot,
  report,
  start = '',
  close,
}: {
  kind: Kind
  loot: Loot
  report: LootReport
  /** The plugin that a new rule is about. */
  start?: string
  close: () => void
}) {
  const id = useId()
  const [who, setWho] = useState(start)
  const [what, setWhat] = useState('')
  const [error, setError] = useState('')
  const [sharing, setSharing] = useState(false)
  const { busy } = loot
  const plugins = kind === 'rules'
  const all = plugins ? rulesOf(report) : groupsOf(report)
  const names = (plugins ? report.plugins : report.groups).map(({ name }) => name)
  /** The name as the list writes it. */
  const find = (text: string) =>
    names.find((name) => name.toLowerCase() === text.trim().toLowerCase())
  // Naming a new group makes it.
  const first = find(who) ?? (plugins ? undefined : who.trim() || undefined)
  const second = find(what)
  const same = !!first && first === second

  async function change(next: LootChange, back?: LootChange) {
    setError('')
    try {
      await loot.change(next, back)
      return true
    } catch (err) {
      setError(failure(err).message)
      return false
    }
  }
  async function add(e: FormEvent) {
    e.preventDefault()
    if (busy || !first || !second || same) return
    let next: LootChange
    let back: LootChange
    if (plugins) {
      const old = ruleOf(first, report.plugins.find((p) => p.name === first)!.rule)
      next = { ...old, after: [...new Set([...old.after, second])] }
      back = old
    } else {
      const { ownGroups } = report
      const after = ownGroups.find((group) => group.name === first)?.after ?? []
      const rest = ownGroups.filter((group) => group.name !== first)
      const own = { name: first, after: [...new Set([...after, second])] }
      next = { type: 'groups', groups: [...rest, own] }
      back = { type: 'groups', groups: ownGroups }
    }
    if (!(await change(next, back))) return
    setWho(start)
    setWhat('')
  }
  const one = plugins ? 'plugin' : 'group'
  const input = (label: string, value: string, set: (text: string) => void) => (
    <input
      className="t-body"
      aria-label={label}
      placeholder={label}
      list={id}
      autoComplete="off"
      spellCheck={false}
      maxLength={plugins ? undefined : 64}
      value={value}
      onChange={(e) => set(e.currentTarget.value)}
    />
  )
  return (
    <Dialog
      title={plugins ? 'Rules' : 'Groups'}
      className="at-prof at-rules"
      locked={busy}
      close={close}
      beside={
        <Two
          label="Who uses these rules and groups"
          options={{ all: 'All profiles', own: 'This profile' }}
          value={report.ownRules ? 'own' : 'all'}
          disabled={busy}
          set={(value) =>
            value === 'all' ? setSharing(true) : void change({ type: 'own', on: true })
          }
        />
      }
    >
      <form className="add" onSubmit={(e) => void add(e)}>
        {input(plugins ? 'Plugin' : 'Group, or a new one', who, setWho)}
        <span className="t-small muted">loads after</span>
        {input(plugins ? 'Other plugin' : 'Other group', what, setWhat)}
        <button
          className="at-btn t-strong"
          disabled={busy || !first || !second || same}
          {...hint(
            same
              ? `Choose another ${one}`
              : !first || !second
                ? `Choose ${one}s from the list`
                : undefined,
          )}
        >
          Add
        </button>
        <datalist id={id}>
          {names.map((name) => (
            <option key={name} value={name} />
          ))}
        </datalist>
      </form>
      {(error || report.problem) && (
        <p className="at-fail2 t-small" role="alert">
          {error || report.problem}
        </p>
      )}
      <ul className="at-facts at-paths" aria-busy={busy}>
        {all.map(({ who, how, what, from, gone }) => {
          const words = `${who} ${how} ${what}`
          return (
            <li key={[words, from].join('\n')}>
              <span className="t-body" data-hint={words}>
                {who} <span className="muted">{how}</span> {what}
              </span>
              {gone ? (
                <button
                  className="at-tool x"
                  aria-label={'Remove: ' + words}
                  {...hint('Remove')}
                  disabled={busy}
                  onClick={() => void change(gone)}
                >
                  <Icon name="cross" />
                </button>
              ) : (
                <span className="t-small muted" data-hint={from}>
                  {from}
                </span>
              )}
            </li>
          )
        })}
        {!all.length && <li className="t-small muted">No {one} rules yet.</li>}
      </ul>
      <footer>
        <button className="at-btn t-strong primary" disabled={busy} onClick={close}>
          Done
        </button>
      </footer>
      {sharing && (
        <Confirm
          title="Use the shared rules?"
          action="Use shared rules"
          busy={busy}
          error={error}
          go={() =>
            void change({ type: 'own', on: false }).then((done) => done && setSharing(false))
          }
          close={() => setSharing(false)}
        >
          The rules and groups of this profile go away. It then uses those of all other profiles.
        </Confirm>
      )}
    </Dialog>
  )
}

/** Asks before all rules and groups go away. `report` is missing if their file is damaged. */
export function ResetRules({
  loot,
  report,
  close,
}: {
  loot: Loot
  report: LootReport | undefined
  close: () => void
}) {
  const [error, setError] = useState('')
  const own = report && [
    count(rulesOf(report).filter((rule) => rule.gone).length, 'rule'),
    count(report.ownGroups.length, 'group'),
  ]
  return (
    <Confirm
      title="Reset rules?"
      action="Reset"
      busy={loot.busy}
      error={error}
      go={() =>
        void loot.change({ type: 'reset' }).then(close, (err) => setError(failure(err).message))
      }
      close={close}
    >
      {own
        ? `This removes ${own.join(' and ')} ${report.ownRules ? 'of this profile.' : 'that your profiles share.'}`
        : 'This removes your rules and groups.'}
    </Confirm>
  )
}

/** Everything that LOOT says. */
export function Messages({
  report,
  nexus,
  close,
}: {
  report: LootReport
  nexus: Nexus
  close: () => void
}) {
  const said = [
    { name: 'Your setup', messages: report.messages },
    ...report.plugins.filter(({ messages }) => messages.length),
  ].filter(({ messages }) => messages.length)
  return (
    <Dialog title="Messages of LOOT" className="at-says" close={close}>
      <div className="list" tabIndex={0} role="group" aria-label="Messages">
        {said.map(({ name, messages }) => (
          <section key={name} aria-label={name}>
            <b className="t-strong">{name}</b>
            <ul>
              {messages.map(({ level, text }, i) => (
                <li key={i} className="t-body">
                  {level === 'say' ? (
                    <span />
                  ) : (
                    <Sign
                      name={level === 'error' ? 'cross' : 'warning'}
                      text={level === 'error' ? 'Error' : 'Warning'}
                      className={level === 'error' ? 'blocked' : 'warning'}
                    />
                  )}
                  <span>
                    {parts(text).map(({ text, url }, i) => {
                      if (!url) return text
                      const page = /nexusmods\.com\/skyrimspecialedition\/mods\/(\d+)/i.exec(url)
                      // shortcut: other addresses only show, until the backend can open them.
                      return page && nexus.api ? (
                        <button
                          key={i}
                          className="link"
                          {...hint('Open on Nexus Mods')}
                          onClick={() => void nexus.api!.open(Number(page[1])).catch(() => {})}
                        >
                          {text}
                        </button>
                      ) : (
                        <span key={i} data-hint={url}>
                          {text}
                        </span>
                      )
                    })}
                  </span>
                </li>
              ))}
            </ul>
          </section>
        ))}
      </div>
      <footer>
        <button className="at-btn t-strong primary" onClick={close}>
          Done
        </button>
      </footer>
    </Dialog>
  )
}
