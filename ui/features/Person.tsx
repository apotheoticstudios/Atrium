import { useEffect, useRef, useState, type ReactNode } from 'react'
import type { Card, Person, Reason } from '../people'
import { Part } from './Bench'
import { people, type Mirror, type Wardrobe } from './dress'
import { failure } from './failure'
import { nameOf, Picture, type Pictures } from './Garments'
import { count, list } from './words'

/** How many lines there are at once. */
const MOST = 100
/** How many different things a card names. */
const FEW = 12
type Craft = Pick<Wardrobe | Mirror, 'saving' | 'neverChange' | 'person'> & {
  is: { needed: boolean; people: { never: string[] } }
}

/** One thing that somebody gets, with the ID that a picture is of. */
type Thing = { name: string; of: string }
/** The game makes several people of some, and those can get one of `things` that are not the first. */
type Line = [one: Person, name: string, more: string, things?: Thing[]]
/** Everybody with one name in the list. */
export type Chosen = { name: string; ids: string[]; woman?: boolean | null }
/** What the place of one person starts with. No group has a name like that. */
export const ONE = '\n'
type Single = { name: string; who: { npcs?: string[] } }
/** Where the page of these people is. One of them can already be in a rule. */
export const placeOf = (rules: Single[], ids: string[]) =>
  ONE + (rules.find(({ who }) => who.npcs?.some((id) => ids.includes(id)))?.who.npcs ?? ids)[0]
/** Changes the rule of one person. A new one comes before all others, where it counts. */
export function put<Rule extends Single>(rules: Rule[], old: Rule, now?: Rule) {
  if (rules.includes(old)) return rules.flatMap((one) => (one !== old ? [one] : now ? [now] : []))
  if (!now) return rules
  // Two people can have the same name.
  const names = new Set(rules.map(({ name }) => name))
  let { name } = now
  for (let n = 2; names.has(name); n++) name = `${now.name} (${n})`
  return [{ ...now, name }, ...rules]
}
/** Whether they are all women or all men, if that is known. */
export const sexOf = (all: Person[]) =>
  all.every(({ woman }) => woman === all[0]!.woman) ? all[0]?.woman : undefined

/**
 * A long list of people. A press on a name says who decides how they look.
 * Those with the same name, such as bandits, are one line, and a press says what they get.
 */
export function Everybody({
  lines,
  query,
  none = 'Nobody has this name.',
  pictures,
  give,
  craft: { is, saving, neverChange, person },
}: {
  lines: Line[]
  query: string
  /** What it says if the search finds nobody. */
  none?: string
  /** Of what they get. */
  pictures?: Pictures
  /** The button that chooses something for these people alone. */
  give?: { name: string; go: (who: Chosen) => void }
  craft: Craft
}) {
  const [card, setCard] = useState<{ id: string; is?: Card; error?: string }>()
  const named = new Map<string, Line[]>()
  for (const line of lines) {
    const same = named.get(line[1])
    if (same) same.push(line)
    else named.set(line[1], [line])
  }
  // All with a name stay together, because a press counts for all of them.
  const wanted = query.toLowerCase()
  const found = [...named].filter(
    ([name, all]) =>
      name.toLowerCase().includes(wanted) ||
      all.some(([, , more]) => more.toLowerCase().includes(wanted)),
  )
  const never = new Set(is.people.never)
  async function open(id: string) {
    const next = { id }
    setCard(next)
    const done = await person(id).then(
      (is) => ({ id, is }),
      (err) => ({ id, error: failure(err).message }),
    )
    // Somebody else can be open by now.
    setCard((now) => (now === next ? done : now))
  }
  // After a save, somebody else can decide it.
  const answer = useRef(is)
  useEffect(() => {
    if (answer.current === is) return
    answer.current = is
    if (!card?.is) return
    void person(card.id).then(
      (is) => setCard((now) => (now === card ? { id: card.id, is } : now)),
      () => {},
    )
  }, [is])
  if (!lines.length && !query) return null
  return (
    <>
      {found.length > 0 && (
        <ul className="at-facts people" aria-label="People">
          {found.slice(0, MOST).map(([name, all]) => {
            const [one] = all[0]!
            const size = new Set(all.map(whose)).size
            const many = size > 1
            const own = all.some(([{ id }]) => id === card?.id) ? card : undefined
            const stays = all.every(([{ id }]) => never.has(id))
            const text = stays ? 'Can change again' : 'Never change'
            const gets = often(all)
            const rest = gets.slice(FEW).reduce((sum, { size }) => sum + size, 0)
            const woman = sexOf(all.map(([one]) => one))
            const [, , , things = []] = all[0]!
            return (
              <li key={name}>
                <button
                  className="at-link t-body"
                  aria-expanded={!!own}
                  disabled={saving}
                  onClick={() =>
                    own ? setCard(undefined) : many ? setCard({ id: one.id }) : void open(one.id)
                  }
                >
                  <span>{name}</span>
                </button>
                <span className="t-small muted">
                  {many || things.length < 2
                    ? list(gets.map(({ name }) => name))
                    : `${things[0]!.name} or ${things.length > 2 ? count(things.length - 1, 'other') : things[1]!.name}`}
                </span>
                {(stays || many) && (
                  <span className={'t-small' + (stays ? '' : ' muted')}>
                    {stays ? 'Never change' + (many ? '' : 's') : people(size)}
                  </span>
                )}
                {own && (
                  <div className="card t-small" role="group" aria-label={`About ${one.name}`}>
                    {many ? null : own.is ? (
                      <dl>
                        {about(own.is).map(([what, text], i) => (
                          <div key={i}>
                            <dt className="muted">{what}</dt>
                            <dd>{text}</dd>
                          </div>
                        ))}
                      </dl>
                    ) : (
                      <p role="status">{own.error ?? 'Looking at who decides it'}</p>
                    )}
                    <div className="row">
                      {give && !stays && !own.error && (
                        <button
                          className="at-btn t-small"
                          aria-label={`${give.name}: ${one.name}`}
                          disabled={saving}
                          onClick={() => give.go({ name: one.name, ids: ids(all), woman })}
                        >
                          {give.name}
                        </button>
                      )}
                      {!own.error && (
                        <button
                          className="at-btn t-small"
                          aria-label={`${text}: ${one.name}`}
                          disabled={saving}
                          onClick={() => neverChange(ids(all), !stays)}
                        >
                          {text}
                        </button>
                      )}
                    </div>
                    {own.is && is.needed && (
                      <p className="muted">
                        What you changed in this list is not in here before you save.
                      </p>
                    )}
                    {(many || things.length > 1) && (
                      <ul className={'gets' + (pictures ? ' tiles large' : '')}>
                        {gets.slice(0, FEW).map(({ name, of, woman, size }) => (
                          <li key={name}>
                            {pictures && <Picture of={of} woman={woman} pictures={pictures} />}
                            <span className="name">{name}</span>
                            <span className="muted">
                              {!size ? 'Some of them' : many ? people(size) : 'Many of them'}
                            </span>
                          </li>
                        ))}
                        {gets.length > FEW && (
                          <li>
                            {pictures && <Picture pictures={pictures} />}
                            <span className="name">Something else</span>
                            <span className="muted">{rest ? people(rest) : 'Some of them'}</span>
                          </li>
                        )}
                      </ul>
                    )}
                    {!many && pictures && things.length === 1 && (
                      <Picture of={things[0]!.of} woman={woman} pictures={pictures} />
                    )}
                  </div>
                )}
              </li>
            )
          })}
        </ul>
      )}
      <p className="t-small muted" aria-live="polite">
        {!found.length
          ? none
          : found.length > MOST &&
            `And ${(found.length - MOST).toLocaleString('en-US')} more. Search for a name to see them.`}
      </p>
    </>
  )
}

/** The same for all records of one person. Ulfric has one for each place where he is. */
const whose = ([{ id, other_records }]: Line) => [id, ...other_records].sort()[0]

const ids = (all: Line[]) => all.flatMap(([{ id, other_records }]) => [id, ...other_records])

/** What they get, each once, with how many surely get it. The most common one comes first. */
function often(all: Line[]) {
  type One = { name: string; of?: string; woman: Person['woman']; size: number }
  const found = new Map<string, One>()
  const add = (name: string, { woman }: Person, size: number, of?: string) => {
    const same = found.get(name)
    if (same) same.size += size
    else found.set(name, { name, of, woman, size })
  }
  for (const [one, , more, things = []] of all) {
    add(more, one, 1, things[0]?.of)
    for (const { name, of } of things.slice(1)) add(name, one, 0, of)
  }
  return [...found.values()].sort((a, b) => b.size - a.size)
}

/** Who decides what, with the one that counts most first. */
function about({ clothes, look }: Card) {
  const lines: [what: string, text: string][] = []
  if (clothes) {
    lines.push(['Clothes', clothes.day.map(reason).join('. Else ') || 'None'])
    if (clothes.night.length) lines.push(['In bed', clothes.night.map(reason).join('. Else ')])
    for (const piece of clothes.pieces) lines.push(['Also', reason(piece)])
  }
  if (look) {
    lines.push(['Shape', `${look.shape ?? 'None'}, ${look.shape_by}`])
    lines.push(['Skin', `${look.skin ?? 'None'}, ${look.skin_by}`])
    for (const paint of look.paints) lines.push(['Tattoo', paint])
  }
  return lines.map(([what, text]) => [
    what,
    // The program does not know what Atrium calls it.
    text.replace(/by the rule "(.*?)"/g, 'by your choice for $1'),
  ])
}

function reason({ gives, place, sure, chance }: Reason) {
  const by =
    place === 'the NPC itself'
      ? 'their own'
      : /^[!~]Atrium clothing_DISTR\.ini/.test(place)
        ? 'by your list'
        : 'by ' + place
  const when = sure
    ? ''
    : chance === undefined
      ? ', only in some games or places'
      : `, with a chance of ${+chance.toFixed(1)}%`
  return `${nameOf(gives.name) || 'Clothes without a name'}, ${by}${when}`
}

/** Says why some or all of the people of a page stay as they are. */
export const Kept = ({
  all,
  whys,
  children,
}: {
  all: number
  whys: string[]
  children?: ReactNode
}) => (
  <Part
    title={
      whys.length === all
        ? 'Nothing changes yet'
        : `${whys.length.toLocaleString('en-US')} of ${people(all)} stay as they are`
    }
    about={[...new Set(whys)]
      .map((why) => why.charAt(0).toUpperCase() + why.slice(1) + '.')
      .join(' ')}
    aside={children}
  />
)
