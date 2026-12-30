import { useState } from 'react'
import { Icon } from '../icons'
import type { Card, Person, Reason } from '../people'
import type { Mirror, Wardrobe } from './dress'
import { failure } from './failure'

/** How many people the list shows at once. */
const MOST = 100
type Craft = Pick<Wardrobe | Mirror, 'saving' | 'neverChange' | 'person'> & {
  is: { needed: boolean; people: { never: string[] } }
}

/** A long list of people, with a search. A press on a name says who decides how they look. */
export function Everybody({
  lines,
  craft: { is, saving, neverChange, person },
}: {
  lines: [one: Person, name: string, more: string][]
  craft: Craft
}) {
  const [query, setQuery] = useState('')
  const [card, setCard] = useState<{ id: string; is?: Card; error?: string }>()
  const found = lines.filter(([, name, more]) =>
    `${name} ${more}`.toLowerCase().includes(query.toLowerCase()),
  )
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
  if (!lines.length) return null
  return (
    <>
      <label className="at-find">
        <Icon name="search" />
        <input
          className="t-small"
          type="search"
          placeholder="Find somebody"
          aria-label="Find somebody"
          spellCheck={false}
          value={query}
          onChange={(e) => setQuery(e.currentTarget.value)}
        />
      </label>
      {found.length > 0 && (
        <div role="group" aria-label="Everybody">
          <h3 className="t-small">Everybody</h3>
          <ul className="at-facts">
            {found.slice(0, MOST).map(([one, name, more], i) => {
              const isOpen = card?.id === one.id
              const stays = is.people.never.includes(one.id)
              const text = stays ? 'Can change again' : 'Never change'
              return (
                <li key={i}>
                  <button
                    className="at-link t-body"
                    aria-expanded={isOpen}
                    disabled={saving}
                    onClick={() => (isOpen ? setCard(undefined) : void open(one.id))}
                  >
                    <span>{name}</span>
                  </button>
                  <span className="t-small muted">{more}</span>
                  <button
                    className="at-btn t-small quiet"
                    aria-label={`${text}: ${one.name}`}
                    disabled={saving}
                    onClick={() => neverChange([one.id, ...one.other_records], !stays)}
                  >
                    {text}
                  </button>
                  {isOpen && (
                    <div className="card t-small" role="group" aria-label={`About ${one.name}`}>
                      {card.is ? (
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
        </div>
      )}
      <p className="t-small muted" aria-live="polite">
        {!found.length
          ? 'Nobody has this name.'
          : found.length > MOST &&
            `And ${(found.length - MOST).toLocaleString('en-US')} more. Search for a name to see them.`}
      </p>
    </>
  )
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
