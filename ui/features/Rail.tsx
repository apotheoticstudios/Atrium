import { Icon, type IconName } from '../icons'
import { hint } from './Hint'

export type Worst = { icon: IconName; name: string; color: string }

/** One of the lines at the left of a page that say what the list beside them shows. */
export function RailLine({
  name,
  icon,
  about,
  here,
  quiet = false,
  own = false,
  worst,
  end,
  go,
}: {
  name: string
  /** What kind of thing it is. */
  icon?: IconName
  about?: string
  /** The list shows this one. */
  here: boolean
  quiet?: boolean
  /** The user has changed something in it. */
  own?: boolean
  /** The sign of the worst thing in it. */
  worst?: Worst
  /** What stands at its end, such as a number. */
  end?: string
  go: () => void
}) {
  return (
    <button
      className={'ln' + (quiet ? ' quiet' : '') + (own ? ' own' : '')}
      {...hint(about)}
      aria-current={here}
      onClick={go}
    >
      {icon && <Icon name={icon} className="sign" />}
      <span>{name}</span>
      {worst && (
        <b className={worst.color} data-hint={worst.name}>
          <Icon name={worst.icon} />
          <span className="sr">{worst.name}</span>
        </b>
      )}
      {end && <i>{end}</i>}
    </button>
  )
}
