import { useState } from 'react'
import type { Card, Person, Reason } from '../people'
import { people, type Mirror, type Wardrobe } from './dress'
import { failure } from './failure'
import { list } from './words'

/** How many lines there are at once. */
const MOST = 100
/** How many different things a card names. */
const FEW = 12
type Craft = Pick<Wardrobe | Mirror, 'saving' | 'neverChange' | 'person'> & {
  is: { needed: boolean; people: { never: string[] } }
}

type Line = [one: Person, name: string, more: string]

/**
 * A long list of people. A press on a name says who decides how they look.
 * Those with the same name, such as bandits, are one line, and a press says what they get.
 */
export function Everybody({
  lines,
  query,
  craft: { is, saving, neverChange, person },
}: {
  lines: Line[]
  query: string
  craft: Craft
}) {
  const [card, setCard] = useState<{ id: string; is?: Card; error?: string }>()
  const found = new Map<string, Line[]>()
  for (const line of lines) {
    const [, name, more] = line
    if (!`${name} ${more}`.toLowerCase().includes(query.toLowerCase())) continue
    const same = found.get(name)
    if (same) same.push(line)
    else found.set(name, [line])
  }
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
  if (!lines.length && !query) return null
  return (
    <>
      {found.size > 0 && (
        <ul className="at-facts people" aria-label="People">
          {[...found].slice(0, MOST).map(([name, all]) => {
            const [one] = all[0]!
            const many = all.length > 1
            const isOpen = card?.id === one.id
            const stays = all.every(([{ id }]) => is.people.never.includes(id))
            const text = stays ? 'Can change again' : 'Never change'
            const gets = often(all.map(([, , more]) => more))
            const rest = gets.slice(FEW).reduce((sum, [, n]) => sum + n, 0)
            return (
              <li key={name}>
                <button
                  className="at-link t-body"
                  aria-expanded={isOpen}
                  disabled={saving}
                  onClick={() =>
                    isOpen ? setCard(undefined) : many ? setCard({ id: one.id }) : void open(one.id)
                  }
                >
                  <span>{name}</span>
                </button>
                <span className="t-small muted">{list(gets.map(([more]) => more))}</span>
                {(stays || many) && (
                  <span className={'t-small' + (stays ? '' : ' muted')}>
                    {stays ? 'Never change' + (many ? '' : 's') : people(all.length)}
                  </span>
                )}
                {isOpen && (
                  <div className="card t-small" role="group" aria-label={`About ${one.name}`}>
                    {many ? (
                      <dl className="gets">
                        {[
                          ...gets.slice(0, FEW),
                          ...(rest ? [['Something else', rest] as const] : []),
                        ].map(([more, n]) => (
                          <div key={more}>
                            <dt className="muted">{people(n)}</dt>
                            <dd>{more}</dd>
                          </div>
                        ))}
                      </dl>
                    ) : card.is ? (
                      <dl>
                        {about(card.is).map(([what, text], i) => (
                          <div key={i}>
                            <dt className="muted">{what}</dt>
                            <dd>{text}</dd>
                          </div>
                        ))}
                      </dl>
                    ) : (
                      <p role="status">{card.error ?? 'Looking at who decides it'}</p>
                    )}
                    {!card.error && (
                      <button
                        className="at-btn t-small"
                        aria-label={`${text}: ${one.name}`}
                        disabled={saving}
                        onClick={() =>
                          neverChange(
                            all.flatMap(([{ id, other_records }]) => [id, ...other_records]),
                            !stays,
                          )
                        }
                      >
                        {text}
                      </button>
                    )}
                    {card.is && is.needed && (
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
        {!found.size
          ? 'Nobody in the groups that are on has this name.'
          : found.size > MOST &&
            `And ${(found.size - MOST).toLocaleString('en-US')} more. Search for a name to see them.`}
      </p>
    </>
  )
}

/** Each text once, with how often it is there. The most common one comes first. */
function often(texts: string[]) {
  const found = new Map<string, number>()
  for (const text of texts) found.set(text, (found.get(text) ?? 0) + 1)
  return [...found].sort(([, a], [, b]) => b - a)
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
  return `${gives.name || 'Clothes without a name'}, ${by}${when}`
}
