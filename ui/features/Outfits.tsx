import { useEffect, useState, type ReactNode } from 'react'
import type { Choice, Outfits as Plan } from '../outfits'
import { Bench, Choices, FEW, Find, Part, Select, Tiles, type Tile } from './Bench'
import type { IconName } from '../icons'
import { Track } from './Downloads'
import { Figure, nameOf, Picture, Sign, type Pictures, usePictures } from './Garments'
import { hint } from './Hint'
import { RailLine } from './Rail'
import { Turned } from './Turned'
import { together, type OutfitShelf } from './builds'
import type { Wardrobe } from './dress'
import { count, fileName, sized } from './words'

const NO_REASON = 'BodySlide does not say why. It must be version 6.1 or newer.'
/** How many lines a list has at once. */
const MOST = 100
/** Pieces of the same mod in one line. Those of no mod have the name of their file, and its folder. */
function byMod({ mods }: Plan, meshes: string[]): Line[] {
  const all = new Map<string, string[]>()
  for (const mesh of meshes) all.set(mods[mesh] ?? '', [...(all.get(mods[mesh] ?? '') ?? []), mesh])
  const lines = [...all].sort(([a], [b]) => a.localeCompare(b))
  return lines.flatMap(([mod, own]): Line[] =>
    mod
      ? [{ name: mod, more: count(own.length, 'piece'), of: own[0] }]
      : own.map((mesh) => ({
          of: mesh,
          name: nameOf(fileName(mesh).replace(/(_[01])?(\.nif)?$/i, '')).replace(/^./, (a) =>
            a.toUpperCase(),
          ),
          more: mesh.replace(/^meshes[\\/]/i, '').replace(/[\\/]?[^\\/]*$/, ''),
        })),
  )
}

/** One button that builds all clothing for the body of the profile, and what to know about it. */
export function Outfits({
  outfits,
  wardrobe,
  name,
  off,
  deploy,
  browse,
  close,
  children,
}: {
  outfits: OutfitShelf
  /** The program for clothing, which draws them. */
  wardrobe: Wardrobe
  /** Of the profile. */
  name: string
  /** Why nothing can be built now. */
  off?: string
  /** Puts the profile into the game first. It is there already without this. */
  deploy?: () => void
  /** Opens Browse, where whoever has no body for the outfits finds one. */
  browse: () => void
  close: () => void
  /** What Atrium says or asks meanwhile. */
  children: ReactNode
}) {
  const { plan, looking, error, building, at: far, choice, choose, clear, undo } = outfits
  const { again, build, stop } = outfits
  const pictures = usePictures(
    wardrobe.pictures,
    building || wardrobe.busy || !!deploy,
    wardrobe.model,
  )
  // BodySlide can run meanwhile or before, where people make presets.
  useEffect(() => {
    again()
    addEventListener('focus', again)
    return () => removeEventListener('focus', again)
  }, [again])
  const [at, setAt] = useState<string>()
  const [wanted, setWanted] = useState('')
  /** What was left out or brought back on this page. It stays in its place, to take it back. */
  const [here, setHere] = useState<(Piece & { why?: string })[]>([])
  const { builds = [], questions = [], failed = [], needed } = plan ?? {}
  const changed = builds.reduce((sum, build) => sum + (build.changed ?? 0), 0)
  const total = builds.reduce((sum, { sets }) => sum + sets, 0)
  const state = deploy ? (
    (off ?? `Deploy ${name} to build its outfits here.`)
  ) : building ? (
    // A screen reader would say each number.
    <>
      {`Building ${changed ? count(changed, 'outfit') : 'outfits'}. `}
      {far?.done ? (
        <span aria-hidden="true">
          {`${far.done.toLocaleString('en-US')} done${far.left ? `, ${far.left}` : ''}. `}
        </span>
      ) : (
        'This can take minutes. '
      )}
      You can close this window.
    </>
  ) : !plan ? (
    error || 'Looking at the outfits'
  ) : looking ? (
    'Looking at the outfits'
  ) : plan.bodySlide === false && total ? (
    'BodySlide is missing. Install the mod “BodySlide and Outfit Studio”, then deploy.'
  ) : questions.length ? (
    'Choose first, then build.'
  ) : needed ? (
    (off ??
    (changed
      ? `${changed.toLocaleString('en-US')} of ${count(total, 'outfit')} are new or changed.`
      : 'Something changed since the last build.'))
  ) : total ? (
    `${count(total - failed.length, 'outfit')} ${total - failed.length === 1 ? 'is' : 'are'} up to date.`
  ) : (
    'There is nothing to build.'
  )
  const buttons = deploy ? (
    <button className="at-btn t-strong primary" disabled={!!off} onClick={deploy}>
      Deploy
    </button>
  ) : building ? (
    <button className="at-btn t-strong" onClick={stop}>
      Stop
    </button>
  ) : !plan ? (
    error && (
      <>
        {/* What was chosen can be what the program fails with. */}
        {clear && (
          <button className="at-btn t-strong" onClick={clear}>
            Clear your choices
          </button>
        )}
        <button className="at-btn t-strong primary" onClick={again}>
          Try again
        </button>
      </>
    )
  ) : plan.bodySlide === false || (!needed && !builds.length && !plan.installed.flat().length) ? (
    <button className="at-btn t-strong primary" onClick={browse}>
      Browse mods
    </button>
  ) : (
    <>
      {undo && (
        <button className="at-btn t-strong" onClick={undo}>
          Undo changes
        </button>
      )}
      {(needed !== false || failed.length > 0) && (
        <button
          className={'at-btn t-strong' + (needed ? ' primary' : '')}
          disabled={!!off || looking || questions.length > 0}
          {...hint(
            off ??
              (questions.length
                ? `Choose a ${questions.some((q) => q.answer === '--body') ? 'body' : 'shape'} first`
                : undefined),
          )}
          onClick={build}
        >
          {needed === false
            ? 'Try the rest again'
            : changed
              ? `Build ${count(changed, 'outfit')}`
              : 'Build outfits'}
        </button>
      )}
    </>
  )
  const note = (
    <>
      {building && <Track name="Building outfits" at={far?.done && (far.done / far.total) * 100} />}
      {children}
      <Turned pictures={pictures} />
    </>
  )
  const frame = { title: 'Outfit builder', state, note, buttons, close }
  if (!plan) return <Bench {...frame} />

  const people = plan.installed.flatMap((bodies, i) => {
    const asks = questions.find((q) => q.answer === '--body' && bodies.includes(q.choices[0]!))
    const now = bodies.find((body) => [...builds, ...questions].some((b) => b.body === body))
    const mine = bodies.find((body) => choice.bodies.includes(body))
    const body = asks ? undefined : (now ?? mine)
    const build = builds.find((one) => one.body === body)
    const asked = questions.find((q) => q.answer === '--preset' && q.body === body)
    const shapes = [...new Set(build?.presets ?? asked?.choices ?? [])]
    // Without a word about it, the program is one from before and has to be told.
    const auto = plan.automatic?.[i]
    return bodies.length
      ? { name: SEXES[i]!, bodies, body, mine, auto, build, shapes, open: !!asks || !!asked }
      : []
  })
  // Some bodies are no choice, since they stand beside the other ones.
  for (const build of builds.filter((one) => !people.some(({ body }) => body === one.body))) {
    const { body } = build
    people.push({
      ...{ name: body, bodies: [body], body, mine: undefined, auto: null, build },
      ...{ shapes: [...new Set(build.presets)], open: false },
    })
  }
  /** The shape that the user chose, if it is still one. */
  const own = (build?: Plan['builds'][number]) =>
    build?.presets.find((name) => name === choice.presets[build.body])
  const { causes = [], choices = [] } = plan
  // The same file can be written in two ways.
  const gone = new Set(choice.leave?.map((mesh) => mesh.toLowerCase()))
  const isGone = ({ mesh }: { mesh: string }) => gone.has(mesh.toLowerCase())
  const isOne = (mesh: string) => (one: Piece) => one.mesh.toLowerCase() === mesh.toLowerCase()
  const setOut = (those: Piece[], out: boolean) => {
    const isOf = (mesh: string) => those.some(isOne(mesh))
    const others = (choice.leave ?? []).filter((mesh) => !isOf(mesh))
    setHere([...here.filter(({ mesh }) => !isOf(mesh)), ...those])
    choose({ ...choice, leave: out ? [...others, ...those.map(({ mesh }) => mesh)] : others })
  }
  /** A button to leave out this piece, or to build it all the same. */
  const leave = (one: Piece & { why?: string }) => {
    const text = isGone(one) ? 'Bring back' : 'Leave out'
    return (
      <button
        className="at-btn t-small"
        disabled={building}
        aria-label={`${text} ${one.set}`}
        // Holding the key down or a double click would take it back at once.
        onKeyDown={(e) => e.repeat && e.preventDefault()}
        onClick={(e) => e.detail < 2 && setOut([one], !isGone(one))}
      >
        {text}
      </button>
    )
  }
  /** The same for all that are found. */
  const every = (out: boolean) => (found: Line[]) => {
    const those = found.flatMap(({ piece }) => (piece && isGone(piece) !== out ? [piece] : []))
    return (
      those.length > 1 && (
        <button className="at-btn t-small" disabled={building} onClick={() => setOut(those, out)}>
          {out ? 'Leave out all' : 'Bring back all'} {those.length.toLocaleString('en-US')}
        </button>
      )
    )
  }
  /** One that is left out has several names, of which only one is for the body that is built. */
  const nameIn = (sets: string[]) =>
    sets.find((set) => builds.some(({ body }) => set.includes(body))) ?? sets[0]
  const pieces = plan.pieces ?? []
  // Until the program has looked again, they are still where they were.
  const left = (plan.left ?? [])
    .filter(({ mesh }) => !pieces.some(isOne(mesh)))
    .map(({ sets, ...one }) => ({ mod: null, ...one, set: nameIn(sets) ?? one.mesh }))
  const worn = [plan.pieces, plan.choices, plan.guessed, plan.without, plan.left]
  const parts = new Map(
    worn.flatMap((all = []) => all.map(({ mesh, part }) => [mesh?.toLowerCase(), part] as const)),
  )
  /** With those that were there when the page was opened. */
  const linesOf = (out: boolean) =>
    [...pieces, ...left]
      .filter((one) => isGone(one) === out && !here.some(isOne(one.mesh)))
      .concat(here.map((one) => ({ ...one, mod: pieces.find(isOne(one.mesh))?.mod ?? one.mod })))
      .sort((a, b) => a.set.localeCompare(b.set))
      .map((one): Line => {
        const isBody = BODY.test(one.mesh)
        const mod = one.mod ?? plan.mods[one.mesh]
        const bare =
          'bare' in one && one.bare && 'Its mod only has files to build it, so nobody sees it'
        const more = isBody ? 'The body itself' : [mod, bare].filter(Boolean).join('. ')
        const line = { key: one.mesh, name: one.set, more, of: one.mesh }
        // Without it, no clothes fit and no skin does.
        return isBody && !isGone(one) ? line : { ...line, piece: one, aside: leave(one) }
      })
  const lists = (
    [
      {
        title: ALL,
        icon: 'outfits',
        about: 'Atrium builds these. What you leave out stays as its mod made it.',
        every: every(true),
        size: pieces.filter((one) => !isGone(one)).length,
        lines: at === ALL ? linesOf(false) : [],
      },
      {
        title: LEFT,
        icon: 'off',
        about: 'You left these out, so they stay as their mods made them.',
        own: true,
        every: every(false),
        size: [...pieces, ...left].filter(isGone).length,
        lines: at === LEFT ? linesOf(true) : [],
      },
      {
        title: 'Several versions',
        icon: 'conflicts',
        about:
          'Several mods or versions make these. Atrium takes one of them. Choose another one if it looks wrong in the game.' +
          (choices.some(({ versions }) => versions?.some((one) => version(one).startsWith(MOVES)))
            ? ' Moving cloth needs a mod for physics in the game, such as Faster HDT-SMP.'
            : ''),
        own: choices.some(({ sets }) => mine(choice, sets)),
        size: choices.length,
        lines: [
          // One answer for all outfits of a mod that have the same versions.
          ...together(choices)
            .filter(({ of }) => of.length > 1)
            .map(({ mod, versions, of }, _, all): Line => {
              const now = new Set(of.map(({ sets }) => sets.indexOf(mine(choice, sets)!)))
              const [at] = now.size === 1 ? now : [MIXED]
              const those = versions.map(version).join(' or ')
              // Another part of the same mod can have other versions.
              const alone = all.filter((one) => one.mod === mod).length === 1
              const name = !mod ? those : alone ? mod : `${mod}: ${those}`
              return {
                key: name + versions.join(),
                of: of[0]!.mesh,
                name,
                more: `${count(of.length, 'outfit')}. One choice for all of them`,
                aside: (
                  <Select
                    label={`Versions of ${name}`}
                    value={String(at)}
                    disabled={building}
                    all={[
                      ['-1', 'Automatic'],
                      ...versions.map((one, i): [string, string] => [String(i), version(one)]),
                      ...(at === MIXED
                        ? [[String(MIXED), 'Not the same for all'] as [string, string]]
                        : []),
                    ]}
                    set={(to) => {
                      const old = new Set(of.flatMap(({ sets }) => sets))
                      const others = (choice.sets ?? []).filter((one) => !old.has(one))
                      if (+to === MIXED) return
                      const sets = +to < 0 ? [] : of.map(({ sets }) => sets[+to]!)
                      choose({ ...choice, sets: [...others, ...sets] })
                    }}
                  />
                ),
              }
            }),
          // Where nothing told which one is right, somebody should look first.
          ...[...choices]
            .sort((a, b) => +!!a.automatic.why - +!!b.automatic.why)
            .map(({ mesh, chosen, automatic, sets, versions, from }): Line => {
              // The line has the name already, so a version only needs what is different.
              const short = (set: string) => {
                const text = versions?.[sets.indexOf(set)]
                return text === undefined ? set : version(text)
              }
              const several = new Set(sets.map((set) => from[set])).size > 1
              return {
                key: mesh,
                of: mesh,
                name: chosen,
                more: mine(choice, sets)
                  ? 'Your own choice'
                  : (automatic.why ??
                    `Atrium takes: ${short(automatic.name)}. ${sets.length > 2 ? 'All of them' : 'Both'} fit`),
                aside: (
                  <Select
                    label={`Version of ${chosen}`}
                    value={mine(choice, sets) ?? ''}
                    disabled={building}
                    all={[
                      ['', `Automatic: ${short(automatic.name)}`],
                      ...sets.map((set): [string, string] => [
                        set,
                        short(set) + (several && from[set] ? ` (${from[set]})` : ''),
                      ]),
                    ]}
                    set={(set) => {
                      const others = (choice.sets ?? []).filter((one) => !sets.includes(one))
                      choose({ ...choice, sets: set ? [...others, set] : others })
                    }}
                  />
                ),
              }
            }),
        ],
      },
      {
        title: 'Not built',
        icon: 'cross',
        about: 'Everything else is in the game all the same.',
        warns: true,
        parts: causes,
        lines: [
          ...plan.unknownBodies.map((name) => ({ name, more: 'Atrium does not know this body.' })),
          ...failed
            .filter(({ set }) => !causes.some(({ sets }) => sets.includes(set)))
            .map(({ set, why }) => ({ name: set, more: why ?? NO_REASON })),
          ...plan.twice.map((name) => ({ name, more: 'Another outfit has the same name.' })),
          ...plan.unreadable.map((name) => ({ name, more: 'Its file is damaged.' })),
        ],
      },
      {
        title: 'For another body',
        icon: 'people',
        about:
          'These mods have no version for your body, so there can be gaps at the neck, hands or feet. Look on their pages for one, or leave them as they are.',
        lines: byMod(
          plan,
          plan.without.map(({ mesh }) => mesh),
        ),
      },
      {
        title: 'Keep their shape',
        icon: 'pin',
        about:
          'These mods have no files for BodySlide. Their clothes fit, but do not follow the shape.',
        lines: byMod(plan, plan.noFiles ?? []),
      },
      {
        title: 'Look at them',
        icon: 'note',
        about: 'These were built, but look at them in the game once.',
        // The program does not name what is left out, but it stays where it was.
        lines: [
          ...plan.guessed.filter(({ mesh }) => !mesh || !here.some(isOne(mesh))),
          ...here.filter(({ why }) => why),
        ]
          .filter(({ mesh }) => !mesh || !isGone({ mesh }) || here.some(isOne(mesh)))
          .sort((a, b) => a.set.localeCompare(b.set))
          .map(({ set, why = '', mesh }) => ({
            ...{ key: mesh ? mesh + why : undefined, of: mesh, name: set, more: why },
            aside:
              mesh && (!BODY.test(mesh) || isGone({ mesh }))
                ? leave({ set, mesh, mod: null, why })
                : undefined,
          })),
      },
    ] as List[]
  )
    .map((list) => ({
      ...list,
      size: list.size ?? list.lines.length + (list.parts ?? []).flatMap(({ sets }) => sets).length,
    }))
    // The one that is open stays, also after the last thing of it.
    .filter(({ size, title }) => size || title === at)
  const list = lists.find(({ title }) => title === at)
  const go = (to: string) => {
    setWanted('')
    setHere([])
    setAt(to)
  }
  // What has to be chosen comes first.
  const who = people.find(({ name }) => name === at) ?? people.find(({ open }) => open) ?? people[0]
  /** There are no clothes for this body, for women or for men. */
  const isBare =
    who?.build?.sets === 1 &&
    pieces.some(({ set, mesh }) => BODY.test(mesh) && set.includes(who.build!.body))
  /** Nothing was ever built in this profile. */
  const isFirst = !plan.saved && !plan.noFiles
  /** What the user says of one body, or that Atrium chooses. */
  const setPreset = (body: string, preset?: string) => {
    const { [body]: _, ...others } = choice.presets
    choose({ ...choice, presets: preset ? { ...others, [body]: preset } : others })
  }
  const first = (value: string, auto: { name: string; why: string | null }): Tile => ({
    value,
    name: 'Automatic',
    about: auto.name + (auto.why ? `. ${auto.why}` : ''),
  })
  return (
    <Bench
      {...frame}
      rail={
        <div className="scroll">
          {people.map(({ name, body, open, mine, auto, build }) => (
            <RailLine
              key={name}
              name={name}
              icon={SIGNS[name] ?? 'person'}
              here={!list && who?.name === name}
              own={(!!auto && !!mine) || (!!build?.automatic && !!own(build))}
              worst={open ? { icon: 'warning', name: 'Choose first', color: 'warning' } : undefined}
              end={body === name ? undefined : body}
              go={() => go(name)}
            />
          ))}
          {lists.length > 0 && (
            <div className={people.length ? 'cats' : undefined}>
              {lists.map(({ title, icon, own, warns, size }) => (
                <RailLine
                  key={title}
                  name={title}
                  icon={icon}
                  here={list?.title === title}
                  own={own}
                  worst={
                    warns ? { icon: 'warning', name: 'Look at this', color: 'warning' } : undefined
                  }
                  end={size.toLocaleString('en-US')}
                  go={() => go(title)}
                />
              ))}
            </div>
          )}
        </div>
      }
      head={
        <>
          <h2 className="t-strong">{list?.title ?? who?.name ?? 'No body'}</h2>
          {list && (list.size > FEW || wanted) && (
            <Find text="Find clothes" value={wanted} set={setWanted} />
          )}
        </>
      }
    >
      <section className="at-pane" key={list?.title ?? who?.name}>
        {list ? (
          <>
            <p className="t-body">{list.about}</p>
            {list.parts?.map(({ why, fix, sets }) => (
              <Part key={why} title={why} about={fix}>
                <Lines label={why} wanted={wanted} all={sets.map((name) => ({ name }))} />
              </Part>
            ))}
            <Lines
              label={list.title}
              wanted={wanted}
              all={list.lines}
              every={list.every}
              pictures={pictures}
              partOf={(mesh) => parts.get(mesh.toLowerCase())}
            />
            {!list.lines.length && !list.parts?.length && (
              <p className="t-body muted">There is nothing here any more.</p>
            )}
          </>
        ) : who ? (
          <>
            {who.build && (
              <Part
                title={count(who.build.sets, 'outfit')}
                about={[
                  isBare
                    ? `Only the body itself. None of your mods has clothes for ${who.build.body}.`
                    : `Atrium builds clothes and armour again, so that they fit the body ${who.build.body}${who.shapes[0] === PLAIN ? '' : ' and the shape below'}.`,
                  building
                    ? ''
                    : isFirst && who.build.changed === who.build.sets
                      ? `${who.build.sets === 1 ? 'It is' : 'They are'} not built yet.`
                      : who.build.changed
                        ? `${who.build.changed.toLocaleString('en-US')} ${who.build.changed === 1 ? 'is' : 'are'} new or changed since the last build.`
                        : needed
                          ? 'Something changed since the last build.'
                          : 'All of them are up to date.',
                ]
                  .join(' ')
                  .trim()}
              />
            )}
            {(who.bodies.length > 1 || !who.body) && (
              <Part title="Body">
                <Tiles
                  label={`Body of ${who.name.toLowerCase()}`}
                  all={[
                    ...(who.auto ? [first(AUTOMATIC, who.auto)] : []),
                    ...who.bodies.map((body) => ({
                      value: body,
                      name: body,
                    })),
                  ]}
                  chosen={(body) => body === (who.auto ? (who.mine ?? AUTOMATIC) : who.body)}
                  disabled={building}
                  press={(body) => {
                    setAt(who.name)
                    const others = choice.bodies.filter((b) => !who.bodies.includes(b))
                    choose({
                      ...choice,
                      bodies: body === AUTOMATIC ? others : [...others, body],
                    })
                  }}
                />
              </Part>
            )}
            {who.body && plan.withoutGame?.includes(who.body) && (
              <Part
                title="Skyrim’s own clothes"
                about={`Nearly everybody wears them, but no mod has files that fit them to ${who.body}, so they keep their old shape. Most bodies have such files in their installer, or as another mod with “vanilla outfits” in its name.`}
              />
            )}
            {who.body && who.shapes[0] === PLAIN && (
              <Part
                title="Shape"
                about={
                  plan.guessed.some(({ set }) => set === who.body)
                    ? 'No mod has a shape for this body, so it stays as it was made. A preset from Nexus Mods can change it.'
                    : 'Each person has their own shape in the game, by NPC looks or a mod such as OBody NG. These outfits follow it.' +
                      (choice.presets[who.body]
                        ? ` Your choice, ${choice.presets[who.body]}, does not count meanwhile.`
                        : '')
                }
              />
            )}
            {who.body && who.shapes[0] !== PLAIN && (
              <Choices
                key={who.body}
                title="Shape"
                about={
                  who.shapes.length
                    ? undefined
                    : 'Choose the other body too, then its shapes are here.'
                }
                label={`Shape for ${who.body}`}
                find="Find a shape"
                all={[
                  ...(who.build?.automatic
                    ? [
                        {
                          ...first(AUTOMATIC, who.build.automatic),
                          picture: isSized(who.build) && <Sign icon="suggested" />,
                        },
                      ]
                    : []),
                  ...who.shapes.map((name) => ({
                    value: name,
                    name,
                    picture: isSized(who.build) && (
                      <Figure size={who.build!.sizes![name]} woman={who.name === SEXES[0]} />
                    ),
                    about:
                      [
                        ...(who.build?.sizes?.[name] === undefined
                          ? []
                          : [sized(who.build.sizes[name], 'the body itself')]),
                        ...(who.build?.from?.[name] ? [`From ${who.build.from[name]}`] : []),
                      ].join('. ') || undefined,
                    words: who.build?.from?.[name],
                  })),
                ]}
                chosen={(name) =>
                  who.build?.automatic
                    ? name === (own(who.build) ?? AUTOMATIC)
                    : name === who.build?.preset
                }
                disabled={building}
                press={(preset) => {
                  setAt(who.name)
                  setPreset(who.body!, preset === AUTOMATIC ? undefined : preset)
                }}
              />
            )}
          </>
        ) : (
          <p className="t-body muted">
            {plan.unknownBodies.length
              ? `Atrium does not know the body ${plan.unknownBodies[0]}. `
              : 'No mod with a body is on. '}
            Install one, such as CBBE 3BA for women or HIMBO for men, then deploy.
          </p>
        )}
      </section>
    </Bench>
  )
}
const SEXES = ['Women', 'Men']
const SIGNS: Record<string, IconName> = { Women: 'woman', Men: 'figure' }
/** Until there is a picture, or if there is none. */
const PARTS: Record<NonNullable<Piece['part']>, IconName> = {
  ...{ body: 'outfits', boots: 'boots', gloves: 'gloves', helmet: 'helmet', cloak: 'cloak' },
}
/** Without their sizes, the figures of all shapes would be the same. */
const isSized = (build?: Plan['builds'][number]) => !!Object.keys(build?.sizes ?? {}).length
/** No body and no preset has this name. */
const AUTOMATIC = ''
/** Outfits with the same versions that do not all have the same one. */
const MIXED = -2
const MOVES = 'Moving cloth'
/** What stands in the names of outfits for their versions, such as "" and "(HDT)". */
function version(text: string) {
  const name = text
    .split(/[\s()]+/)
    .filter(Boolean)
    .join(' ')
  const moves = /hdt|smp|physics/i.test(name) && !/\bnon?\b|without|no(hdt|smp|physics)/i.test(name)
  return !name ? 'Plain' : moves ? `${MOVES} (${name})` : name
}
/** Which of these outfits for the same mesh the user chose. */
const mine = ({ sets = [] }: Choice, all: string[]) => all.find((set) => sets.includes(set))

const ALL = 'All outfits'
const LEFT = 'Left out'
type Piece = NonNullable<Plan['pieces']>[number]
/** The body and its hands and feet. */
const BODY = /[\\/]character assets[\\/]/i

type Line = {
  name: string
  more?: string
  aside?: ReactNode
  key?: string
  piece?: Piece
  /** The mesh for its picture. */
  of?: string
}
type List = {
  title: string
  icon: IconName
  about: string
  own?: boolean
  warns?: boolean
  size?: number
  every?: (found: Line[]) => ReactNode
  parts?: NonNullable<Plan['causes']>
  lines: Line[]
}
/** A long list, with only those that are searched for. */
function Lines({
  label,
  all,
  wanted,
  every,
  pictures,
  partOf,
}: {
  label: string
  all: Line[]
  wanted: string
  /** A button for all that were searched for, such as those of one mod. */
  every?: (found: Line[]) => ReactNode
  pictures?: Pictures
  partOf?: (mesh: string) => Piece['part']
}) {
  const text = wanted.trim().toLowerCase()
  const found = all.filter(({ name, more }) =>
    `${name}\n${more ?? ''}`.toLowerCase().includes(text),
  )
  if (!all.length) return null
  if (!found.length) return <p className="t-small muted">Nothing here has this name.</p>
  return (
    <>
      {text && every?.(found)}
      <ul className="at-facts results" aria-label={label}>
        {found.slice(0, MOST).map(({ name, more, aside, key, of }, i) => (
          <li key={key ?? i}>
            {pictures && of && (
              // Never the body itself, only what is worn.
              <Picture
                of={BODY.test(of) ? undefined : of}
                name={name}
                icon={PARTS[partOf?.(of) ?? 'body']}
                pictures={pictures}
              />
            )}
            <span className="t-body">{name}</span>
            {more !== undefined && <span className="t-small muted">{more}</span>}
            {aside}
          </li>
        ))}
      </ul>
      {found.length > MOST && (
        <p className="t-small muted">
          And {(found.length - MOST).toLocaleString('en-US')} more. Search for a name to see them.
        </p>
      )}
    </>
  )
}
/** The program calls it that if nothing else can be chosen. */
const PLAIN = 'Plain body'
