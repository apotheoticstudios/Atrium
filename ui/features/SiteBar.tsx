import { Arrow, Icon } from '../icons'

export type BarState = {
  /** The site of the page, without the rest of its address. */
  host: string
  back: boolean
  forward: boolean
  loading: boolean
  /** The page cannot be reached. The bar then has the room of the website too. */
  failed: boolean
}
type Press = 'back' | 'forward' | 'reload' | 'stop'

/** The bar above a website. */
export function SiteBar({
  host,
  back,
  forward,
  loading,
  failed,
  press,
}: BarState & { press: (what: Press) => void }) {
  return (
    <>
      <div className="at-sitebar" role="toolbar" aria-label="Page">
        <button
          className="back"
          aria-label="Back"
          title="Back (Alt+Left)"
          disabled={!back}
          onClick={() => press('back')}
        >
          <Arrow />
        </button>
        <button
          aria-label="Forward"
          title="Forward (Alt+Right)"
          disabled={!forward}
          onClick={() => press('forward')}
        >
          <Arrow />
        </button>
        <button
          aria-label={loading ? 'Stop' : 'Reload'}
          title={loading ? 'Stop' : 'Reload (F5)'}
          onClick={() => press(loading ? 'stop' : 'reload')}
        >
          <Icon name={loading ? 'cross' : 'reload'} />
        </button>
        <span className="t-small">{host}</span>
      </div>
      {failed && (
        <div className="at-unreached" role="alert">
          <p className="t-body">Can’t reach {host}.</p>
          <button className="at-btn t-strong" disabled={loading} onClick={() => press('reload')}>
            Try again
          </button>
        </div>
      )}
    </>
  )
}
