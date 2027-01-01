import { useEffect, useState, type MouseEvent, type ReactNode } from 'react'
import type { Choice, Outfits as Plan, Why, Worn } from '../outfits'
import { Bench, Choices, FEW, Find, Part, Tiles, type Tile } from './Bench'
import { Arrow, type IconName } from '../icons'
import { seen as drawn, turnable } from './dummy'
import { Figure, nameOf, Picture, Sign, turnOf, type Pictures, usePictures } from './Garments'
import { hint } from './Hint'
import { RailLine } from './Rail'
import { Turned } from './Turned'
import { together, type OutfitShelf } from './builds'
import type { Wardrobe } from './dress'
import { bytes } from './format'
import { count, fileName, moment, sized } from './words'

const capital = (text: string) => text.charAt(0).toUpperCase() + text.slice(1)
/** How many lines a list has at once. */
const MOST = 100
function grouped<T>(all: T[], of: (one: T) => string) {
  const groups = new Map<string, T[]>()
  for (const one of all) {
    const own = groups.get(of(one))
    if (own) own.push(one)
    else groups.set(of(one), [one])
  }
  return groups
}
/** The second press of a double click would hit what came into the place of the button. */
const once = (act: () => void) => (e: MouseEvent) => void (e.detail < 2 && act())
/** Outfit 2 comes before Outfit 10. */
const order = new Intl.Collator('en', { numeric: true, sensitivity: 'base' })
/** What a file is called that only says which kind of clothes it has. Its folder says more. */
const VAGUE =
  /^(cuirass|torso|outfit|body|gloves|gauntlets|boots|shoes|robes?|dress|armou?r|clothes)/i
const KINDS = /^(meshes|actors|character|body|armou?r|clothes|(fe)?male|[fm])$/i
/** The last folder that has a name of its own. */
const folderOf = (mesh: string) =>
  mesh
    .split(/[\\/]/)
    .slice(0, -1)
    .filter((one) => !KINDS.test(one))
    .at(-1)
/** A name for a mesh without files for BodySlide, from the one of its file. */
const titled = (mesh: string) => {
  const name = fileName(mesh).replace(/(_[01])?(\.nif)?$/i, '')
  const all = [VAGUE.test(name) && folderOf(mesh), name]
  return all
    .map((one) => one && capital(nameOf(one)))
    .filter(Boolean)
    .join(' ')
}
/** An outfit that Atrium fitted without files for BodySlide has its path for a name. */
const shown = (set: string) => (set.includes('\\') ? titled(set) : set)
/** Whose body it is, from its folder. */
const personOf = (mesh: string) => titled(folderOf(mesh) ?? mesh)
/** Pieces of the same mod in one line. Those of no mod have the name of their file, and its folder. */
function byMod({ mods }: Plan, meshes: string[]): Line[] {
  const lines = [...grouped(meshes, (mesh) => mods[mesh] ?? '')].sort(([a], [b]) =>
    order.compare(a, b),
  )
  return lines.flatMap(([mod, own]): Line[] =>
    mod
      ? [{ name: mod, more: count(own.length, 'piece'), of: own[0] }]
      : own.map((mesh) => ({
          of: mesh,
          name: titled(mesh),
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
  update,
  browse,
  resolve,
  looks,
  clothes,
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
  /** The same, if the profile has changed since the last time. */
  update?: () => void
  /** Opens Browse, where whoever has no body for the outfits finds one. */
  browse: () => void
  /** Opens Conflicts, where another mod can win over the outfits. */
  resolve: () => void
  /** Opens NPC looks, if it is there. It gives people shapes of their own. */
  looks?: () => void
  /** Opens NPC clothing at the clothes with this name, if it is there. */
  clothes?: (name: string) => void
  close: () => void
  /** What Atrium says or asks meanwhile. */
  children: ReactNode
}) {
  const { plan, looking, error, building, at: far, choice, choose, clear, undo } = outfits
  const { again, build, restore, restoring, finishing, stop } = outfits
  /** What to show of an outfit: its mesh, or if there is none yet, what the build starts from. */
  const thingOf = ({ mesh, set, shape }: Plan['pieces'][number]) =>
    shape ? `${mesh} ${set}>${shape}` : mesh
  const pictures = usePictures(
    wardrobe.pictures,
    building || wardrobe.busy || !!deploy,
    (thing, woman) => {
      const unbuilt = plan?.pieces.find((one) => one.shape && thingOf(one) === thing)
      return unbuilt ? outfits.model(unbuilt.mesh) : wardrobe.model(thing, woman)
    },
  )
  /** Shapes on the body, which can be turned around like clothes. */
  const figures = usePictures(
    async (shapes) => {
      const shown = await outfits.figures(
        shapes.map((shape) => named(shape)),
        false,
      )
      const all = await Promise.all(shown.map(drawn))
      return all.map((women) => ({ women, men: null, why: null }))
    },
    looking,
    async (shape, _, weight) =>
      turnable((await outfits.figures([named(shape, weight)], true))[0]) ?? {
        why: 'is not there any more',
      },
  )
  // BodySlide can run meanwhile or before, where people make presets.
  useEffect(() => {
    again()
    addEventListener('focus', again)
    return () => removeEventListener('focus', again)
  }, [again])
  const [at, setAt] = useState<string>()
  const [wanted, setWanted] = useState('')
  const { names: askNames } = outfits
  const [called, setCalled] = useState<Record<string, Worn>>({})
  /** The list of all outfits is by their types, and not by their mods. */
  const [byType, setByType] = useState(false)
  useEffect(() => {
    if (at !== ALL) return
    let isHere = true
    // They only help to find an outfit, so nothing is said if they cannot be read.
    askNames().then(
      (all) => isHere && setCalled(all),
      () => {},
    )
    return () => {
      isHere = false
    }
  }, [at, askNames])
  /** What was enabled or disabled on this page. It stays in its place, to take it back. */
  const [here, setHere] = useState<Piece[]>([])
  const { builds = [], failed = [], needed } = plan ?? {}
  const changed = builds.reduce((sum, build) => sum + build.changed, 0)
  const total = builds.reduce((sum, { sets }) => sum + sets, 0)
  const good = total - failed.length
  /** Nothing else has to be done, but the game does not have the newest changes. */
  const waits =
    !!update &&
    !(needed || building || looking || percent !== undefined) &&
    (!!plan || error?.code === 'NO_SETS')
  const later = waits ? ' Your latest changes are not deployed yet.' : ''
  const state = deploy ? (
    (off ?? `Deploy ${name} to build its outfits.`)
  ) : restoring ? (
    'Restoring the previous build. You can close this window.'
  ) : finishing ? (
    'Finishing up. You can close this window.'
  ) : building ? (
    // A screen reader would say each number.
    <>
      {`Building ${changed ? count(changed, 'outfit') : 'outfits'}${plan?.bodySlide ? ' with BodySlide' : ''}. `}
      {!!far?.done && (
        <span aria-hidden="true">
          {`${far.done.toLocaleString('en-US')} done${far.left ? `, ${far.left}` : ''}. `}
        </span>
      )}
      You can close this window.
    </>
  ) : percent !== undefined ? (
    'Deploying'
  ) : !plan ? (
    ((error && error.message + later) ?? 'Checking outfits')
  ) : looking ? (
    'Checking outfits'
  ) : needed ? (
    (off ??
    (changed
      ? `${changed === total ? '' : `${changed.toLocaleString('en-US')} of `}${count(total, 'outfit')} to build${reasons(plan.pieces)}.`
      : total
        ? 'The last build is out of date.'
        : 'The last build left outfits that are no longer needed.'))
  ) : total ? (
    [
      good > 0 && `${count(good, 'outfit')} up to date`,
      failed.length > 0 &&
        `${good > 0 ? failed.length.toLocaleString('en-US') : count(failed.length, 'outfit')} failed`,
    ]
      .filter(Boolean)
      .join(', ') +
    '.' +
    later
  ) : (
    'Nothing to build.' + later
  )
  const put = (
    <button
      className="at-btn t-strong primary"
      disabled={!!off}
      {...hint(off)}
      onClick={deploy ?? update}
    >
      Deploy
    </button>
  )
  const more = waits ? (
    put
  ) : (
    <button className="at-btn t-strong primary" onClick={browse}>
      Browse mods
    </button>
  )
  const buttons = deploy ? (
    put
  ) : building ? (
    // Half of an old build is no use to anybody.
    !restoring &&
    !finishing && (
      <button className="at-btn t-strong" onClick={once(stop)}>
        Stop
      </button>
    )
  ) : error?.code === 'NO_SETS' ? (
    more
  ) : !plan ? (
    error && (
      <>
        {/* What was chosen can be what the program fails with. */}
        {clear && (
          <button className="at-btn t-strong" onClick={clear}>
            Reset choices
          </button>
        )}
        <button className="at-btn t-strong primary" onClick={again}>
          Try again
        </button>
      </>
    )
  ) : !needed && !builds.length && !plan.installed.flat().length ? (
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
          onClick={once(build)}
        >
          {!needed
            ? 'Retry failed'
            : changed
              ? `Build ${count(changed, 'outfit')}`
              : total
                ? 'Build outfits'
                : 'Remove old outfits'}
        </button>
      )}
      {waits && put}
    </>
  )
  const note = (
    <>
      {children}
      <Turned
        pictures={pictures}
        next={(of) =>
          plan?.pieces.some(({ mesh, why }) => why && mesh === of)
            ? () => outfits.model(of)
            : undefined
        }
      />
      <Turned pictures={figures} isShape />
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
  const enable = (those: Piece[], on: boolean) => {
    const isOf = (mesh: string) => those.some(isOne(mesh))
    const others = (choice.leave ?? []).filter((mesh) => !isOf(mesh))
    // The page with all of them always keeps them in their place.
    if (at !== ALL) setHere([...here.filter(({ mesh }) => !isOf(mesh)), ...those])
    choose({ ...choice, leave: on ? others : [...others, ...those.map(({ mesh }) => mesh)] })
  }
  const toggle = (name: string, those: Piece[]) => (
    <Toggle
      name={name}
      on={!those.every(isGone)}
      disabled={building}
      set={(on) => enable(those, on)}
    />
  )
  const { pieces } = plan
  const allNew = isFirst(pieces)
  const built = new Set(pieces.map(({ mesh }) => mesh.toLowerCase()))
  // Until the program has looked again, they are still where they were.
  const left: Piece[] = plan.left
    .filter(({ mesh }) => !built.has(mesh.toLowerCase()))
    .map(({ sets, ...one }) => ({ ...one, set: sets[0] ?? one.mesh }))
  const worn = [pieces, choices, plan.guessed, plan.without, plan.left]
  const parts = new Map(
    worn.flatMap((all) => all.map(({ mesh, part }) => [mesh?.toLowerCase(), part] as const)),
  )
  const things = new Map(pieces.map((one) => [one.mesh.toLowerCase(), thingOf(one)]))
  const lookOf: LookOf = (mesh) => ({
    part: parts.get(mesh.toLowerCase()),
    thing: things.get(mesh.toLowerCase()),
  })
  const wornAs = ({ mesh }: Piece) => called[mesh.toLowerCase().replace(/(_[01])?(\.nif)?$/, '')]
  const inGame = (one: Piece) => wornAs(one)?.name
  /** One without files for BodySlide only has the name of its file, so that from the game is better. */
  const nameFor = (one: Piece) => (one.set.includes('\\') && inGame(one)) || shown(one.set)
  /** Those of all mods, enabled or not. */
  const all = [...(pieces as Piece[]), ...left]
    .map((one) => ({ ...one, mod: one.mod ?? plan.mods[one.mesh] ?? null }))
    .sort((a, b) => order.compare(nameFor(a), nameFor(b)))
  /** The bodies for each name. Clothes for women and for men are often called the same. */
  const bodiesOf = new Map<string, Set<string>>()
  for (const one of all) {
    if (one.body)
      bodiesOf.set(nameFor(one), (bodiesOf.get(nameFor(one)) ?? new Set()).add(one.body))
  }
  // Without the body, no clothes fit and no skin does.
  const canChange = (one: Piece) => !one.fixed && (!BODY.test(one.mesh) || isGone(one))
  const hiddenBy = ({ mesh }: Piece) => plan.hidden?.[mesh.toLowerCase()]
  const lost = new Map(causes.flatMap(({ sets, why }) => sets.map((set) => [set, why] as const)))
  const doubts = new Map(plan.guessed.map(({ mesh, why }) => [mesh?.toLowerCase(), why]))
  const through = (plan.through ?? []).filter((one) => !isGone(one))
  const poor = through.filter(({ size }) => size > 0)
  const gaps = new Map(through.map((one) => [one.mesh.toLowerCase(), one]))
  /** What is to know about one outfit, such as if it looks wrong in the game. */
  const stateOf = (one: Piece) => {
    const key = one.mesh.toLowerCase()
    if (one.fixed) return one.fixed
    if (isGone(one)) return one.bare ? 'Invisible in the game while disabled' : ''
    if (lost.has(one.set)) return `Failed. ${lost.get(one.set)}`
    if (one.why) return allNew ? 'To build' : `To build. ${REASONS[one.why].one}`
    // The build itself is not in the game, whatever each outfit says.
    if ((needed && !changed) || !built.has(key)) return ''
    if (hiddenBy(one)) return `Overridden by ${hiddenBy(one)}`
    const from = one.via && `. Made for ${one.via}, fitted to your body`
    const fine = one.fitted ? FITTED : `Up to date${from ?? ''}`
    const gap = gaps.get(key)
    if (gap && !doubts.has(key))
      return gap.size > 0
        ? `The body may show through at the ${gap.where}`
        : `${fine}. A gap at the ${gap.where} was closed`
    return capital(doubts.get(key) ?? fine)
  }
  const lineOf = (one: Piece, mod?: string | null): Line => ({
    ...{ key: one.mesh, name: nameFor(one), of: one.mesh },
    more: [mod, BODY.test(one.mesh) && 'Body mesh', stateOf(one)].filter(Boolean).join('. '),
    aside: canChange(one) && toggle(nameFor(one), [one]),
  })
  /** The name from the game, if the other one does not have it already, and for whom it is. */
  const calledOf = (one: Piece) => {
    const [name, own] = [inGame(one), nameFor(one)]
    const isNews = name && !own.toLowerCase().includes(name.toLowerCase())
    const isShared = (bodiesOf.get(own)?.size ?? 0) > 1
    const person = isShared && people.find(({ body }) => body === one.body)
    const whom = person && (person.name === person.body ? person.name : person.name.toLowerCase())
    return [isNews && `In the game: ${name}`, whom && `For ${whom}`].filter(Boolean).join('. ')
  }
  /** "Heavy armor", or what it is if that has no type. */
  const typeOf = (one: Piece) => wornAs(one)?.kind?.[0] ?? (BODY.test(one.mesh) ? 'Body' : '')
  /** All that is known of an outfit, apart from what the line above says already. */
  const about = (one: Piece) => {
    const { kind = [], for: whom } = wornAs(one) ?? {}
    const type = kind.slice(byType ? 1 : 0).join(' · ')
    return [byType && one.mod, calledOf(one), type, whom].filter(Boolean).join('. ')
  }
  /** How many people have it on. Press it to see or change that. */
  const wornBy = (one: Piece) => {
    const is = wornAs(one)
    if (!is) return
    const text = wearers(is)
    if (!is.people || !clothes) return text
    return (
      <button
        className="at-link"
        {...hint(`Show ${is.name} in NPC clothing`)}
        onClick={() => clothes(is.name)}
      >
        {text}
      </button>
    )
  }
  const ownBodies = plan.noFiles?.filter((mesh) => OWN_BODY.test(mesh)) ?? []
  const noFiles = plan.noFiles?.filter((mesh) => !OWN_BODY.test(mesh)) ?? []
  /** Nothing can be built for these, so only a search finds them here. */
  const others = (): Piece[] =>
    [
      ...plan.without.map(({ mesh, sets, part }) => {
        const fixed = 'No version for your body, so it may show gaps'
        return { mesh, part, set: sets[0] ?? titled(mesh), fixed }
      }),
      ...ownBodies.map((mesh) => {
        return { mesh, set: personOf(mesh), fixed: 'A body of its own, so outfits may not fit it' }
      }),
      ...noFiles.map((mesh) => {
        return { mesh, set: titled(mesh), fixed: 'No BodySlide files, so it ignores your shape' }
      }),
    ].map((one) => ({ ...one, mod: plan.mods[one.mesh] ?? null }))
  /** How many outfits a search can find. */
  const known = all.length + plan.without.length + (plan.noFiles?.length ?? 0)
  /** One version of an outfit, with a picture of the mesh that BodySlide starts from. */
  const tileOf = (
    { mesh, sets, shapes }: Plan['choices'][number],
    at: number,
    value: string,
    name: string,
    about?: string,
  ): Tile => {
    const set = sets[at]!
    // What it makes has to be adult and no body, whatever its own file is called.
    const of = shapes?.[set] && `${mesh} ${set}>${shapes[set]}`
    const icon = PARTS[parts.get(mesh.toLowerCase()) ?? 'body']
    const picture = <Picture of={of} icon={icon} pictures={pictures} />
    return { value, name, about, picture, turn: turnOf(pictures, { of, name: set }) }
  }
  const opening = (now: string, tiles: Omit<Parameters<typeof Tiles>[0], 'disabled'>) => ({
    ...{ label: tiles.label, now },
    below: <Tiles large {...tiles} disabled={building} />,
  })
  const { off: without = [] } = choice
  const isOff = (set: string, part: string) =>
    without.some(([name, own]) => name === set && own === part)
  /** An outfit with the parts that can be taken off, such as a hood. */
  const partsOf = ({ set, mesh, mod, parts = {} }: Plan['pieces'][number]): Line => {
    const label = `Parts of ${set}`
    const all = Object.entries(parts)
    const gone = all.filter(([part]) => isOff(set, part)).map(([, name]) => name)
    return {
      ...{ key: mesh, of: mesh, name: set, more: mod ?? plan.mods[mesh] },
      opens: {
        label,
        now: gone.length > 1 ? `${gone.length} of ${all.length} off` : `${gone[0] ?? 'None'} off`,
        below: (
          <ul className="at-facts" aria-label={label}>
            {all.map(([part, name]) => (
              <li key={part}>
                <span className="t-body">{name}</span>
                <Toggle
                  name={`${name} of ${set}`}
                  on={!isOff(set, part)}
                  words={['On', 'Off']}
                  disabled={building}
                  set={(on) => {
                    const others = without.filter(([of, own]) => of !== set || own !== part)
                    choose({ ...choice, off: on ? others : [...others, [set, part]] })
                  }}
                />
              </li>
            ))}
          </ul>
        ),
      },
    }
  }
  const disabled = all.filter((one) => isGone(one) || here.some(isOne(one.mesh)))
  const lists = (
    [
      {
        title: ALL,
        icon: 'outfits',
        about:
          'If one looks wrong in the game, the line below its name says what Atrium knows. Disabled outfits keep the shape their mod gave them.' +
          (known > FEW
            ? ' Search finds them by their names in the game too, and by words such as boots, cooks, new or failed.'
            : ''),
        size: all.filter((one) => !isGone(one)).length,
        lines: [],
      },
      {
        title: LEFT,
        icon: 'off',
        about: 'These outfits are not built, so they keep the shape their mod gave them.',
        own: true,
        size: all.filter(isGone).length,
        lines: (at === LEFT ? disabled : []).map((one) => lineOf(one, one.mod)),
      },
      {
        title: 'Versions',
        icon: 'conflicts',
        about:
          'These outfits come in several versions. Your rules in General choose for all of them. A version you pick here overrides the rules.',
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
                more: `Applies to ${count(of.length, 'outfit')}`,
                opens: opening(
                  at === MIXED ? 'Mixed' : at! < 0 ? 'Automatic' : version(versions[at!]!),
                  {
                    label: `Versions of ${name}`,
                    all: [
                      // It can be another one for each outfit, so there is no picture of it.
                      { value: '-1', name: 'Automatic', picture: <Sign icon="suggested" /> },
                      ...versions.map((one, i) => tileOf(of[0]!, i, String(i), version(one))),
                    ],
                    chosen: (value) => value === String(at),
                    press: (to) => {
                      const old = new Set(of.flatMap(({ sets }) => sets))
                      const others = (choice.sets ?? []).filter((one) => !old.has(one))
                      const sets = +to < 0 ? [] : of.map(({ sets }) => sets[+to]!)
                      choose({ ...choice, sets: [...others, ...sets] })
                    },
                  },
                ),
              }
            }),
          // Where nothing told which one is right, somebody should look first.
          ...[...choices]
            .sort(
              (a, b) =>
                +!!a.automatic.why - +!!b.automatic.why || order.compare(a.chosen, b.chosen),
            )
            .map((one): Line => {
              const { mesh, chosen, automatic, sets, versions, from } = one
              // The line has the name already, so a version only needs what is different.
              const short = (set: string) => {
                const text = versions?.[sets.indexOf(set)]
                return text === undefined ? set : version(text)
              }
              const several = new Set(sets.map((set) => from[set])).size > 1
              const own = mine(choice, sets)
              const until = chosen.lastIndexOf(versions?.[sets.indexOf(chosen)] ?? '')
              const name = chosen.slice(0, until).replace(/[\s\-_(]+$/, '') || chosen
              return {
                key: mesh,
                of: mesh,
                name,
                more: own
                  ? 'Your choice'
                  : (automatic.why ?? 'No clear match. Check it in the game'),
                opens: opening(own ? short(own) : `Automatic: ${short(automatic.name)}`, {
                  label: `Version of ${name}`,
                  all: [
                    tileOf(
                      one,
                      sets.indexOf(automatic.name),
                      AUTOMATIC,
                      'Automatic',
                      short(automatic.name),
                    ),
                    ...sets.map((set, i) =>
                      tileOf(one, i, set, short(set), several ? from[set] : undefined),
                    ),
                  ],
                  chosen: (value) => value === (own ?? AUTOMATIC),
                  press: (set) => {
                    const others = (choice.sets ?? []).filter((one) => !sets.includes(one))
                    choose({ ...choice, sets: set ? [...others, set] : others })
                  },
                }),
              }
            }),
        ],
      },
      {
        title: 'Parts',
        icon: 'hood',
        about:
          'These outfits have parts you can take off, such as a hood or pouches. Your choices are kept for every build.',
        own: pieces.some(({ set, parts = {} }) =>
          Object.keys(parts).some((one) => isOff(set, one)),
        ),
        lines: pieces
          .filter(({ parts }) => parts)
          .sort((a, b) => order.compare(a.set, b.set))
          .map(partsOf),
      },
      {
        title: 'Failed',
        icon: 'cross',
        about: 'These outfits could not be built.',
        warns: true,
        parts: causes,
        lines: [
          ...plan.unknownBodies.map((name) => ({ name, more: 'Unsupported body' })),
          ...plan.twice.map((name) => ({
            name,
            more: 'Another outfit has the same name, and BodySlide only reads one of them',
          })),
          ...plan.unreadable.map((name) => ({
            name,
            more: 'Damaged file. Download its mod again',
          })),
        ],
      },
      {
        title: 'Overridden',
        icon: 'replace',
        about:
          'Another mod replaces these outfits in the game, so they do not have the shape you chose. To change that, let Outfits Output win in Conflicts.',
        act: (
          <button className="at-btn t-strong" onClick={resolve}>
            Open Conflicts
          </button>
        ),
        lines: all
          .filter((one) => hiddenBy(one) && built.has(one.mesh.toLowerCase()) && !isGone(one))
          .map((one) => ({
            ...{ key: one.mesh, of: one.mesh, name: shown(one.set) },
            more: `Overridden by ${hiddenBy(one)}`,
          })),
      },
      {
        title: 'Poor fit',
        icon: 'skimpy',
        about:
          'With the shape you chose, the body may show through these outfits, and Atrium could not fix it. The worst come first. Another shape or version may fit better.',
        lines: poor.map(({ set, mesh, size, where }) => ({
          ...{ key: mesh, of: mesh, name: shown(set) },
          more: [
            all.find(isOne(mesh))?.mod,
            `${size < 60 ? 'A small spot' : size < 200 ? 'An area like a hand' : 'A large area'} at the ${where}`,
          ]
            .filter(Boolean)
            .join('. '),
        })),
      },
      {
        title: 'Incompatible',
        icon: 'people',
        about:
          'These outfits have no version for your body, and Atrium cannot fit them to it, so they may show gaps at the neck, hands or feet. Check their mod pages for a version that fits.',
        lines: byMod(
          plan,
          plan.without.map(({ mesh }) => mesh),
        ),
      },
      {
        title: 'No BodySlide files',
        icon: 'pin',
        about:
          'These outfits come without BodySlide files and were not made for your body, so they ignore the shape you choose.',
        lines: byMod(plan, noFiles),
      },
      {
        title: 'Own bodies',
        icon: 'person',
        about:
          'Many followers come with a body of their own. It keeps its shape, so outfits you build may not fit them. Check their mod pages for BodySlide files or a version for your body.',
        lines: ownBodies.map((mesh) => ({
          ...{ key: mesh, of: mesh, name: personOf(mesh) },
          more: plan.mods[mesh] ?? mesh,
        })),
      },
      {
        title: 'Manual review',
        icon: 'note',
        about: 'Atrium could not verify these outfits. Check them in the game.',
        // The program does not name what is disabled, but it stays where it was.
        lines: [
          ...plan.guessed.filter(({ mesh }) => !mesh || !here.some(isOne(mesh))),
          ...here.flatMap(({ doubt, ...one }) => (doubt ? { ...one, why: doubt } : [])),
        ]
          .filter(({ mesh }) => !mesh || !isGone({ mesh }) || here.some(isOne(mesh)))
          .sort((a, b) => order.compare(a.set, b.set))
          .map(({ set, why = '', mesh }) => ({
            ...{ key: mesh ? mesh + why : undefined, of: mesh ?? undefined },
            ...{ name: set, more: capital(why) },
            aside:
              mesh && canChange({ set, mesh, mod: null })
                ? toggle(set, [{ set, mesh, mod: null, doubt: why }])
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
    .filter(({ size, title }) => size || title === at || (title === ALL && all.length))
  const list = lists.find(({ title }) => title === at)
  const isRules = at === GENERAL
  const go = (to: string) => {
    setWanted('')
    setHere([])
    setAt(to)
  }
  const who = people.find(({ name }) => name === at) ?? people[0]
  const now = who?.build
  const shapes = [...new Set(now?.presets)]
  /** The mods have no shape for this body. */
  const hasNone = plan.guessed.some(({ set }) => set === who?.body)
  const toLooks = looks && (
    <button className="at-btn t-strong" onClick={looks}>
      Open NPC looks
    </button>
  )
  const ofBody = pieces.filter(({ body }) => body === who?.body)
  // The program calls it that, as if it was a mod.
  const vanilla = ofBody.filter(({ mod }) => mod === 'Skyrim').length
  /** There are no clothes for this body. */
  const isBare = ofBody.length > 0 && ofBody.every(({ mesh }) => BODY.test(mesh))
  const names = new Set(failed.map(({ set }) => set))
  const missed = ofBody.filter(({ set }) => names.has(set)).length
  /** What the user says of one body, or that Atrium chooses. */
  const setPreset = (body: string, preset?: string) => {
    const { [body]: _, ...others } = choice.presets
    choose({ ...choice, presets: preset ? { ...others, [body]: preset } : others })
  }
  /** How a shape looks, for its tile. */
  const seen = (now: Plan['builds'][number], name: string, man: boolean) => {
    const of = shapeOf(now, name)
    const drawn = figures.all.get(of)
    return {
      picture:
        now.sizes[name] !== undefined && (!drawn || drawn.women) ? (
          <Picture of={of} icon={man ? 'figure' : 'woman'} pictures={figures} />
        ) : (
          isSized(now) && <Figure size={now.sizes[name]} woman={!man} />
        ),
      turn: turnOf(figures, { of, name }),
    }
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
          <RailLine
            name={GENERAL}
            icon="settings"
            here={isRules}
            own={!!choice.prefer?.length}
            go={() => go(GENERAL)}
          />
          {people.map(({ name, man, body, mine, auto, build }) => (
            <RailLine
              key={name}
              name={name}
              icon={man ? 'figure' : 'woman'}
              here={!list && !isRules && who?.name === name}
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
                    warns
                      ? { icon: 'warning', name: 'Needs attention', color: 'warning' }
                      : undefined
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
          <h2 className="t-strong">
            {isRules ? GENERAL : (list?.title ?? who?.name ?? 'No body')}
          </h2>
          {list && (
            <div className="every">
              {list.title === ALL && Object.keys(called).length > 0 && (
                <select
                  className="t-small"
                  aria-label="Group outfits"
                  value={byType ? 'type' : 'mod'}
                  onChange={(e) => setByType(e.currentTarget.value === 'type')}
                >
                  <option value="mod">By mod</option>
                  <option value="type">By type</option>
                </select>
              )}
              {((list.title === ALL ? known : list.size) > FEW || wanted) && (
                <Find text="Find outfits" value={wanted} set={setWanted} />
              )}
            </div>
          )}
        </>
      }
    >
      <section className="at-pane outfits" key={isRules ? GENERAL : (list?.title ?? who?.name)}>
        {isRules ? (
          <>
            <Rules plan={plan} choice={choice} disabled={building} choose={choose} />
            {plan.saved && (
              <Part
                title="Previous build"
                about={
                  (plan.earlier
                    ? `From ${moment(plan.earlier)}. Restore brings back its outfits and choices. You can switch back the same way.`
                    : 'After your next build, you can return to this one here.') +
                  ` All outfits together use ${bytes(plan.bytes)}.`
                }
                aside={
                  plan.earlier && (
                    <button
                      className="at-btn t-strong"
                      disabled={!!off || building || looking}
                      {...hint(off)}
                      onClick={restore}
                    >
                      Restore
                    </button>
                  )
                }
              />
            )}
          </>
        ) : list?.title === ALL ? (
          <>
            <p className="t-body">{list.about}</p>
            <Groups
              key={`${byType} ${wanted}`}
              of={byType ? typeOf : ({ mod }) => mod ?? ''}
              none={byType ? 'Other' : 'Not from a mod'}
              all={wanted.trim() ? [...all, ...others()] : all}
              wanted={wanted}
              isGone={isGone}
              stateOf={(one) => {
                const is = wornAs(one)
                const all = [nameFor(one), calledOf(one), is?.kind?.join(' · '), is?.for]
                return [...all, is && wearers(is), stateOf(one)].join('\n')
              }}
              lineOf={(one) => ({ ...lineOf(one, about(one)), worn: wornBy(one) })}
              toggle={(name, those) => {
                const own = those.filter(canChange)
                // A type is only a way to look at them.
                return !byType && own.length > 0 && toggle(name, own)
              }}
              pictures={pictures}
              lookOf={lookOf}
            />
          </>
        ) : list ? (
          <>
            <p className="t-body">{list.about}</p>
            {list.act}
            {list.parts?.map(({ why, fix, sets }) => (
              <Part key={why} title={why} about={fix}>
                <Lines
                  label={why}
                  wanted={wanted}
                  all={sets.map((set) => ({ name: shown(set) }))}
                />
              </Part>
            ))}
            <Lines
              label={list.title}
              wanted={wanted}
              all={list.lines}
              pictures={pictures}
              lookOf={lookOf}
            />
            {!list.lines.length && !list.parts?.length && (
              <p className="t-body muted">Nothing left here.</p>
            )}
          </>
        ) : who ? (
          <>
            {now && (
              <Part
                title={isBare ? 'Body only' : count(now.sets, 'outfit')}
                about={[
                  isBare
                    ? plan.left.length
                      ? `No other outfits are enabled for ${who.body}.`
                      : `None of your mods has outfits for ${who.body}.`
                    : `${needed && !plan.saved ? 'Building fits them' : 'Fitted'} to the body ${who.body}${shapes[0] === PLAIN ? '' : ' and the shape below'}.`,
                  // Without this, nobody knows where hundreds of them come from.
                  vanilla > 0 &&
                    `${vanilla.toLocaleString('en-US')} of them ${vanilla > 1 ? 'are' : 'is'} from Skyrim itself.`,
                  // It stands beside the other one, and most people do not have it.
                  who.name === who.body && 'Only its own races use this body.',
                  // The line below says the rest, which can be about another body.
                  building || (needed && !changed)
                    ? ''
                    : now.changed
                      ? `${now.changed.toLocaleString('en-US')} to build.`
                      : missed
                        ? `${missed.toLocaleString('en-US')} failed${missed < now.sets ? ', the rest are up to date' : ''}.`
                        : 'Up to date. Deploy keeps it that way.',
                ]
                  .filter(Boolean)
                  .join(' ')}
              />
            )}
            {!now && (
              <Part title="Nothing to build" about={`All outfits for ${who.body} are disabled.`} />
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
                title="Vanilla clothes"
                about={`None of your mods fits Skyrim’s original clothes to ${who.body}, so they keep their default shape. Most body mods offer this in their installer or as a separate “vanilla outfits” mod.`}
              />
            )}
            {shapes[0] === PLAIN && (
              <Part
                title="Shape"
                aside={!hasNone && toLooks}
                about={
                  hasNone
                    ? 'No preset fits this body, so it keeps its default shape. You can find presets on Nexus Mods.'
                    : 'Shapes are applied in the game, by NPC looks or a mod such as OBody NG. These outfits follow them.' +
                      (choice.presets[who.body]
                        ? ` Your preset ${choice.presets[who.body]} is not used.`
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
                large={isSized(now)}
                all={[
                  {
                    ...first(AUTOMATIC, now.automatic),
                    ...seen(now, now.automatic.name, who.man),
                  },
                  ...slimFirst(shapes, now.sizes).map((name) => ({
                    value: name,
                    name,
                    ...seen(now, name, who.man),
                    about:
                      [
                        now.kinds?.[name],
                        now.sizes[name] !== undefined && sized(now.sizes[name], 'the default body'),
                        now.pairs?.[name] && `Clothes get ${now.pairs[name]}`,
                        now.from[name] && `From ${now.from[name]}`,
                      ]
                        .filter(Boolean)
                        .join('. ') || undefined,
                    words: [now.kinds?.[name], now.pairs?.[name], now.from[name]]
                      .filter(Boolean)
                      .join(' '),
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
            {now && shapes[0] !== PLAIN && looks && (
              <Part
                title="Only for your character?"
                aside={toLooks}
                about="NPC looks can give your character, or anybody else, a shape of their own. Everybody then gets their shape there, and not here."
              />
            )}
          </>
        ) : (
          <p className="t-body muted">
            {plan.unknownBodies.length
              ? `The body ${plan.unknownBodies[0]} is not supported. Install another one`
              : plan.left.some(({ mesh }) => BODY.test(mesh))
                ? 'The body mesh is disabled. Enable it, or install another one'
                : 'No body mod is enabled. Install one'}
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
/** So that neighbours look alike, as in NPC looks. */
const slimFirst = (shapes: string[], sizes: Plan['builds'][number]['sizes']) =>
  [...shapes].sort((a, b) => (sizes[a] ?? Infinity) - (sizes[b] ?? Infinity) || 0)
/** Two bodies can have a preset with the same name. */
const shapeOf = ({ body }: Plan['builds'][number], preset: string) => `${body}\n${preset}`
/** The program takes a weight behind the name of a preset, after a tab. */
const named = (shape: string, weight?: number) => {
  const [body, preset] = shape.split('\n') as [string, string]
  return [body, weight === undefined ? preset : `${preset}\t${weight}`] as [string, string]
}
/** No body and no preset has this name. */
const AUTOMATIC = ''
/** Outfits with the same versions that do not all have the same one. */
const MIXED = -2
/** What stands in the names of outfits for their versions, such as "" and "(HDT)". */
function version(text: string) {
  const name = text
    .split(/[\s()]+/)
    .filter(Boolean)
    .join(' ')
  const moves =
    /hdt(?!.*heel)|smp|physics/i.test(name) && !/\bnon?\b|without|no(hdt|smp|physics)/i.test(name)
  return !name ? 'Standard' : moves && !/^physics$/i.test(name) ? `Physics (${name})` : name
}
/** Which of these outfits for the same mesh the user chose. */
const mine = ({ sets = [] }: Choice, all: string[]) => all.find((set) => sets.includes(set))

const GENERAL = 'General'
const ALL = 'All outfits'
const LEFT = 'Disabled'
/** For one that has no files for BodySlide, so that somebody looks here first if it is odd. */
const FITTED = 'Up to date. Fitted without BodySlide files'
/** One that is built, or that is disabled. */
type Piece = Omit<Plan['left'][number], 'sets' | 'bare'> & {
  set: string
  /** The one that it is built for. */
  body?: string
  bare?: boolean
  why?: Why
  fitted?: boolean
  via?: string
  /** What was to look at when somebody disabled it there. */
  doubt?: string
  /** Why nothing can be built for it. */
  fixed?: string
}
/** Why outfits have to be built, for one or for all, and beside a number. */
const REASONS: Record<Why, { one: string; some: string }> = {
  shape: { one: 'The shape changed', some: 'with a new shape' },
  new: { one: 'New since the last build', some: 'new' },
  changed: { one: 'Changed since the last build', some: 'changed' },
  stopped: { one: 'The last build was stopped', some: 'left from the last build' },
  gone: { one: 'The built files are missing', some: 'missing' },
}
/** Before the first build, everything is new, and there is nothing to say about it. */
const isFirst = (all: { why?: Why }[]) => all.every(({ why }) => why === 'new')
function reasons(all: Plan['pieces']) {
  if (isFirst(all)) return ''
  const those = (Object.keys(REASONS) as Why[])
    .map((why) => ({ ...REASONS[why], n: all.filter((one) => one.why === why).length }))
    .filter(({ n }) => n)
  if (those.length < 2) return those.map(({ one }) => `. ${one}`).join()
  return `: ${those.map(({ n, some }) => `${n.toLocaleString('en-US')} ${some}`).join(', ')}`
}
/** The body and its hands and feet. Those of UBE have a folder of their own. */
const BODY = /[\\/](character assets|!ube[\\/]body)[\\/]/i
/** The body of one person or race, which is beside that one. */
const OWN_BODY = /[\\/](fe)?malebody[^\\/]*$/i

/** The sign for a mesh, and what its picture shows. */
type LookOf = (mesh: string) => { part?: Piece['part']; thing?: string }
type Line = {
  name: string
  more?: string
  /** Who has it on. */
  worn?: ReactNode
  aside?: ReactNode
  key?: string
  /** The mesh for its picture. */
  of?: string
  /** What there is to choose from, below the line once it is open. `now` is the one that counts. */
  opens?: { label: string; now: string; below: ReactNode }
}
type List = {
  title: string
  icon: IconName
  about: string
  own?: boolean
  warns?: boolean
  size?: number
  /** A button below that. */
  act?: ReactNode
  parts?: Plan['causes']
  lines: Line[]
}
/** What versions of the same outfit differ in, and which one to take. Further up counts more. */
function Rules({
  plan: { types, fsmp },
  choice,
  disabled,
  choose,
}: {
  plan: Plan
  choice: Choice
  disabled: boolean
  choose: (choice: Choice) => void
}) {
  const smp = `Faster HDT-SMP is ${fsmp ? '' : 'not '}installed`
  const kinds = [
    {
      kind: 'physics',
      title: 'Physics',
      both: 'with and without physics',
      auto: `${fsmp ? 'Prefers' : 'Avoids'} physics, since ${smp}`,
      yes: ['With physics', fsmp ? 'Cloth moves in the game' : `Will not move, since ${smp}`],
      no: ['Without physics', 'Cloth does not move'],
    },
    {
      kind: 'skimpy',
      title: 'Coverage',
      both: 'in a regular and a skimpy version',
      auto: 'Keeps the installed version',
      yes: ['Skimpy'],
      no: ['Regular'],
    },
    {
      kind: 'heels',
      title: 'Heels',
      both: 'with and without heels',
      auto: 'Keeps the installed version',
      yes: ['With heels'],
      no: ['Without heels'],
    },
  ] as const
  return (
    <>
      <p className="t-body">
        Some outfits come in several versions. These rules choose one for all of them. If two rules
        disagree, the upper one wins.
      </p>
      {kinds.map(({ kind, title, both, auto, yes, no }) => {
        const sides = [kind, `no-${kind}`]
        const others = (choice.prefer ?? []).filter((one) => !sides.includes(one))
        const now = choice.prefer?.find((one) => sides.includes(one)) ?? AUTOMATIC
        const n = types[kind]
        return (
          <Part
            key={kind}
            title={title}
            about={
              n
                ? `${count(n, 'outfit')} ${n === 1 ? 'comes' : 'come'} ${both}.`
                : `None of your outfits comes ${both}. This applies to mods you add later.`
            }
          >
            <Tiles
              label={title}
              all={[
                { value: AUTOMATIC, name: 'Automatic', about: auto },
                { value: sides[0]!, name: yes[0], about: yes[1] },
                { value: sides[1]!, name: no[0], about: no[1] },
              ]}
              chosen={(value) => value === now}
              disabled={disabled}
              press={(value) =>
                choose({ ...choice, prefer: value === AUTOMATIC ? others : [...others, value] })
              }
            />
          </Part>
        )
      })}
    </>
  )
}
function Toggle({
  name,
  on,
  words = ['Enabled', 'Disabled'],
  disabled,
  set,
}: {
  name: string
  on: boolean
  words?: [on: string, off: string]
  disabled: boolean
  set: (on: boolean) => void
}) {
  return (
    <button
      className="at-state t-small"
      role="switch"
      aria-checked={on}
      aria-label={name}
      disabled={disabled}
      // Holding the key down or a double click would take it back at once.
      onKeyDown={(e) => e.repeat && e.preventDefault()}
      onClick={once(() => set(!on))}
    >
      {words[on ? 0 : 1]}
    </button>
  )
}
/** "Worn by 42 people" */
const wearers = ({ people }: Worn) =>
  people ? `Worn by ${count(people, 'person', 'people')}` : 'Nobody wears it'
/** All outfits below their mods, or below their types. */
function Groups({
  all,
  of,
  none,
  wanted,
  isGone,
  stateOf,
  lineOf,
  toggle,
  ...rest
}: {
  all: Piece[]
  of: (one: Piece) => string
  /** What those are called that are `of` nothing. */
  none: string
  wanted: string
  isGone: (one: Piece) => boolean
  stateOf: (one: Piece) => string
  lineOf: (one: Piece) => Line
  /** Enables or disables all of these, if that is possible for any. */
  toggle: (name: string, those: Piece[]) => ReactNode
  pictures: Pictures
  lookOf: LookOf
}) {
  const text = wanted.trim().toLowerCase()
  const words = text.split(/\s+/)
  const has = (one: Piece) => {
    const about = [one.mod, one.set, shown(one.set), one.part, one.fixed && one.mesh, stateOf(one)]
    const all = about.filter(Boolean).join('\n').toLowerCase()
    return words.every((word) => all.includes(word))
  }
  const groups = grouped(all, of)
  const found = [...groups]
    .map(([group, all]) => {
      const own = all.filter((one) => !one.fixed)
      return { group, own: own.length ? own : all, those: text ? all.filter(has) : all }
    })
    .filter(({ those }) => those.length)
    // The rest comes last.
    .sort((a, b) => +!a.group - +!b.group || order.compare(a.group, b.group))
  /** Whatever is searched for shows at once. */
  const isShown = !!text || groups.size === 1
  const [flipped, setFlipped] = useState<string[]>([])
  let room = MOST
  if (!found.length) return <p className="t-small muted">No matches.</p>
  return (
    <ul className="at-facts bymod" aria-label={ALL}>
      {found.map(({ group, own, those }) => {
        const isOpen = isShown !== flipped.includes(group)
        const shown = isOpen ? those.slice(0, room) : []
        room -= shown.length
        const name = group || none
        const on = own.filter((one) => !isGone(one)).length
        return (
          <li key={group}>
            <button
              className="at-link"
              aria-expanded={isOpen}
              onClick={() =>
                setFlipped(
                  isOpen === isShown ? [...flipped, group] : flipped.filter((x) => x !== group),
                )
              }
            >
              <Arrow />
              <span className="t-strong">{name}</span>
              <span className="t-small muted">
                {on < own.length
                  ? `${on.toLocaleString('en-US')} of ${own.length.toLocaleString('en-US')} enabled`
                  : count(own.length, 'outfit')}
              </span>
            </button>
            {toggle(name, own)}
            {shown.length > 0 && (
              <ul className="at-facts results" aria-label={`Outfits of ${name}`}>
                {shown.map((one) => (
                  <Row key={one.mesh} line={lineOf(one)} {...rest} />
                ))}
              </ul>
            )}
            {isOpen && shown.length < those.length && <More n={those.length - shown.length} />}
          </li>
        )
      })}
    </ul>
  )
}
const More = ({ n }: { n: number }) => (
  <p className="t-small muted">{n.toLocaleString('en-US')} more. Search to find them.</p>
)
function Row({
  line: { name, more, worn, aside, of, opens },
  pictures,
  lookOf,
}: {
  line: Line
  pictures?: Pictures
  lookOf?: LookOf
}) {
  const [isOpen, setOpen] = useState(false)
  const { part, thing } = (of && lookOf?.(of)) || {}
  const isBody = !!of && (BODY.test(of) || OWN_BODY.test(of))
  return (
    <li>
      {pictures && of && (
        // Never the body itself, only what is worn.
        <Picture
          of={isBody ? undefined : (thing ?? of)}
          name={name}
          icon={isBody ? 'person' : PARTS[part ?? 'body']}
          pictures={pictures}
        />
      )}
      <span className="t-body">{name}</span>
      {(!!more || worn) && (
        <span className="t-small muted">
          {more}
          {!!more && worn && (more.endsWith('.') ? ' ' : '. ')}
          {worn}
        </span>
      )}
      {aside}
      {opens && (
        <button
          className="at-link"
          aria-expanded={isOpen}
          aria-label={`${opens.label}: ${opens.now}`}
          onClick={() => setOpen(!isOpen)}
        >
          {opens.now}
          <Arrow />
        </button>
      )}
      {isOpen && opens?.below}
    </li>
  )
}
/** A long list, with only those that are searched for. */
function Lines({
  label,
  all,
  wanted,
  ...rest
}: {
  label: string
  all: Line[]
  wanted: string
  pictures?: Pictures
  lookOf?: LookOf
}) {
  const text = wanted.trim().toLowerCase()
  const found = all.filter(({ name, more }) =>
    `${name}\n${more ?? ''}`.toLowerCase().includes(text),
  )
  if (!all.length) return null
  if (!found.length) return <p className="t-small muted">No matches.</p>
  return (
    <>
      <ul className="at-facts results" aria-label={label}>
        {found.slice(0, MOST).map((line, i) => (
          <Row key={line.key ?? i} line={line} {...rest} />
        ))}
      </ul>
      {found.length > MOST && <More n={found.length - MOST} />}
    </>
  )
}
/** The program calls it that if nothing else can be chosen. */
const PLAIN = 'Plain body'
