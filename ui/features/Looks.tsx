import { useState } from 'react'
import type { Looks as Answer, LooksRule, LooksRules, Sex } from '../looks'
import { Bench, Choices, Find, Part, Switch, Tiles, type Tile } from './Bench'
import { hint } from './Hint'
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
const SEXES: Record<Sex, string> = { female: 'women', male: 'men' }

/** One button that gives everybody a shape and a skin, and the rules behind it. */
export function Looks({
  looks: {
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
  open,
  close,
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
  close: () => void
}) {
  const [at, setAt] = useState(EVERYONE)
  const [query, setQuery] = useState('')
  const frame = { title: 'NPC looks', close }
  if (deploy || !is)
    return (
      <Bench
        {...frame}
        state={
          deploy
            ? `Deploy ${name} to choose the looks of its people here.`
            : error || 'Looking at the shapes and skins'
        }
        buttons={
          <>
            {/* The list itself can be what the program refuses. */}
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

  const { everybody, rules, player } = all
  const empty = !everybody && !rules.length && player === null
  const { plan, needed, saved } = is
  const [shapes, skins] = [is.presets, is.skins].map(
    (list) => list.filter(({ fits }) => fits).length,
  )
  const gets = plan?.npcs.filter(({ shape, skin, paints }) => shape || skin || paints.length) ?? []
  const never = plan?.npcs.filter(({ id }) => is.people.never.includes(id)) ?? []
  // Somebody who never changes stays in their place in the list.
  const first = plan?.npcs.filter((one) => gets.includes(one) || never.includes(one)) ?? []
  const lines = [...new Set([...first, ...(plan?.npcs ?? [])])]
  const needs = plan?.needs ?? []
  const done = needed ? ' once you save.' : ', and it is saved.'
  const state = saving
    ? 'Making a mod of it'
    : looking
      ? 'Looking at who gets what'
      : needs.length
        ? `Not there yet: ${needs.join('. ')}. Install it, then deploy.`
        : gets.length
          ? `${people(gets.length)} ${gets.length === 1 ? 'gets' : 'get'} a look${done}`
          : player !== null
            ? `Only your character gets a shape${done}`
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
  /** The tiles for one of the three lists of a rule. */
  const pick = (key: 'presets' | 'skins' | 'paints', known: Tile[], first: Tile[]) => {
    const now = rule?.[key] ?? []
    const own = now.filter((name) => name !== ALL)
    // Then automatic means the same.
    const hasAny = everybody && key !== 'paints'
    const lost = own.filter((name) => !known.some(({ value }) => value === name))
    // Only those that this part shows, such as the shapes of women.
    const here = own.filter((name) => known.some(({ value }) => value === name))
    return {
      many: true,
      all: [
        ...first.filter(({ value }) => value !== ALL || !hasAny),
        ...known,
        ...(key === 'presets'
          ? []
          : lost.map((name) => ({ value: name, name, about: 'Not in this profile' }))),
      ],
      chosen: (value: string) =>
        value === AUTOMATIC
          ? !here.length && (hasAny || !now.includes(ALL)) && (key === 'presets' || !lost.length)
          : now.includes(value),
      disabled: saving,
      press: (value: string) =>
        change({
          [key]:
            value === ALL
              ? [ALL]
              : value === AUTOMATIC
                ? key === 'presets'
                  ? own.filter((name) => !here.includes(name))
                  : []
                : now.includes(value)
                  ? own.filter((name) => name !== value)
                  : [...own, value],
        }),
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
  const shapesOf = (sex: Sex) => byFit(is.presets.filter((one) => one.sex === sex))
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
              end={gets.length && !looking ? gets.length.toLocaleString('en-US') : undefined}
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
                disabled={saving || !(shapes || skins)}
                onClick={() => choose({ ...all, everybody: true })}
              >
                Give everyone a look
              </button>
            )
          )}
        </>
      }
    >
      <section className="at-pane" key={found ? 'found' : at}>
        {found ? (
          <Everybody
            lines={lines.map((one) => [one, one.name, about(one)])}
            query={found}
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
                    {...pick('presets', shapesOf(sex), automatic('shape'))}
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
                all look the same. Children, followers and people with a skin of their own stay as
                they are.
              </p>
            )}
            <Problems plan={plan} disabled={saving} open={open} />
            {!zero && (
              <Part
                title="Followers"
                about="They can get a look too."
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
  const { problems = [], notes = [] } = plan ?? {}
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
