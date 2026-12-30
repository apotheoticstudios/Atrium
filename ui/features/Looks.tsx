import type { ReactNode } from 'react'
import { Icon } from '../icons'
import type { LooksRule, Sex } from '../looks'
import { Everybody, Select } from './Clothing'
import { Dialog } from './Dialog'
import { hint } from './Hint'
import { Facts } from './Outfits'
import { people, type Mirror } from './dress'
import { count } from './words'

const ALL = '*'
type Option = [value: string, text: string]
const CHANCES: Option[] = [
  ['100', 'All of them'],
  ['50', 'Every second one'],
  ['25', 'One in four'],
  ['10', 'One in ten'],
]
const OPEN = { outfits: 'Open Outfit builder', settings: 'Open Mod settings' }
const SEXES: Record<Sex, string> = { female: 'women', male: 'men' }

/** One button that gives everybody a shape and a skin, and the rules behind it. */
export function Looks({
  looks: { is, looking, error, saving, rules: all, choose, neverChange, followersToo, again, save },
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
  const shell = (state: string, body?: ReactNode, buttons?: ReactNode) => (
    <Dialog title="NPC looks" className="at-prof at-wardrobe" close={close}>
      <p className="t-body" role="status">
        {state}
      </p>
      <section className="at-set at-outfits at-clothing at-looks">{body}</section>
      <footer>
        <button className="at-btn t-strong quiet cancel" onClick={close}>
          Close
        </button>
        {buttons}
      </footer>
    </Dialog>
  )
  const { everybody, rules, player } = all
  const empty = !everybody && !rules.length && player === null
  const clear = !empty && (
    <button
      className="at-btn t-strong"
      disabled={saving}
      onClick={() => choose({ everybody: false, rules: [], player: null })}
    >
      Clear the list
    </button>
  )
  if (deploy)
    return shell(
      `Deploy ${name} to choose the looks of its people here.`,
      undefined,
      <button className="at-btn t-strong primary" disabled={!!off} {...hint(off)} onClick={deploy}>
        Deploy
      </button>,
    )
  if (!is)
    return error
      ? shell(
          error,
          undefined,
          <>
            {/* The list itself can be what the program refuses. */}
            {clear}
            <button className="at-btn t-strong primary" onClick={again}>
              Try again
            </button>
          </>,
        )
      : shell('Looking at the shapes and skins')

  const { plan, groups, needed } = is
  const shapes = merge(is.presets.map(({ sex, ...one }) => ({ ...one, sexes: [sex] })))
  const skins = merge(is.skins)
  const paints = is.paints.map(({ name }): Option => [name, name])
  const [shape, skin] = [is.presets, is.skins].map((list) => list.some(({ fits }) => fits))
  const gets = plan?.npcs.filter(({ shape, skin, paints }) => shape || skin || paints.length) ?? []
  const never = plan?.npcs.filter(({ id }) => is.people.never.includes(id)) ?? []
  // Somebody who never changes stays in their place in the list.
  const first = plan?.npcs.filter((one) => gets.includes(one) || never.includes(one)) ?? []
  const done = needed ? ' once you save.' : ', and it is saved.'
  const state = saving
    ? 'Making a mod of it'
    : looking
      ? 'Looking at who gets what'
      : gets.length
        ? `${people(gets.length)} ${gets.length === 1 ? 'gets' : 'get'} a look${done}`
        : player !== null
          ? `Only your character gets a shape${done}`
          : !empty
            ? 'Nobody gets a look with this list.'
            : needed
              ? 'The list is empty, so everybody looks as before again.'
              : shape || skin
                ? `${count(is.presets.filter(({ fits }) => fits).length, 'shape')} and ${count(is.skins.filter(({ fits }) => fits).length, 'skin')} fit the bodies of this profile.`
                : 'No shape or skin fits the bodies of this profile. Install one, then deploy.'
  const needs = plan?.needs ?? []
  const why = off ?? (needs.length ? 'Install what is missing first' : undefined)
  const change = (rule: LooksRule, now: Partial<LooksRule>) =>
    choose({ ...all, rules: rules.map((one) => (one === rule ? { ...one, ...now } : one)) })
  const place = (rule: LooksRule) => groups.findIndex(({ name }) => name === rule.name)
  const rest = groups.filter(
    ({ name, npcs }) => npcs > 0 && !rules.some((rule) => rule.name === name),
  )
  /** One of the three lists of a rule. */
  const pick = (
    rule: LooksRule,
    key: 'presets' | 'skins' | 'paints',
    label: string,
    none: string,
    any: string,
    known: Option[],
  ) => (
    <Select
      label={`${label} for ${rule.name}`}
      value={rule[key][0] ?? ''}
      all={options(rule[key][0] ?? '', known, ['', none], [ALL, any])}
      disabled={saving}
      set={(value) => change(rule, { [key]: value ? [value] : [] })}
    />
  )
  const cross = (label: string, go: () => void) => (
    <button
      className="at-tool x"
      aria-label={'Remove ' + label}
      {...hint('Remove')}
      disabled={saving}
      onClick={go}
    >
      <Icon name="cross" />
    </button>
  )
  return shell(
    state,
    <>
      {needs.length > 0 && (
        <p className="t-body need">Not there yet: {needs.join('. ')}. Install it, then deploy.</p>
      )}
      {(rules.length > 0 || everybody) && (
        <div role="group" aria-label="Who gets what">
          <h3 className="t-small">Who gets what</h3>
          <ul className="at-facts rules">
            {rules.map((rule) => {
              const own = plan?.rules.find((one) => one.name === rule.name)
              const most = own ? Math.max(own.shapes, own.skins, own.paints) : 0
              return (
                <li key={rule.name}>
                  <span className="t-body">
                    {rule.name}
                    <span className="t-small muted"> {looking ? '' : people(most)}</span>
                  </span>
                  {pick(rule, 'presets', 'Shape', 'No shape', 'Any shape that fits', shapes)}
                  {pick(rule, 'skins', 'Skin', 'No skin', 'Any skin that fits', skins)}
                  {pick(rule, 'paints', 'Tattoo', 'No tattoo', 'Any tattoo', paints)}
                  {cross(rule.name, () =>
                    choose({ ...all, rules: rules.filter((one) => one !== rule) }),
                  )}
                  {rule.paints.length > 0 && (
                    <div className="chance">
                      <Select
                        label={`How many of ${rule.name} get a tattoo`}
                        value={String(rule.chance)}
                        all={CHANCES}
                        disabled={saving}
                        set={(chance) => change(rule, { chance: Number(chance) })}
                      />
                    </div>
                  )}
                </li>
              )
            })}
            {everybody && (
              <li>
                <span className="t-body">{rules.length ? 'Everyone else' : 'Everyone'}</span>
                <span className="t-small muted all">Any shape and any skin that fit</span>
                {cross('everyone', () => choose({ ...all, everybody: false }))}
              </li>
            )}
          </ul>
        </div>
      )}
      <div className="more">
        {rest.length > 0 && (
          <Select
            label="Add a group"
            value=""
            all={[
              ['', 'Add a group'],
              ...rest.map(({ name, npcs }): Option => [name, `${name} (${npcs})`]),
            ]}
            disabled={saving}
            set={(name) => {
              const added = {
                ...{ name, who: { groups: [name] }, paints: [], chance: 25 },
                presets: shape ? [ALL] : [],
                skins: skin ? [ALL] : [],
              }
              // The first rule counts, so special people come before the townspeople.
              const next = [...rules, added].sort((a, b) => place(a) - place(b))
              choose({ ...all, rules: next })
            }}
          />
        )}
        {(shapes.length > 0 || player !== null) && (
          <Select
            label="Shape of your character"
            value={player ?? ''}
            all={options(player ?? '', shapes, ['', 'No shape for your character']).map(
              ([value, text]) => [value, value ? 'You: ' + text : text],
            )}
            disabled={saving}
            set={(value) => choose({ ...all, player: value || null })}
          />
        )}
        <Select
          label="Followers"
          value={is.people.followers ? 'too' : ''}
          all={[
            ['', 'Followers stay as they are'],
            ['too', 'Followers get a look too'],
          ]}
          disabled={saving}
          set={(value) => followersToo(!!value)}
        />
      </div>
      {!empty && (
        <p className="t-small muted">
          Children never get anything. People with a skin of their own keep it.
        </p>
      )}
      <Facts
        title="Good to know"
        lines={[
          ...(plan?.problems ?? []).map((one): Parameters<typeof Facts>[0]['lines'][number] => {
            const go = one.open && open(one.open.kind, one.open.at)
            const text = one.open && OPEN[one.open.kind]
            return [
              one.title,
              one.lines.join('. '),
              go && (
                <button
                  className="at-btn t-small quiet"
                  aria-label={`${text}: ${one.title}`}
                  disabled={saving}
                  onClick={go}
                >
                  {text}
                </button>
              ),
            ]
          }),
          ...(plan?.notes ?? []).map((note): Option => [note, '']),
        ]}
      />
      {plan && (
        <Everybody
          lines={[...new Set([...first, ...plan.npcs])].map((one) => {
            const stays = never.includes(one)
            const text = stays ? 'Can change again' : 'Never change'
            return [
              one.name,
              about(one),
              <button
                className="at-btn t-small quiet"
                aria-label={`${text}: ${one.name}`}
                disabled={saving}
                onClick={() => neverChange([one.id, ...one.other_records], !stays)}
              >
                {text}
              </button>,
            ]
          })}
        />
      )}
    </>,
    <>
      {clear}
      {!everybody && (
        <button
          className={'at-btn t-strong' + (needed || !empty ? '' : ' primary')}
          disabled={saving || !(shape || skin)}
          onClick={() => choose({ ...all, everybody: true })}
        >
          Give everyone a look
        </button>
      )}
      {needed && (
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
      )}
    </>,
  )
}

/** One line for each name. Those for another body come last. */
function merge(all: { name: string; sexes: Sex[]; fits: boolean }[]) {
  const found = new Map<string, { sexes: Set<Sex>; fits: boolean }>()
  for (const { name, sexes, fits } of all) {
    const one = found.get(name) ?? { sexes: new Set(), fits: false }
    for (const sex of sexes) one.sexes.add(sex)
    found.set(name, { ...one, fits: one.fits || fits })
  }
  const lines = [...found].sort(([, a], [, b]) => +b.fits - +a.fits)
  return lines.map(([name, { sexes, fits }]): Option => {
    const whose = [...sexes].map((sex) => SEXES[sex]).join(' and ')
    return [name, `${name} (${whose}${fits ? '' : ', for another body'})`]
  })
}

/** What is chosen can be gone. */
const options = (now: string, known: Option[], ...first: Option[]): Option[] => {
  const all = [...first, ...known]
  return all.some(([value]) => value === now) ? all : [...all, [now, `${now} (gone)`]]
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
