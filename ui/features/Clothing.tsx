import { useState } from 'react'
import type { ClothingMod, ClothingPerson, ClothingRule, ClothingRules, Kind } from '../clothing'
import { Bench, Choices, FEW, Find, Part, Switch, Tiles, type Tile } from './Bench'
import { hint } from './Hint'
import { Everybody } from './Person'
import { RailLine } from './Rail'
import { people, same, type Wardrobe } from './dress'
import { count, list } from './words'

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
const WEAR: [Kind[], string][] = [
  [['strong', 'heavy', 'light'], 'Strong armour'],
  [['heavy', 'light'], 'Heavy armour'],
  ...kinds.slice(2).map(([kind, text]): [Kind[], string] => [[kind], text]),
  [[], 'Same kind as now'],
]
const NONE: ClothingRules = { rules: [], clothes: {} }
const NEW = '*'
const AUTOMATIC = 'automatic'
/** What the window shows apart from the groups. */
const EVERYONE = ''
const MODS = '*'
const title = (plugin: string) => plugin.replace(/\.es[mpl]$/i, '')
const hasClothes = (mod: ClothingMod) => Object.keys(mod.kinds).length > 0
const wear = (own: Kind[]) =>
  WEAR.find(([kinds]) => same(kinds, own))?.[1] ?? list(own.map((kind) => KINDS[kind]))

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
    person,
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
  const [at, setAt] = useState(EVERYONE)
  const [query, setQuery] = useState('')
  const [wanted, setWanted] = useState('')
  const frame = { title: 'NPC clothing', close }
  const { rules, clothes } = all
  if (deploy || !is)
    return (
      <Bench
        {...frame}
        state={
          deploy ? `Deploy ${name} to dress its people here.` : error || 'Looking at the clothes'
        }
        buttons={
          <>
            {!deploy && error && !same(all, NONE) && (
              <button className="at-btn t-strong" onClick={() => choose(NONE)}>
                Clear the list
              </button>
            )}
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
          </>
        }
      />
    )

  const { plan, everyone, distributor, needed, saved } = is
  const mods = is.mods.filter(
    (mod) => !mod.game && (hasClothes(mod) || Object.keys(mod.unsure).length > 0),
  )
  // The new ones come first, and those without anything to give last.
  const order = (mod: ClothingMod) => (hasClothes(mod) ? +!!mod.worn : 2)
  mods.sort((a, b) => order(a) - order(b) || a.name.localeCompare(b.name))
  const fresh = mods.filter((mod) => !mod.worn && hasClothes(mod) && clothes[mod.name] !== null)
  const size = (group: string) => is.groups.find(({ name }) => name === group)?.npcs ?? 0
  // Skyrim does not have all groups if it is another version.
  const usual = everyone.filter(({ name }) => size(name) > 0)
  const place = ({ name }: { name: string }) => everyone.findIndex((one) => one.name === name)
  const groups = [
    ...usual,
    ...rules.filter((rule) => !usual.some(({ name }) => name === rule.name)),
  ]
  const rule = rules.find((one) => one.name === at)
  const group = groups.find((one) => one.name === at)

  const dressed = plan?.npcs.length ?? 0
  const state = saving
    ? 'Making a mod of it'
    : looking
      ? 'Looking at who gets what'
      : !distributor
        ? 'Install the mod Spell Perk Item Distributor (SPID) first. It dresses people in the game.'
        : rules.length
          ? dressed
            ? `${people(dressed)} ${dressed === 1 ? 'gets' : 'get'} new clothes${needed ? ' once you save.' : ', and it is saved.'}`
            : 'Nobody gets new clothes with this list.'
          : needed
            ? 'Everybody gets their own clothes back once you save.'
            : fresh.length
              ? `${count(fresh.length, 'mod')} ${fresh.length === 1 ? 'has' : 'have'} clothes that nobody wears yet.`
              : 'No mod has clothes that nobody wears yet. Install one, then deploy.'
  const why = off ?? (dressed && !distributor ? 'Install SPID first' : undefined)
  const setRules = (rules: ClothingRules['rules']) => choose({ ...all, rules })
  const turn = (group: ClothingRule, on: boolean) =>
    setRules(
      on
        ? // The first rule counts, so special people come before the townspeople.
          [...rules, group].sort((a, b) => place(a) - place(b))
        : rules.filter(({ name }) => name !== group.name),
    )
  const change = (now: Partial<ClothingRule>) =>
    setRules(rules.map((one) => (one === rule ? { ...one, ...now } : one)))
  const dress = () =>
    setRules(usual.map((one) => rules.find(({ name }) => name === one.name) ?? one))
  const isOwn = (rule?: ClothingRule) => {
    const usual = everyone.find(({ name }) => name === rule?.name)
    return !!rule && (!same(rule.kinds, usual?.kinds) || !same(rule.mods, usual?.mods))
  }

  const isNever = ({ id }: ClothingPerson) => is.people.never.includes(id)
  // Somebody who never changes stays in their place in the list.
  const first = [...(plan?.npcs ?? []), ...(plan?.not.filter(isNever) ?? [])].sort(
    (a, b) =>
      place({ name: a.rule }) - place({ name: b.rule }) ||
      a.name.localeCompare(b.name) ||
      a.id.localeCompare(b.id),
  )
  const everybody = [...first, ...(plan?.not.filter((one) => !isNever(one)) ?? [])]
  const lines = (all: typeof everybody, group: boolean) =>
    all.map((one): [ClothingPerson, string, string] => [
      one,
      one.name + (group ? ` (${one.rule})` : ''),
      'gets' in one ? one.gets.name : 'Keeps: ' + one.why,
    ])
  const craft = { is, saving, neverChange, person }
  /** "285 of 316 get new clothes" */
  const getting = (group: string) => {
    const n = plan?.npcs.filter((one) => one.rule === group).length ?? 0
    return (
      <span className="t-small muted">
        {looking || !plan ? '' : `${n.toLocaleString('en-US')} of ${people(size(group))}`}
      </span>
    )
  }
  const named = mods.filter(({ name }) =>
    title(name).toLowerCase().includes(wanted.trim().toLowerCase()),
  )
  const go = (to: string) => {
    setQuery('')
    setWanted('')
    setAt(to)
  }

  function choices(rule: ClothingRule) {
    const usual = everyone.find(({ name }) => name === rule.name)
    const auto = !!usual && same(rule.kinds, usual.kinds)
    const from = rule.mods.includes(NEW) ? [...fresh] : []
    from.push(...mods.filter((mod) => rule.mods.includes(mod.name) && !from.includes(mod)))
    const wears: Tile[] = WEAR.filter(([kinds]) => !same(kinds, usual?.kinds)).map(
      ([kinds, name]) => {
        const n = from.reduce((n, mod) => n + (kindsOf(mod, clothes)[kinds[0]] ?? 0), 0)
        return {
          value: kinds.join(),
          name,
          about: kinds.length ? count(n, 'outfit') : 'Armour stays armour, robes stay robes',
          off: kinds.length && !n ? `None of these mods has ${name.toLowerCase()}` : undefined,
        }
      },
    )
    if (usual)
      wears.unshift({
        value: AUTOMATIC,
        name: 'Automatic',
        about: wear(usual.kinds),
      })
    const fits = (mod: ClothingMod) => {
      const own = kindsOf(mod, clothes)
      return !rule.kinds.length || rule.kinds.some((kind) => own[kind])
    }
    const gone = rule.mods.filter((name) => name !== NEW && !mods.some((mod) => mod.name === name))
    const sources: Tile[] = [
      { value: NEW, name: 'All new clothes', about: count(fresh.length, 'mod') },
      ...mods
        .filter((mod) => hasClothes(mod))
        .sort((a, b) => +fits(b) - +fits(a))
        .map((mod) => ({
          value: mod.name,
          name: title(mod.name),
          about: has(kindsOf(mod, clothes), rule.kinds) || has(kindsOf(mod, clothes)),
          off:
            clothes[mod.name] === null
              ? 'You turned it off in Your mods'
              : fits(mod)
                ? undefined
                : 'It has nothing of this kind',
        })),
      ...gone.map((name) => ({ value: name, name: title(name), about: 'Not in this profile' })),
    ]
    const press = (name: string) => {
      if (name === NEW || rule.mods.includes(NEW)) return change({ mods: [name] })
      const left = rule.mods.includes(name)
        ? rule.mods.filter((one) => one !== name)
        : [...rule.mods, name]
      change({ mods: left.length ? left : [NEW] })
    }
    return (
      <>
        <Part title="What they wear">
          <Tiles
            label={`Clothes for ${rule.name}`}
            all={wears}
            chosen={(value) => value === (auto ? AUTOMATIC : rule.kinds.join())}
            disabled={saving}
            press={(value) =>
              change({
                kinds:
                  value === AUTOMATIC ? usual!.kinds : (value.split(',').filter(Boolean) as Kind[]),
              })
            }
          />
        </Part>
        <Choices
          title="From these mods"
          label={`Mods for ${rule.name}`}
          find="Find a mod"
          many
          all={sources}
          chosen={(name) => rule.mods.includes(name)}
          disabled={saving}
          press={press}
        />
      </>
    )
  }

  const found = query.trim().toLowerCase()
  const zero = !rules.length && !needed
  return (
    <Bench
      {...frame}
      state={state}
      rail={
        <>
          <Find text="Find somebody" value={query} set={setQuery} />
          <div className="scroll">
            <RailLine
              name="Everyone"
              here={!found && at === EVERYONE}
              end={dressed && !looking ? dressed.toLocaleString('en-US') : undefined}
              go={() => go(EVERYONE)}
            />
            <RailLine
              name="Your mods"
              here={!found && at === MODS}
              end={mods.length ? mods.length.toLocaleString('en-US') : undefined}
              go={() => go(MODS)}
            />
            <div className="cats">
              {groups.map(({ name }) => {
                const rule = rules.find((one) => one.name === name)
                return (
                  <RailLine
                    key={name}
                    name={name}
                    about={
                      isOwn(rule) ? 'Your own choice' : rule ? undefined : 'They keep their clothes'
                    }
                    here={!found && at === name}
                    quiet={!rule}
                    own={isOwn(rule)}
                    end={size(name).toLocaleString('en-US')}
                    go={() => go(name)}
                  />
                )
              })}
            </div>
          </div>
        </>
      }
      head={
        <>
          <h2 className="t-strong">
            {found ? 'People' : at === MODS ? 'Your mods' : (group?.name ?? 'Everyone')}
          </h2>
          {!found && at === MODS && mods.length > FEW && (
            <Find text="Find a mod" value={wanted} set={setWanted} />
          )}
          {!found && at !== MODS && (group || !zero) && (
            <Switch
              label={`New clothes for ${group?.name ?? 'everyone'}`}
              on={group ? !!rule : rules.length > 0}
              disabled={saving}
              set={(on) => (group ? turn(group, on) : on ? dress() : setRules([]))}
            />
          )}
        </>
      }
      buttons={
        <>
          {!same(all, saved ?? NONE) && (
            <button
              className="at-btn t-strong"
              disabled={saving}
              onClick={() => choose(saved ?? NONE)}
            >
              Undo changes
            </button>
          )}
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
            zero && (
              <button
                className="at-btn t-strong primary"
                disabled={saving || !fresh.length}
                onClick={dress}
              >
                Dress everyone
              </button>
            )
          )}
        </>
      }
    >
      <section className="at-pane" key={found ? 'found' : at}>
        {found ? (
          <Everybody lines={lines(everybody, true)} query={found} craft={craft} />
        ) : at === MODS ? (
          <ul className="at-facts mods" aria-label="Clothes of your mods">
            {named.map((mod) => (
              <li key={mod.name}>
                <div>
                  <span className="t-body">{title(mod.name)}</span>
                  <span className="t-small muted">{about(mod)}</span>
                </div>
                <Select
                  label={`What ${title(mod.name)} is`}
                  value={clothes[mod.name] ?? ''}
                  all={[['', 'Automatic'], ...kinds]}
                  disabled={saving || clothes[mod.name] === null}
                  set={(kind) => setMod(mod, (kind as Kind) || undefined)}
                />
                <Switch
                  label={`Clothes of ${title(mod.name)}`}
                  on={clothes[mod.name] !== null}
                  disabled={saving}
                  set={(on) => setMod(mod, on ? undefined : null)}
                />
              </li>
            ))}
            {!named.length && (
              <li>
                <span className="t-body muted">
                  {mods.length ? 'No mod has this name.' : 'No mod in this profile has clothes.'}
                </span>
              </li>
            )}
          </ul>
        ) : group ? (
          rule ? (
            <>
              {choices(rule)}
              <Part title="People" aside={getting(rule.name)}>
                <Everybody
                  lines={lines(
                    everybody.filter((one) => one.rule === rule.name),
                    false,
                  )}
                  query=""
                  craft={craft}
                />
              </Part>
            </>
          ) : (
            <p className="t-body muted">They keep the clothes that they wear now.</p>
          )
        ) : (
          <>
            {(plan?.problems.length ?? 0) > 0 && (
              <Part title="Good to know">
                <ul className="at-facts">
                  {plan!.problems.map((text) => (
                    <li key={text} className="t-body">
                      {text}
                    </li>
                  ))}
                </ul>
              </Part>
            )}
            {zero ? (
              <p className="t-body">
                Atrium can give each group what suits them. Children, followers and people with
                clothes of their own, such as quest characters, stay as they are.
              </p>
            ) : (
              <Part
                title="Followers"
                about="They would take off what you gave them each time the game starts."
                aside={
                  <Switch
                    label="New clothes for followers"
                    on={is.people.followers}
                    disabled={saving}
                    set={followersToo}
                  />
                }
              />
            )}
            <Part title="Groups">
              <ul className="at-facts groups">
                {groups.map((group) => {
                  const rule = rules.find(({ name }) => name === group.name)
                  const now = zero ? group : rule
                  const { mods } = now ?? { mods: [NEW] }
                  return (
                    <li key={group.name}>
                      <button className="at-link t-body" onClick={() => go(group.name)}>
                        {group.name}
                      </button>
                      <span className="t-small muted">
                        {now ? wear(now.kinds) : 'Their own clothes'}
                        {!mods.includes(NEW) && ` from ${list(mods.map(title))}`}
                      </span>
                      {rule && getting(group.name)}
                    </li>
                  )
                })}
              </ul>
            </Part>
          </>
        )}
      </section>
    </Bench>
  )

  function setMod(mod: ClothingMod, to: Kind | null | undefined) {
    const { [mod.name]: _, ...others } = clothes
    choose({ rules, clothes: to === undefined ? others : { ...others, [mod.name]: to } })
  }
}

/** What a mod has of each kind, with what the user says about it. */
function kindsOf(mod: ClothingMod, clothes: ClothingRules['clothes']): ClothingMod['kinds'] {
  const own = clothes[mod.name]
  if (own === undefined) return mod.kinds
  if (own === null) return {}
  const all = [...Object.values(mod.kinds), ...Object.values(mod.unsure)]
  return { [own]: all.reduce((sum, n) => sum + n, 0) }
}

/** "8 fine clothes, 4 robes", or only of the kinds that count. */
const has = (own: ClothingMod['kinds'], only: Kind[] = []) =>
  kinds
    .filter(([kind]) => !only.length || only.includes(kind))
    .flatMap(([kind, text]) =>
      own[kind] ? [`${own[kind].toLocaleString('en-US')} ${text.toLowerCase()}`] : [],
    )
    .join(', ')

/** "8 fine clothes, 4 robes. Not sure about 3: nothing says if it is fine or simple." */
function about({ kinds: own, unsure, worn }: ClothingMod) {
  const all = has(own)
  const odd = Object.entries(unsure).map(([why, n]) => `Not sure about ${n}: ${why}.`)
  if (!odd.length && !worn) return all
  const texts = all ? [all + '.', ...odd] : odd
  return [...texts, ...(worn ? [`${people(worn)} may wear it already.`] : [])].join(' ')
}

function Select({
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
