import { useEffect, useState, type ReactNode } from 'react'
import type { Choice, Outfits as Plan } from '../outfits'
import { Bench, Choices, FEW, Find, Part, Select, Tiles, type Tile } from './Bench'
import type { IconName } from '../icons'
import { Figure, nameOf, Picture, Sign, type Pictures, usePictures } from './Garments'
import { hint } from './Hint'
import { RailLine } from './Rail'
import { Turned } from './Turned'
import { together, type OutfitShelf } from './builds'
import type { Wardrobe } from './dress'
import { count, fileName, sized } from './words'

const capital = (text: string) => text.charAt(0).toUpperCase() + text.slice(1)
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
          name: capital(nameOf(fileName(mesh).replace(/(_[01])?(\.nif)?$/i, ''))),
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
  percent,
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
  /** How far a deploy is, in percent. */
  percent?: number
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
  const [here, setHere] = useState<Piece[]>([])
  const { builds = [], failed = [], needed } = plan ?? {}
  const changed = builds.reduce((sum, build) => sum + build.changed, 0)
  const total = builds.reduce((sum, { sets }) => sum + sets, 0)
  const good = total - failed.length
  /** Without BodySlide, there is no use in the button. */
  const lacks = plan && !plan.bodySlide && (needed || failed.length > 0)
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
  ) : percent !== undefined ? (
    'Putting it into the game'
  ) : !plan ? (
    (error?.message ?? 'Looking at the outfits')
  ) : looking ? (
    'Looking at the outfits'
  ) : lacks ? (
    'BodySlide is missing. Install the mod “BodySlide and Outfit Studio”, then deploy.'
  ) : needed ? (
    (off ??
    (changed
      ? `${changed === total ? '' : `${changed.toLocaleString('en-US')} of `}${count(total, 'outfit')} ${changed === 1 ? 'has' : 'have'} to be built.`
      : total
        ? 'Something changed since the last build.'
        : 'The outfits of the last build are not needed any more.'))
  ) : total ? (
    [
      good > 0 && `${count(good, 'outfit')} ${good === 1 ? 'is' : 'are'} up to date.`,
      failed.length > 0 &&
        `${good > 0 ? failed.length.toLocaleString('en-US') : count(failed.length, 'outfit')} could not be built.`,
    ]
      .filter(Boolean)
      .join(' ')
  ) : (
    'There is nothing to build.'
  )
  const more = (
    <button className="at-btn t-strong primary" onClick={browse}>
      Browse mods
    </button>
  )
  const buttons = deploy ? (
    <button className="at-btn t-strong primary" disabled={!!off} onClick={deploy}>
      Deploy
    </button>
  ) : building ? (
    <button className="at-btn t-strong" onClick={stop}>
      Stop
    </button>
  ) : error?.code === 'NO_SETS' ? (
    more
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
  ) : lacks || (!needed && !builds.length && !plan.installed.flat().length) ? (
    more
  ) : (
    <>
      {undo && (
        <button className="at-btn t-strong" onClick={undo}>
          Undo changes
        </button>
      )}
      {(needed || failed.length > 0) && (
        <button
          className={'at-btn t-strong' + (needed ? ' primary' : '')}
          disabled={!!off || looking}
          {...hint(off)}
          onClick={build}
        >
          {!needed
            ? `Try ${failed.length === 1 ? 'it' : 'them'} again`
            : changed
              ? `Build ${count(changed, 'outfit')}`
              : total
                ? 'Build outfits'
                : 'Remove them'}
        </button>
      )}
    </>
  )
  const note = (
    <>
      {children}
      <Turned pictures={pictures} />
    </>
  )
  const works = building
    ? !far?.done || (far.done / far.total) * 100
    : (percent ?? (plan ? looking : !error && !deploy))
  const frame = { title: 'Outfit builder', state, works, note, buttons, close }
  if (!plan) return <Bench {...frame} />

  const people = plan.installed.flatMap((bodies, i) => {
    const build = builds.find(({ body }) => bodies.includes(body))
    const mine = bodies.find((body) => choice.bodies.includes(body))
    const auto = plan.automatic[i]
    const body = build?.body ?? mine ?? auto?.name ?? bodies[0]
    return body ? { name: SEXES[i]!, man: i > 0, bodies, body, mine, auto, build } : []
  })
  // Some bodies are no choice, since they stand beside the other ones.
  for (const build of builds.filter((one) => !people.some(({ body }) => body === one.body))) {
    const { body } = build
    const man = body.endsWith('(men)')
    people.push({ name: body, man, bodies: [body], body, mine: undefined, auto: null, build })
  }
  /** The shape that the user chose, if it is still one. */
  const own = (build?: Plan['builds'][number]) =>
    build?.presets.find((name) => name === choice.presets[build.body])
  const { causes, choices } = plan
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
  const leave = (one: Piece) => {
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
  const { pieces } = plan
  // Until the program has looked again, they are still where they were.
  const left: Piece[] = plan.left
    .filter(({ mesh }) => !pieces.some(isOne(mesh)))
    .map(({ sets, ...one }) => ({ ...one, set: sets[0] ?? one.mesh }))
  const worn = [pieces, choices, plan.guessed, plan.without, plan.left]
  const parts = new Map(
    worn.flatMap((all) => all.map(({ mesh, part }) => [mesh?.toLowerCase(), part] as const)),
  )
  /** With those that were there when the page was opened. */
  const linesOf = (out: boolean) =>
    [...(pieces as Piece[]), ...left]
      .filter((one) => isGone(one) === out && !here.some(isOne(one.mesh)))
      .concat(here.map((one) => ({ ...one, mod: pieces.find(isOne(one.mesh))?.mod ?? one.mod })))
      .sort((a, b) => a.set.localeCompare(b.set))
      .map((one): Line => {
        const isBody = BODY.test(one.mesh)
        const mod = one.mod ?? plan.mods[one.mesh]
        const bare = one.bare && isGone(one) && 'Invisible in the game until you bring it back'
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
          'These come in several versions, and Atrium takes one. Choose another one if it looks wrong in the game.' +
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
        about: `Something is wrong with these.${total ? ' All the others can be built.' : ''}`,
        warns: true,
        parts: causes,
        lines: [
          ...plan.unknownBodies.map((name) => ({ name, more: 'Atrium does not know this body.' })),
          ...plan.twice.map((name) => ({
            name,
            more: 'Another outfit has the same name, and BodySlide only takes one.',
          })),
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
          'These mods have no files for BodySlide. Their clothes stay as they are, whatever shape you choose.',
        lines: byMod(plan, plan.noFiles ?? []),
      },
      {
        title: 'Look at them',
        icon: 'note',
        about: 'Atrium is not sure about these. Look at them in the game once.',
        // The program does not name what is left out, but it stays where it was.
        lines: [
          ...plan.guessed.filter(({ mesh }) => !mesh || !here.some(isOne(mesh))),
          ...here.filter(({ why }) => why),
        ]
          .filter(({ mesh }) => !mesh || !isGone({ mesh }) || here.some(isOne(mesh)))
          .sort((a, b) => a.set.localeCompare(b.set))
          .map(({ set, why = '', mesh }) => ({
            ...{ key: mesh ? mesh + why : undefined, of: mesh ?? undefined },
            ...{ name: set, more: capital(why) },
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
  const who = people.find(({ name }) => name === at) ?? people[0]
  const now = who?.build
  const shapes = [...new Set(now?.presets)]
  const ofBody = pieces.filter(({ body }) => body === who?.body)
  /** There are no clothes for this body. */
  const isBare = ofBody.length > 0 && ofBody.every(({ mesh }) => BODY.test(mesh))
  const names = new Set(failed.map(({ set }) => set))
  const lost = ofBody.filter(({ set }) => names.has(set)).length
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
          {people.map(({ name, man, body, mine, auto, build }) => (
            <RailLine
              key={name}
              name={name}
              icon={man ? 'figure' : 'woman'}
              here={!list && who?.name === name}
              own={(!!auto && !!mine) || !!own(build)}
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
            {now && (
              <Part
                title={isBare ? 'Only the body itself' : count(now.sets, 'outfit')}
                about={[
                  isBare
                    ? plan.left.length
                      ? `Atrium builds nothing else for ${who.body}.`
                      : `None of your mods has clothes for ${who.body}.`
                    : `Atrium makes clothes and armour fit the body ${who.body}${shapes[0] === PLAIN ? '' : ' and the shape below'}.`,
                  // It stands beside the other one, and most people do not have it.
                  who.name === who.body && 'Only the people of its own races have this body.',
                  // The line below says the rest, which can be about another body.
                  building || (needed && !changed)
                    ? ''
                    : now.changed
                      ? `${now.changed < now.sets ? now.changed.toLocaleString('en-US') : now.sets === 1 ? 'It' : 'They'} ${now.changed === 1 ? 'has' : 'have'} to be built.`
                      : lost === now.sets
                        ? `${lost === 1 ? 'It could not' : 'None of them could'} be built.`
                        : lost
                          ? `${lost.toLocaleString('en-US')} could not be built. All others are up to date.`
                          : now.sets === 1
                            ? 'It is up to date.'
                            : 'All of them are up to date.',
                ]
                  .filter(Boolean)
                  .join(' ')}
              />
            )}
            {!now && (
              <Part title="Nothing to build" about={`You left out everything for ${who.body}.`} />
            )}
            {who.bodies.length > 1 && (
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
                  chosen={(body) => body === (who.mine ?? AUTOMATIC)}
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
            {plan.withoutGame.includes(who.body) && (
              <Part
                title="Skyrim’s own clothes"
                about={`Nearly everybody wears them, but no mod has files that fit them to ${who.body}, so they keep their old shape. Most bodies have such files in their installer, or as another mod with “vanilla outfits” in its name.`}
              />
            )}
            {shapes[0] === PLAIN && (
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
            {now && shapes[0] !== PLAIN && (
              <Choices
                key={who.body}
                title="Shape"
                label={`Shape for ${who.body}`}
                find="Find a shape"
                all={[
                  {
                    ...first(AUTOMATIC, now.automatic),
                    picture: isSized(now) && <Sign icon="suggested" />,
                  },
                  ...shapes.map((name) => ({
                    value: name,
                    name,
                    picture: isSized(now) && <Figure size={now.sizes[name]} woman={!who.man} />,
                    about:
                      [
                        now.sizes[name] !== undefined && sized(now.sizes[name], 'the body itself'),
                        now.from[name] && `From ${now.from[name]}`,
                      ]
                        .filter(Boolean)
                        .join('. ') || undefined,
                    words: now.from[name],
                  })),
                ]}
                chosen={(name) => name === (own(now) ?? AUTOMATIC)}
                disabled={building}
                press={(preset) => {
                  setAt(who.name)
                  setPreset(who.body, preset === AUTOMATIC ? undefined : preset)
                }}
              />
            )}
          </>
        ) : (
          <p className="t-body muted">
            {plan.unknownBodies.length
              ? `Atrium does not know the body ${plan.unknownBodies[0]}. Install another one`
              : plan.left.some(({ mesh }) => BODY.test(mesh))
                ? 'You left out the body itself. Bring it back, or install another one'
                : 'No mod with a body is on. Install one'}
            , such as CBBE 3BA for women or HIMBO for men, then deploy.
          </p>
        )}
      </section>
    </Bench>
  )
}
const SEXES = ['Women', 'Men']
/** Until there is a picture, or if there is none. */
const PARTS: Record<NonNullable<Piece['part']>, IconName> = {
  ...{ body: 'outfits', boots: 'boots', gloves: 'gloves', helmet: 'helmet', cloak: 'cloak' },
}
/** Without their sizes, the figures of all shapes would be the same. */
const isSized = ({ sizes }: Plan['builds'][number]) => !!Object.keys(sizes).length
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
/** One that is built, or that is left out. */
type Piece = Omit<Plan['left'][number], 'sets' | 'bare'> & {
  set: string
  bare?: boolean
  why?: string
}
/** The body and its hands and feet. Those of UBE have a folder of their own. */
const BODY = /[\\/](character assets|!ube[\\/]body)[\\/]/i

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
  parts?: Plan['causes']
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
                icon={BODY.test(of) ? 'person' : PARTS[partOf?.(of) ?? 'body']}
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
