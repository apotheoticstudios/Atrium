import { useEffect, useState, type ReactNode } from 'react'
import type { Outfits as Plan } from '../outfits'
import { Bench, Choices, Part, Tiles } from './Bench'
import { hint } from './Hint'
import { RailLine } from './Rail'
import type { OutfitShelf } from './builds'
import { count } from './words'

const NO_REASON = 'BodySlide does not say why. It must be version 6.1 or newer.'
/** Pieces of the same mod in one line. Those of no mod keep the names of their files. */
function byMod({ mods }: Plan, meshes: string[]): [string, string][] {
  const all = new Map<string, string[]>()
  for (const mesh of meshes) all.set(mods[mesh] ?? '', [...(all.get(mods[mesh] ?? '') ?? []), mesh])
  const lines = [...all].sort(([a], [b]) => a.localeCompare(b))
  return lines.flatMap(([mod, own]): [string, string][] =>
    mod ? [[mod, count(own.length, 'piece')]] : own.map((mesh) => [mesh, '']),
  )
}

/** One button that builds all clothing for the body of the profile, and what to know about it. */
export function Outfits({
  outfits: { plan, error, building, choice, choose, again, build, stop },
  name,
  off,
  deploy,
  close,
  children,
}: {
  outfits: OutfitShelf
  /** Of the profile. */
  name: string
  /** Why nothing can be built now. */
  off?: string
  /** Puts the profile into the game first. It is there already without this. */
  deploy?: () => void
  close: () => void
  /** What Atrium says or asks meanwhile. */
  children: ReactNode
}) {
  // BodySlide can run meanwhile, where people make presets.
  useEffect(() => {
    addEventListener('focus', again)
    return () => removeEventListener('focus', again)
  }, [again])
  const [at, setAt] = useState<string>()
  const { builds = [], questions = [], failed = [], needed } = plan ?? {}
  const changed = builds.reduce((sum, build) => sum + (build.changed ?? 0), 0)
  const total = builds.reduce((sum, { sets }) => sum + sets, 0)
  const state = deploy
    ? (off ?? `Deploy ${name} to build its outfits here.`)
    : building
      ? `Building ${changed ? count(changed, 'outfit') : 'outfits'}. This can take minutes. You can close this window.`
      : !plan
        ? error || 'Looking at the outfits'
        : questions.length
          ? 'Choose first, then build.'
          : needed
            ? (off ??
              (changed
                ? `${changed.toLocaleString('en-US')} of ${count(total, 'outfit')} are new or changed.`
                : 'Something changed since the last build.'))
            : total
              ? `${count(total - failed.length, 'outfit')} ${total - failed.length === 1 ? 'is' : 'are'} up to date.`
              : 'There is nothing to build.'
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
      <button className="at-btn t-strong" onClick={again}>
        Try again
      </button>
    )
  ) : (
    (needed !== false || failed.length > 0) && (
      <button
        className={'at-btn t-strong' + (needed ? ' primary' : '')}
        disabled={!!off || questions.length > 0}
        {...hint(off ?? (questions.length ? 'Choose a shape first' : undefined))}
        onClick={build}
      >
        {needed === false
          ? 'Try the rest again'
          : changed
            ? `Build ${count(changed, 'outfit')}`
            : 'Build outfits'}
      </button>
    )
  )
  const frame = { title: 'Outfit builder', state, note: children, buttons, close }
  if (!plan) return <Bench {...frame} />

  const people = plan.installed.flatMap((bodies, i) => {
    const asks = questions.find((q) => q.answer === '--body' && bodies.includes(q.choices[0]!))
    const now = bodies.find((body) => [...builds, ...questions].some((b) => b.body === body))
    const body = asks ? undefined : (now ?? bodies.find((body) => choice.bodies.includes(body)))
    const build = builds.find((one) => one.body === body)
    const asked = questions.find((q) => q.answer === '--preset' && q.body === body)
    const shapes = [...new Set(build?.presets ?? asked?.choices ?? [])]
    return bodies.length
      ? { name: SEXES[i]!, bodies, body, build, shapes, open: !!asks || !!asked }
      : []
  })
  const results: [string, string, [string, string][]][] = [
    [
      NOT_BUILT,
      'Everything else is in the game all the same.',
      [
        ...plan.unknownBodies.map((set): [string, string] => [
          set,
          'Atrium does not know this body.',
        ]),
        ...failed.map(({ set, why }): [string, string] => [set, why ?? NO_REASON]),
        ...plan.twice.map((set): [string, string] => [set, 'Another outfit has the same name.']),
        ...plan.unreadable.map((set): [string, string] => [set, 'Its file is damaged.']),
      ],
    ],
    [
      'For another body',
      'These mods have no version for your body, so there can be gaps at the neck, hands or feet.',
      byMod(
        plan,
        plan.without.map(({ mesh }) => mesh),
      ),
    ],
    [
      'Keep their shape',
      'These mods have no files for BodySlide. Their clothes fit, but do not follow the shape.',
      byMod(plan, plan.noFiles ?? []),
    ],
    [
      'Look at them',
      'These were built, but look at them in the game once.',
      plan.guessed.map(({ set, why }) => [set, why]),
    ],
  ]
  const lists = results.filter(([, , lines]) => lines.length)
  const list = lists.find(([title]) => title === at)
  // What has to be chosen comes first.
  const who = people.find(({ name }) => name === at) ?? people.find(({ open }) => open) ?? people[0]
  return (
    <Bench
      {...frame}
      rail={
        <div className="scroll">
          {people.map(({ name, body, open }) => (
            <RailLine
              key={name}
              name={name}
              here={!list && who?.name === name}
              worst={open ? { icon: 'warning', name: 'Choose first', color: 'warning' } : undefined}
              end={body}
              go={() => setAt(name)}
            />
          ))}
          {lists.length > 0 && (
            <div className={people.length ? 'cats' : undefined}>
              {lists.map(([title, , lines]) => (
                <RailLine
                  key={title}
                  name={title}
                  here={list?.[0] === title}
                  worst={
                    title === NOT_BUILT
                      ? { icon: 'warning', name: 'Look at this', color: 'warning' }
                      : undefined
                  }
                  end={lines.length.toLocaleString('en-US')}
                  go={() => setAt(title)}
                />
              ))}
            </div>
          )}
        </div>
      }
      head={
        <>
          <h2 className="t-strong">{list?.[0] ?? who?.name ?? 'No body'}</h2>
          {!list && who?.build && (
            <span className="t-small muted">{count(who.build.sets, 'outfit')}</span>
          )}
        </>
      }
    >
      <section className="at-pane" key={list?.[0] ?? who?.name}>
        {list ? (
          <>
            <p className="t-body">{list[1]}</p>
            <ul className="at-facts results" aria-label={list[0]}>
              {list[2].map(([name, more], i) => (
                <li key={i}>
                  <span className="t-body">{name}</span>
                  <span className="t-small muted">{more}</span>
                </li>
              ))}
            </ul>
          </>
        ) : who ? (
          <>
            {(who.bodies.length > 1 || !who.body) && (
              <Part title="Body">
                <Tiles
                  label={`Body of ${who.name.toLowerCase()}`}
                  all={who.bodies.map((body) => ({ value: body, name: body }))}
                  chosen={(body) => body === who.body}
                  disabled={building}
                  press={(body) =>
                    choose({
                      ...choice,
                      bodies: [...choice.bodies.filter((b) => !who.bodies.includes(b)), body],
                    })
                  }
                />
              </Part>
            )}
            {who.body && who.shapes[0] === PLAIN && (
              <Part
                title="Shape"
                about={
                  plan.guessed.some(({ set }) => set === who.body)
                    ? 'No mod has a shape for this body, so it stays as it was made. A preset from Nexus Mods can change it.'
                    : 'NPC looks gives each person a shape in the game, and these outfits follow it.'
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
                    : 'No mod has a shape for this body. Install one, then deploy.'
                }
                label={`Shape for ${who.body}`}
                find="Find a shape"
                all={who.shapes.map((name) => ({ value: name, name }))}
                chosen={(name) => name === who.build?.preset}
                disabled={building}
                press={(preset) =>
                  choose({ ...choice, presets: { ...choice.presets, [who.body!]: preset } })
                }
              />
            )}
          </>
        ) : (
          <p className="t-body muted">
            No mod with a body is on. Install one, such as CBBE 3BA for women or HIMBO for men, then
            deploy.
          </p>
        )}
      </section>
    </Bench>
  )
}
const SEXES = ['Women', 'Men']
const NOT_BUILT = 'Not built'
/** The program calls it that if nothing else can be chosen. */
const PLAIN = 'Plain body'

function Facts({ title, lines }: { title: string; lines: [string, string, ReactNode?][] }) {
  return (
    lines.length > 0 && (
      <div role="group" aria-label={title}>
        <h3 className="t-small">{title}</h3>
        <ul className="at-facts">
          {lines.map(([name, more, act], i) => (
            <li key={i}>
              <span className="t-body">{name}</span>
              <span className="t-small muted">{more}</span>
              {act}
            </li>
          ))}
        </ul>
      </div>
    )
  )
}
