import { useEffect, useRef, useState } from 'react'
import type { Card, Person, Reason } from '../people'
import { people, type Mirror, type Wardrobe } from './dress'
import { failure } from './failure'
import { nameOf, Picture, type Pictures } from './Garments'
import { list } from './words'

/** How many lines there are at once. */
const MOST = 100
/** How many different things a card names. */
const FEW = 12
type Craft = Pick<Wardrobe | Mirror, 'saving' | 'neverChange' | 'person'> & {
  is: { needed: boolean; people: { never: string[] } }
}

/** `thing` is the ID of what somebody gets, for a picture. */
type Line = [one: Person, name: string, more: string, thing?: string]
/** Everybody with one name in the list. */
export type Chosen = { name: string; ids: string[]; woman?: boolean | null }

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
            const rest = gets.slice(FEW).reduce((sum, [, all]) => sum + all.length, 0)
            const women = new Set(all.map(([{ woman }]) => woman))
            const woman = women.size === 1 ? one.woman : undefined
            const [, , , thing] = all[0]!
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
                <span className="t-small muted">{list(gets.map(([more]) => more))}</span>
                {(stays || many) && (
                  <span className={'t-small' + (stays ? '' : ' muted')}>
                    {stays ? 'Never change' + (many ? '' : 's') : people(size)}
                  </span>
                )}
                {own && (
                  <div className="card t-small" role="group" aria-label={`About ${one.name}`}>
                    {many ? (
                      <ul className={'gets' + (pictures ? ' tiles large' : '')}>
                        {gets.slice(0, FEW).map(([more, own]) => (
                          <li key={more}>
                            {pictures && (
                              <Picture
                                of={own[0]![3]}
                                woman={own[0]![0].woman}
                                pictures={pictures}
                              />
                            )}
                            <span className="name">{more}</span>
                            <span className="muted">{people(own.length)}</span>
                          </li>
                        ))}
                        {rest > 0 && (
                          <li>
                            {pictures && <Picture pictures={pictures} />}
                            <span className="name">Something else</span>
                            <span className="muted">{people(rest)}</span>
                          </li>
                        )}
                      </ul>
                    ) : own.is ? (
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
                    {!many && pictures && thing && (
                      <Picture of={thing} woman={woman} pictures={pictures} />
                    )}
                    <div className="row">
                      {give && !stays && (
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

/** What they get, each once, with those who get it. The most common one comes first. */
function often(all: Line[]) {
  const found = new Map<string, Line[]>()
  for (const line of all) {
    const same = found.get(line[2])
    if (same) same.push(line)
    else found.set(line[2], [line])
  }
  return [...found].sort(([, a], [, b]) => b.length - a.length)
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
  return lines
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
