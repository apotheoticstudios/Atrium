import { useMemo, useState, type ReactNode } from 'react'
import type { Looks as Answer, LooksRule, LooksRules, Sex } from '../looks'
import { Acts, Bench, Choices, Find, Part, Switch, Tiles, type Tile } from './Bench'
import { Everybody } from './Person'
import { RailLine } from './Rail'
import { people, same, type Mirror } from './dress'
import { count, list } from './words'

const ALL = '*'
const NONE: LooksRules = { everybody: false, rules: [], player: null }
/** What a tile means that asks for nothing. */
const AUTOMATIC = ''
/** What the window shows apart from the groups. */
const EVERYONE = ''
const YOU = '*'
const CHANCES: [chance: number, text: string][] = [
  [10, 'One in ten'],
  [25, 'One in four'],
  [50, 'Every second one'],
  [100, 'All of them'],
]
const OPEN = { outfits: 'Open Outfit builder', settings: 'Open Mod settings' }
const RACEMENU = { name: 'RaceMenu', page: 19080 }
const SEXES: Record<Sex, string> = { female: 'women', male: 'men' }

/** One button that gives everybody a shape and a skin, and the rules behind it. */
export function Looks({
  looks: maker,
  name,
  off,
  deploy,
  open,
  supply,
  close,
  children,
}: {
  looks: Mirror
  /** Of the profile. */
  name: string
  /** Why nothing can be saved now. */
  off?: string
  /** Puts the profile into the game first. It is there already without this. */
  deploy?: () => void
  /** Opens the window of another tool, maybe at one place. Nothing if that tool is not there. */
  open: (kind: string, at?: string) => (() => void) | undefined
  /** The button that brings a mod from Nexus Mods into the game. */
  supply: (page: number, name: string) => ReactNode
  close: () => void
  /** What Atrium says or asks meanwhile. */
  children: ReactNode
}) {
  const { is, looking, error, saving, busy, rules: all, choose } = maker
  const { neverChange, person, followersToo } = maker
  const [at, setAt] = useState(EVERYONE)
  const [query, setQuery] = useState('')
  const frame = { title: 'NPC looks', close, note: children }
  const acts = { maker, none: NONE, off, deploy }
  const { lines, dressed } = useMemo(() => inOrder(is), [is])
  if (deploy || !is)
    return (
      <Bench
        {...frame}
        state={
          deploy
            ? (off ?? `Deploy ${name} to choose the looks of its people here.`)
            : error || 'Looking at the shapes and skins'
        }
        buttons={<Acts {...acts} />}
      />
    )

  const { everybody, rules, player } = all
  const empty = !everybody && !rules.length && player === null
  const { plan, needed } = is
  const [shapes, skins] = [merge(is.presets), is.skins].map(
    (list) => list.filter(({ fits }) => fits).length,
  )
  // Without it, everybody can still look as before again.
  const needs = empty && needed ? [] : (plan?.needs ?? [])
  const missing = needs.some((need) => need.startsWith(RACEMENU.name))
  const done = needed ? ' once you save.' : ', and it is saved.'
  const state = saving
    ? 'Making a mod of it'
    : busy
      ? 'Putting it into the game'
      : looking
        ? 'Looking at who gets what'
        : missing
          ? 'RaceMenu is missing. It shows the shapes and skins in the game.'
          : needs.length
            ? `Not there yet: ${needs.join('. ')}. Install it, then deploy.`
            : dressed
              ? `${people(dressed)} ${dressed === 1 ? 'gets' : 'get'} a look${done}`
              : player !== null
                ? is.presets.some(({ name }) => name === player)
                  ? `Only your character gets a shape${done}`
                  : 'The shape of your character is not in this profile any more.'
                : !empty
                  ? 'Nobody gets a look with this list.'
                  : needed
                    ? 'Everybody looks as before again once you save.'
                    : shapes || skins
                      ? `${count(shapes!, 'shape')} and ${count(skins!, 'skin')} fit the bodies of this profile.`
                      : 'No shape or skin fits the bodies of this profile. Install one, then deploy.'
  const why = off ?? (needs.length ? 'Install what is missing first' : undefined)

  const place = ({ name }: { name: string }) => is.groups.findIndex((one) => one.name === name)
  const usual = is.groups.filter(({ npcs }) => npcs > 0)
  const gone = rules.filter(({ name }) => !usual.some((group) => group.name === name))
  const groups = [...usual, ...gone.map(({ name }) => ({ name, npcs: 0 }))]
  // One that is gone stays there as long as it is open.
  if (at !== EVERYONE && at !== YOU && !groups.some(({ name }) => name === at))
    groups.push({ name: at, npcs: 0 })
  const group = groups.find(({ name }) => name === at)
  const rule = rules.find(({ name }) => name === at)
  /** Without anything of its own, a group gets what everybody gets. */
  const change = (now: Partial<LooksRule>) => {
    const old = rule ?? {
      ...{ name: at, who: { groups: [at] }, presets: [], skins: [], paints: [], chance: 25 },
    }
    const next = { ...old, ...now }
    const own = next.presets.length + next.skins.length + next.paints.length > 0
    // The first rule counts, so special people come before the townspeople.
    const others = rules.filter((one) => one !== rule)
    choose({
      ...all,
      rules: [...others, ...(own ? [next] : [])].sort((a, b) => place(a) - place(b)),
    })
  }
  /** The tiles for the skins or the tattoos of a group. */
  const pick = (key: 'skins' | 'paints', known: Tile[], first: Tile[]) => {
    const now = rule?.[key] ?? []
    const own = now.filter((name) => name !== ALL)
    // Then automatic means the same.
    const hasAny = everybody && key === 'skins'
    const lost = own.filter((name) => !known.some(({ value }) => value === name))
    return {
      many: true,
      all: [
        ...first.filter(({ value }) => value !== ALL || !hasAny),
        ...known,
        ...lost.map((name) => ({ value: name, name, about: 'Not in this profile' })),
      ],
      chosen: (value: string) =>
        value === AUTOMATIC ? !own.length && (hasAny || !now.includes(ALL)) : now.includes(value),
      disabled: saving,
      press: (value: string) =>
        change({
          [key]:
            value === ALL
              ? [ALL]
              : value === AUTOMATIC
                ? []
                : own.includes(value)
                  ? without(own, value)
                  : [...own, value],
        }),
    }
  }
  /** The same for the shapes of the women or the men, which are one list in the rule. */
  const pickShape = (sex: Sex) => {
    const now = rule?.presets ?? []
    const mine = is.presets.filter((one) => one.sex === sex)
    const others = is.presets.filter((one) => one.sex !== sex)
    const fitting = (all: Answer['presets']) =>
      all.filter(({ fits }) => fits).map(({ name }) => name)
    const isAny = (all: Answer['presets']) =>
      now.includes(ALL) ||
      (fitting(all).length > 1 && fitting(all).every((name) => now.includes(name)))
    const own = now.filter((name) => mine.some((one) => one.name === name))
    const any = isAny(mine)
    return {
      many: true,
      all: [
        ...automatic('shape').filter(
          ({ value }) => value !== ALL || (!everybody && fitting(mine).length > 0),
        ),
        ...byFit(mine),
      ],
      chosen: (value: string) =>
        value === ALL
          ? any
          : value === AUTOMATIC
            ? any
              ? everybody
              : !own.length
            : !any && own.includes(value),
      disabled: saving,
      press: (value: string) => {
        const next =
          value === AUTOMATIC
            ? []
            : value === ALL
              ? fitting(mine)
              : any
                ? [value]
                : own.includes(value)
                  ? without(own, value)
                  : [...own, value]
        // `*` is about both, so the other ones keep theirs by name. If all get one, they need none.
        const rest = isAny(others)
          ? everybody
            ? []
            : fitting(others)
          : now.filter((name) => name !== ALL && !own.includes(name))
        const both = value === ALL && (isAny(others) || (!rest.length && !fitting(others).length))
        change({ presets: both ? [ALL] : [...new Set([...rest, ...next])] })
      },
    }
  }
  const automatic = (what: string): Tile[] => [
    {
      value: AUTOMATIC,
      name: 'Automatic',
      about: everybody ? `Any ${what} that fits` : 'As they are now',
    },
    { value: ALL, name: `Any ${what}`, about: 'Atrium takes those that fit' },
  ]
  const lost = rule?.presets.filter(
    (name) => name !== ALL && !is.presets.some((one) => one.name === name),
  )
  const counts = plan?.rules.find((one) => one.name === at)

  const craft = { is, saving, neverChange, person }
  const go = (to: string) => {
    setQuery('')
    setAt(to)
  }
  const found = query.trim()
  const zero = empty && !needed
  const own = groups.flatMap(({ name }) => rules.find((one) => one.name === name) ?? [])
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
              name="Your character"
              here={!found && at === YOU}
              own={player !== null}
              go={() => go(YOU)}
            />
            <div className="cats">
              {groups.map(({ name, npcs }) => {
                const mine = rules.some((one) => one.name === name)
                return (
                  <RailLine
                    key={name}
                    name={name}
                    about={mine ? 'Your own choice' : undefined}
                    here={!found && at === name}
                    quiet={!mine && !everybody}
                    own={mine}
                    end={npcs.toLocaleString('en-US')}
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
            {found ? 'People' : at === YOU ? 'Your character' : (group?.name ?? 'Everyone')}
          </h2>
          {!found && !group && at !== YOU && !zero && (
            <Switch
              label="A look for everyone"
              on={everybody}
              disabled={saving || (!everybody && !shapes && !skins)}
              set={(on) => choose({ ...all, everybody: on })}
            />
          )}
        </>
      }
      buttons={
        <Acts
          {...acts}
          off={why}
          supply={missing && supply(RACEMENU.page, RACEMENU.name)}
          first={
            empty
              ? {
                  name: 'Give everyone a look',
                  off: !(shapes || skins),
                  go: () => choose({ ...all, everybody: true }),
                }
              : undefined
          }
        />
      }
    >
      <section className="at-pane" key={found ? 'found' : at}>
        {found ? (
          <Everybody
            lines={lines.map((one) => [one, one.name, about(one)])}
            query={found}
            none={
              plan
                ? 'No adult has this name.'
                : 'Give everyone a look first. Then you find people here.'
            }
            craft={craft}
          />
        ) : at === YOU ? (
          <>
            <p className="t-body">
              Your character gets this shape. Their face, skin and hair stay as you made them.
            </p>
            <Choices
              title="Shape"
              label="Shape of your character"
              find="Find a shape"
              all={[
                { value: AUTOMATIC, name: 'As it is' },
                ...byFit(merge(is.presets), true),
                ...(player && !is.presets.some(({ name }) => name === player)
                  ? [{ value: player, name: player, about: 'Not in this profile' }]
                  : []),
              ]}
              chosen={(name) => name === (player ?? AUTOMATIC)}
              disabled={saving}
              press={(name) => choose({ ...all, player: name || null })}
            />
          </>
        ) : group ? (
          <>
            {(['female', 'male'] as const).map(
              (sex) =>
                is.presets.some((one) => one.sex === sex) && (
                  <Choices
                    key={sex}
                    title={`Shape of the ${SEXES[sex]}`}
                    label={`Shape of ${SEXES[sex]} for ${at}`}
                    find="Find a shape"
                    {...pickShape(sex)}
                  />
                ),
            )}
            {!!lost?.length && (
              <Part
                title="Shapes that are gone"
                about={`${list(lost)} ${lost.length === 1 ? 'is' : 'are'} not in this profile.`}
                aside={
                  <button
                    className="at-btn t-small"
                    disabled={saving}
                    onClick={() =>
                      change({ presets: rule!.presets.filter((name) => !lost.includes(name)) })
                    }
                  >
                    Leave out
                  </button>
                }
              />
            )}
            {(is.skins.length > 0 || !!rule?.skins.length) && (
              <Choices
                title="Skin"
                label={`Skin for ${at}`}
                find="Find a skin"
                {...pick('skins', byFit(is.skins, true), automatic('skin'))}
              />
            )}
            {(is.paints.length > 0 || !!rule?.paints.length) && (
              <Choices
                title="Tattoos"
                label={`Tattoos for ${at}`}
                find="Find a tattoo"
                {...pick(
                  'paints',
                  is.paints.map(({ name, places }) => ({
                    value: name,
                    name,
                    about: places.join(', '),
                  })),
                  [
                    { value: AUTOMATIC, name: 'None' },
                    { value: ALL, name: 'Any tattoo' },
                  ],
                )}
              />
            )}
            {!!rule?.paints.length && (
              <Part
                title="How many get a tattoo"
                aside={
                  counts &&
                  !looking && <span className="t-small muted">{people(counts.paints)}</span>
                }
              >
                <Tiles
                  label={`How many of ${at} get a tattoo`}
                  all={(CHANCES.some(([chance]) => chance === rule.chance)
                    ? CHANCES
                    : [...CHANCES, [rule.chance, `${rule.chance} of 100`] as const]
                  ).map(([chance, name]) => ({ value: String(chance), name }))}
                  chosen={(chance) => chance === String(rule.chance)}
                  disabled={saving}
                  press={(chance) => change({ chance: Number(chance) })}
                />
              </Part>
            )}
            {lines.some((one) => one.group === at) && (
              <Part title="People">
                <Everybody
                  lines={lines
                    .filter((one) => one.group === at)
                    .map((one) => [one, one.name, about(one)])}
                  query=""
                  craft={craft}
                />
              </Part>
            )}
          </>
        ) : (
          <>
            {zero && (
              <p className="t-body">
                Atrium can give each adult a shape and a skin that fit their body, so people do not
                all look the same. Children and people with a skin of their own stay as they are.
              </p>
            )}
            <Problems plan={plan} disabled={saving} open={open} />
            {(!zero || is.people.followers) && (
              <Part
                title="Followers"
                about="They can get a look too. This switch is also the one for NPC clothing."
                aside={
                  <Switch
                    label="A look for followers"
                    on={is.people.followers}
                    disabled={saving}
                    set={followersToo}
                  />
                }
              />
            )}
            <Part
              title="Groups"
              about={
                own.length
                  ? undefined
                  : 'Press a group at the left to give it a look of its own, such as strong shapes for guards.'
              }
            >
              {own.length > 0 && (
                <ul className="at-facts groups">
                  {own.map((rule) => {
                    const n = plan?.rules.find(({ name }) => name === rule.name)
                    return (
                      <li key={rule.name}>
                        <button className="at-link t-body" onClick={() => go(rule.name)}>
                          {rule.name}
                        </button>
                        <span className="t-small muted">{summary(rule)}</span>
                        <span className="t-small muted">
                          {n && !looking ? people(Math.max(n.shapes, n.skins, n.paints)) : ''}
                        </span>
                      </li>
                    )
                  })}
                </ul>
              )}
            </Part>
            <Part title="What your mods bring">
              <ul className="at-facts groups">
                {(
                  [
                    ['shape', merge(is.presets).filter(({ fits }) => fits)],
                    ['skin', is.skins.filter(({ fits }) => fits)],
                    ['tattoo', is.paints],
                  ] as [string, { name: string }[]][]
                ).map(([what, all]) => (
                  <li key={what}>
                    <span className="t-body">{count(all.length, what)}</span>
                    <span className="t-small muted">{list(all.map(({ name }) => name))}</span>
                  </li>
                ))}
              </ul>
            </Part>
          </>
        )}
      </section>
    </Bench>
  )
}

/** What does not work, with the way to the tool that can repair it. */
function Problems({
  plan,
  disabled,
  open,
}: {
  plan: Answer['plan']
  disabled: boolean
  open: (kind: string, at?: string) => (() => void) | undefined
}) {
  const { needs = [], notes = [] } = plan ?? {}
  // What is missing stands at the bottom of the window.
  const problems = (plan?.problems ?? [])
    .map((one) => ({ ...one, lines: one.lines.filter((line) => !needs.includes(line)) }))
    .filter(({ lines }) => lines.length)
  return (
    problems.length + notes.length > 0 && (
      <Part title="Good to know">
        <ul className="at-facts problems">
          {problems.map(({ title, lines, open: tool }) => {
            const go = tool && open(tool.kind, tool.at)
            const text = tool && OPEN[tool.kind]
            return (
              <li key={title}>
                <div>
                  <span className="t-body">{title}</span>
                  <span className="t-small muted">{lines.join('. ')}</span>
                </div>
                {go && (
                  <button
                    className="at-btn t-small"
                    aria-label={`${text}: ${title}`}
                    disabled={disabled}
                    onClick={go}
                  >
                    {text}
                  </button>
                )}
              </li>
            )
          })}
          {notes.map((note) => (
            <li key={note}>
              <span className="t-body">{note}</span>
            </li>
          ))}
        </ul>
      </Part>
    )
  )
}

const without = (all: string[], name: string) => all.filter((one) => one !== name)

/** Those who get something come first. Whoever never changes stays in their place in the list. */
function inOrder(is?: Answer) {
  const all = is?.plan?.npcs ?? []
  const never = new Set(is?.people.never)
  const gets = (one: (typeof all)[number]) => !!(one.shape || one.skin || one.paints.length)
  const isFirst = all.map((one) => gets(one) || never.has(one.id))
  const lines = [...all.filter((_, i) => isFirst[i]), ...all.filter((_, i) => !isFirst[i])]
  return { lines, dressed: all.filter(gets).length }
}

/** Those for another body come last. */
function byFit(all: { name: string; sexes?: Sex[]; fits: boolean }[], whose = false): Tile[] {
  return [...all]
    .sort((a, b) => +b.fits - +a.fits)
    .map(({ name, sexes, fits }) => ({
      value: name,
      name,
      about:
        [
          ...(whose && sexes ? [`For ${sexes.map((sex) => SEXES[sex]).join(' and ')}`] : []),
          ...(fits ? [] : [whose ? 'made for another body' : 'Made for another body']),
        ].join(', ') || undefined,
    }))
}

/** One line for each name. */
function merge(all: Answer['presets']) {
  const found = new Map<string, { name: string; sexes: Sex[]; fits: boolean }>()
  for (const { name, sex, fits } of all) {
    const one = found.get(name) ?? { name, sexes: [], fits: false }
    found.set(name, { name, sexes: [...one.sexes, sex], fits: one.fits || fits })
  }
  return [...found.values()]
}

/** "Slim. Any skin. A tattoo for one in four" */
function summary({ presets, skins, paints, chance }: LooksRule) {
  const names = (all: string[], what: string) =>
    all.includes(ALL) ? [`Any ${what}`] : all.length ? [list(all)] : []
  const few = CHANCES.find(([n]) => n === chance)?.[1] ?? `${chance} of 100`
  return [
    ...names(presets, 'shape'),
    ...names(skins, 'skin'),
    ...(paints.length ? [`Tattoos for ${few.toLowerCase()}`] : []),
  ].join('. ')
}

function about(one: NonNullable<NonNullable<Mirror['is']>['plan']>['npcs'][number]) {
  const texts = [
    ...(one.shape ? [`Shape: ${one.shape}`] : []),
    ...(one.skin ? [`Skin: ${one.skin}`] : []),
    ...one.paints.map((paint) => `Tattoo: ${paint}`),
  ]
  if (texts.length) return texts.join('. ')
  const why = new Set([one.shape_by, one.skin_by])
  return `Nothing: ${[...why].join('. ')}`
}
