import { useEffect, useId, type ReactNode } from 'react'
import type { Outfits as Plan } from '../outfits'
import { Dialog } from './Dialog'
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
  const setBody = (group: string[], body: string) =>
    choose({ ...choice, bodies: [...choice.bodies.filter((b) => !group.includes(b)), body] })
  const setPreset = (body: string, preset: string) =>
    choose({ ...choice, presets: { ...choice.presets, [body]: preset } })
  const notBuilt = (plan: Plan): [string, string][] => [
    ...plan.unknownBodies.map((set): [string, string] => [set, 'Atrium does not know this body.']),
    ...failed.map(({ set, why }): [string, string] => [set, why ?? NO_REASON]),
    ...plan.twice.map((set): [string, string] => [set, 'Another outfit has the same name.']),
    ...plan.unreadable.map((set): [string, string] => [set, 'Its file is damaged.']),
  ]
  return (
    <Dialog title="Outfit builder" className="at-builder" close={close}>
      <p className="t-body" role="status">
        {state}
      </p>
      {plan && (
        <div className="at-set at-outfits">
          <ul className="at-facts">
            {plan.installed.map((group, i) => {
              const now = group.find((body) =>
                [...builds, ...questions].some((b) => b.body === body),
              )
              const asks = questions.some((q) => q.answer === '--body' && q.choices[0] === group[0])
              const chosen = now ?? group.find((body) => choice.bodies.includes(body))
              return (
                (group.length > 1 || now) && (
                  <Choose
                    key={i}
                    label={plan.installed.every(({ length }) => length) ? SEXES[i] : 'Body'}
                    value={asks ? undefined : chosen}
                    all={group}
                    disabled={building}
                    set={(body) => setBody(group, body)}
                  />
                )
              )
            })}
            {questions.map(
              ({ body, choices }) =>
                body && (
                  <Choose
                    key={body}
                    label={`Preset for ${body}`}
                    all={choices}
                    disabled={building}
                    set={(preset) => setPreset(body, preset)}
                  />
                ),
            )}
            {builds.map(({ body, preset, presets }) => (
              <Choose
                key={body}
                label={`Preset for ${body}`}
                value={preset}
                all={presets}
                disabled={building}
                set={(preset) => setPreset(body, preset)}
              />
            ))}
          </ul>
          <Facts title="Not built" lines={notBuilt(plan)} />
          <Facts
            title="Without a version for your body"
            lines={byMod(
              plan,
              plan.without.map(({ mesh }) => mesh),
            )}
          />
          <Facts
            title="Without files for BodySlide, so they keep their shape"
            lines={byMod(plan, plan.noFiles ?? [])}
          />
          <Facts
            title="Built, but look at them in the game"
            lines={plan.guessed.map(({ set, why }) => [set, why])}
          />
        </div>
      )}
      {children}
      <footer>
        <button className="at-btn t-strong quiet cancel" onClick={close}>
          Close
        </button>
        {deploy ? (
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
              data-hint={off}
              onClick={build}
            >
              {needed === false ? 'Try the rest again' : 'Build outfits'}
            </button>
          )
        )}
      </footer>
    </Dialog>
  )
}
const SEXES = ['Body of women', 'Body of men']

/** A text if there is nothing to choose. */
function Choose({
  label,
  value,
  all,
  disabled,
  set,
}: {
  label: string
  /** Nothing if it is a question. */
  value?: string
  all: string[]
  disabled: boolean
  set: (value: string) => void
}) {
  const id = useId()
  const fixed = value !== undefined && all.length < 2
  return (
    <li>
      <label className="t-body" htmlFor={fixed ? undefined : id}>
        {label}
      </label>
      {fixed ? (
        <span className="t-body">{value}</span>
      ) : (
        <select
          id={id}
          className="t-body"
          value={value ?? ''}
          disabled={disabled}
          onChange={(e) => set(e.currentTarget.value)}
        >
          {value === undefined && (
            <option value="" disabled>
              Choose
            </option>
          )}
          {[...new Set(all)].map((name) => (
            <option key={name}>{name}</option>
          ))}
        </select>
      )}
    </li>
  )
}

export function Facts({ title, lines }: { title: string; lines: [string, string, ReactNode?][] }) {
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
