import { useState, type ReactNode } from 'react'
import type { ClothingMod, ClothingPerson, ClothingRule, ClothingRules, Kind } from '../clothing'
import { Icon } from '../icons'
import { Dialog } from './Dialog'
import { hint } from './Hint'
import { Facts } from './Outfits'
import { people, type Wardrobe } from './dress'
import { count } from './words'

const KINDS: Record<Kind, string> = {
  strong: 'Strong armour',
  heavy: 'Heavy armour',
  light: 'Light armour',
  robes: 'Robes',
  fine: 'Fine clothes',
  simple: 'Simple clothes',
}
const kinds = Object.entries(KINDS) as [Kind, string][]
/** What a group can get. The next kind counts if the mods do not have the first one. */
const WEAR: [string, string][] = [
  ['', 'The kind they wear now'],
  ['strong,heavy,light', 'Strong armour, or heavy'],
  ['heavy,light', 'Heavy armour, or light'],
  ...kinds.slice(2),
]
const ALL = '*'
const NEW = 'All new clothes'
/** How many people the list shows at once. */
const MOST = 100
const title = (plugin: string) => plugin.replace(/\.es[mpl]$/i, '')
const hasClothes = (mod: ClothingMod) => Object.keys(mod.kinds).length > 0

/** The window of the tool: one button that gives everybody clothes of the mods, and its rules. */
export function Clothing({
  clothing: {
    is,
    looking,
    error,
    saving,
    rules: all,
    choose,
    neverChange,
    followersToo,
    again,
    save,
  },
  name,
  off,
  deploy,
  close,
}: {
  clothing: Wardrobe
  /** Of the profile. */
  name: string
  /** Why nothing can be saved now. */
  off?: string
  /** Puts the profile into the game first. It is there already without this. */
  deploy?: () => void
  close: () => void
}) {
  const frame = { title: 'NPC clothing', className: 'at-prof at-wardrobe', close }
  const leave = (
    <button key="close" className="at-btn t-strong quiet cancel" onClick={close}>
      Close
    </button>
  )
  const clear = all.rules.length > 0 && (
    <button
      key="clear"
      className="at-btn t-strong"
      disabled={saving}
      // The program can refuse either of them, and without an answer this is all there is.
      onClick={() => choose({ rules: [], clothes: is ? all.clothes : {} })}
    >
      Clear the list
    </button>
  )
  if (deploy || !is)
    return (
      <Dialog {...frame}>
        <p className="t-body" role="status">
          {deploy ? `Deploy ${name} to dress its people here.` : error || 'Looking at the clothes'}
        </p>
        <section className="at-clothing" />
        <footer>
          {!deploy && error && clear}
          {leave}
          {(deploy || error) && (
            <button
              className="at-btn t-strong primary"
              disabled={!!deploy && !!off}
              {...hint(deploy && off)}
              onClick={deploy ?? again}
            >
              {deploy ? 'Deploy' : 'Try again'}
            </button>
          )}
        </footer>
      </Dialog>
    )

  const { plan, everyone, groups, distributor, needed } = is
  const { rules, clothes } = all
  const mods = is.mods.filter(
    (mod) => !mod.game && (hasClothes(mod) || Object.keys(mod.unsure).length > 0),
  )
  // The new ones come first, and those without anything to give last.
  const order = (mod: ClothingMod) => (hasClothes(mod) ? +!!mod.worn : 2)
  mods.sort((a, b) => order(a) - order(b) || a.name.localeCompare(b.name))
  const fresh = mods.filter((mod) => !mod.worn && hasClothes(mod) && clothes[mod.name] !== null)
  const dressed = plan?.npcs.length ?? 0
  const state = saving
    ? 'Making a mod of it'
    : looking
      ? 'Looking at who gets what'
      : rules.length
        ? dressed
          ? `${people(dressed)} ${dressed === 1 ? 'gets' : 'get'} new clothes${needed ? ' once you save.' : ', and it is saved.'}`
          : 'Nobody gets new clothes with this list.'
        : needed
          ? 'The list is empty, so everybody gets their own clothes back.'
          : fresh.length
            ? `${count(fresh.length, 'mod')} ${fresh.length === 1 ? 'has' : 'have'} clothes that nobody wears yet.`
            : 'No mod has clothes that nobody wears yet. Install one, then deploy.'
  const why = off ?? (dressed && !distributor ? 'Install SPID first' : undefined)
  const setRules = (rules: ClothingRules['rules']) => choose({ ...all, rules })
  const change = (rule: ClothingRule, now: Partial<ClothingRule>) =>
    setRules(rules.map((one) => (one === rule ? { ...one, ...now } : one)))
  const place = (rule: ClothingRule) => everyone.findIndex(({ name }) => name === rule.name)
  const size = (group: string) => groups.find(({ name }) => name === group)?.npcs ?? 0
  const rest = everyone.filter(
    ({ name }) => size(name) > 0 && !rules.some((rule) => rule.name === name),
  )
  const dress = (
    <button
      key="dress"
      className={'at-btn t-strong' + (needed ? '' : ' primary')}
      disabled={saving || !fresh.length}
      // Skyrim does not have all groups if it is another version.
      onClick={() => setRules(everyone.filter(({ name }) => size(name) > 0))}
    >
      Dress everyone
    </button>
  )
  const isNever = ({ id }: ClothingPerson) => is.people.never.includes(id)
  // Somebody who never changes stays in their place in the list.
  const row = (one: ClothingPerson) => rules.findIndex(({ name }) => name === one.rule)
  const first = [...(plan?.npcs ?? []), ...(plan?.not.filter(isNever) ?? [])].sort(
    (a, b) => row(a) - row(b) || a.name.localeCompare(b.name) || a.id.localeCompare(b.id),
  )
  const others = plan?.not.filter((one) => !isNever(one)) ?? []
  const line = (one: (typeof first | typeof others)[number]): [string, string, ReactNode] => {
    const text = isNever(one) ? 'Can change again' : 'Never change'
    return [
      `${one.name} (${one.rule})`,
      'gets' in one ? one.gets.name : 'Keeps: ' + one.why,
      <button
        className="at-btn t-small quiet"
        aria-label={`${text}: ${one.name}`}
        disabled={saving}
        onClick={() => neverChange([one.id, ...one.other_records], !isNever(one))}
      >
        {text}
      </button>,
    ]
  }
  const from = mods.filter(hasClothes).map((mod): [string, string] => [mod.name, title(mod.name)])
  return (
    <Dialog {...frame}>
      <p className="t-body" role="status">
        {state}
      </p>
      <section className="at-set at-outfits at-clothing">
        {!distributor && (
          <p className="t-body need">
            This needs the mod Spell Perk Item Distributor (SPID), which dresses people in the game.
            Install it, then deploy.
          </p>
        )}
        {rules.length > 0 && (
          <div role="group" aria-label="Who gets what">
            <h3 className="t-small">Who gets what</h3>
            <ul className="at-facts rules">
              {rules.map((rule) => {
                const own = plan?.npcs.filter((npc) => npc.rule === rule.name).length ?? 0
                const now = rule.mods[0] ?? ALL
                const gone = now !== ALL && !from.some(([name]) => name === now)
                return (
                  <li key={rule.name}>
                    <span className="t-body">
                      {rule.name}
                      <span className="t-small muted"> {looking ? '' : people(own)}</span>
                    </span>
                    <Select
                      label={`Clothes for ${rule.name}`}
                      value={rule.kinds.join()}
                      all={WEAR}
                      disabled={saving}
                      set={(kinds) =>
                        change(rule, { kinds: kinds ? (kinds.split(',') as Kind[]) : [] })
                      }
                    />
                    <Select
                      label={`Mod for ${rule.name}`}
                      value={now}
                      all={[
                        [ALL, NEW],
                        ...from,
                        ...(gone ? [[now, `${title(now)} (gone)`] as [string, string]] : []),
                      ]}
                      disabled={saving}
                      set={(mod) => change(rule, { mods: [mod] })}
                    />
                    <button
                      className="at-tool x"
                      aria-label={'Remove ' + rule.name}
                      {...hint('Remove')}
                      disabled={saving}
                      onClick={() => setRules(rules.filter((one) => one !== rule))}
                    >
                      <Icon name="cross" />
                    </button>
                  </li>
                )
              })}
            </ul>
          </div>
        )}
        {rest.length > 0 && (rules.length > 0 || fresh.length > 0) && (
          <Select
            label="Add a group"
            value=""
            all={[
              ['', rules.length ? 'Add a group' : 'Start with one group'],
              ...rest.map(({ name }): [string, string] => [name, `${name} (${size(name)})`]),
            ]}
            disabled={saving}
            set={(name) => {
              const added = everyone.find((rule) => rule.name === name)
              // The first rule counts, so special people come before the townspeople.
              if (added) setRules([...rules, added].sort((a, b) => place(a) - place(b)))
            }}
          />
        )}
        {rules.length > 0 && (
          <>
            <Select
              label="Followers"
              value={is.people.followers ? 'too' : ''}
              all={[
                ['', 'Followers keep their gear'],
                ['too', 'Followers get clothes too'],
              ]}
              disabled={saving}
              set={(value) => followersToo(!!value)}
            />
            <p className="t-small muted">
              Children never get anything. People with clothes of their own, such as quest
              characters, keep them.
            </p>
          </>
        )}
        <Facts title="Good to know" lines={(plan?.problems ?? []).map((text) => [text, ''])} />
        {mods.length > 0 && (
          <div role="group" aria-label="Clothes of your mods">
            <h3 className="t-small">Clothes of your mods</h3>
            <ul className="at-facts mods">
              {mods.map((mod) => (
                <li key={mod.name}>
                  <span className="t-body">{title(mod.name)}</span>
                  <span className="t-small muted">{about(mod)}</span>
                  <Select
                    label={`What ${title(mod.name)} is`}
                    value={clothes[mod.name] === null ? 'nobody' : (clothes[mod.name] ?? '')}
                    all={[['', 'Automatic'], ...kinds, ['nobody', 'For nobody']]}
                    disabled={saving}
                    set={(value) => {
                      const { [mod.name]: _, ...others } = clothes
                      const own = value === 'nobody' ? null : (value as Kind)
                      choose({ rules, clothes: value ? { ...others, [mod.name]: own } : others })
                    }}
                  />
                </li>
              ))}
            </ul>
          </div>
        )}
        {plan && <Everybody lines={[...first, ...others].map(line)} />}
      </section>
      <footer>
        {clear}
        {!rules.length && needed && dress}
        {leave}
        {needed ? (
          <button
            className="at-btn t-strong primary"
            disabled={saving || looking || !!why}
            {...hint(why)}
            onClick={() => {
              // What a deploy has to ask or say would be behind this window.
              close()
              save()
            }}
          >
            Save and deploy
          </button>
        ) : (
          !rules.length && dress
        )}
      </footer>
    </Dialog>
  )
}

/** "8 fine clothes, 4 robes. Not sure about 3: nothing says if it is fine or simple." */
function about({ kinds: own, unsure, worn }: ClothingMod) {
  const has = kinds.flatMap(([kind, text]) =>
    own[kind] ? [`${own[kind].toLocaleString('en-US')} ${text.toLowerCase()}`] : [],
  )
  const odd = Object.entries(unsure).map(([why, n]) => `Not sure about ${n}: ${why}.`)
  const texts = has.length ? [has.join(', ') + '.', ...odd] : odd
  return [...texts, ...(worn ? [`${people(worn)} may wear it already.`] : [])].join(' ')
}

/** A long list of people, with a search. */
export function Everybody({ lines }: { lines: [string, string, ReactNode?][] }) {
  const [query, setQuery] = useState('')
  const found = lines.filter(([name, more]) =>
    `${name} ${more}`.toLowerCase().includes(query.toLowerCase()),
  )
  return (
    lines.length > 0 && (
      <>
        <label className="at-find">
          <Icon name="search" />
          <input
            className="t-small"
            type="search"
            placeholder="Find somebody"
            aria-label="Find somebody"
            spellCheck={false}
            value={query}
            onChange={(e) => setQuery(e.currentTarget.value)}
          />
        </label>
        <Facts title="Everybody" lines={found.slice(0, MOST)} />
        <p className="t-small muted" aria-live="polite">
          {!found.length
            ? 'Nobody has this name.'
            : found.length > MOST &&
              `And ${(found.length - MOST).toLocaleString('en-US')} more. Search for a name to see them.`}
        </p>
      </>
    )
  )
}

export function Select({
  label,
  value,
  all,
  disabled,
  set,
}: {
  label: string
  value: string
  all: [string, string][]
  disabled: boolean
  set: (value: string) => void
}) {
  return (
    <select
      className="t-body"
      aria-label={label}
      value={value}
      disabled={disabled}
      onChange={(e) => set(e.currentTarget.value)}
    >
      {all.map(([value, text]) => (
        <option key={value} value={value}>
          {text}
        </option>
      ))}
    </select>
  )
}
