import { Icon } from '../icons'
import { Track } from './Downloads'
import { bytes, part, speedOf } from './format'

export type ProgressRow = {
  name: string
  phase:
    | 'opening'
    | 'waiting'
    | 'paused'
    | 'running'
    | 'installing'
    | 'downloaded'
    | 'installed'
    | 'failed'
  done: number
  total: number | null
  /** Bytes a second. */
  speed: number
  /** Why it failed. */
  text: string | null
}

const WORDS = {
  opening: 'Opening',
  waiting: 'Waiting',
  paused: 'Paused',
  installing: 'Installing',
  downloaded: 'Downloaded',
  installed: 'Installed',
}
function wordsOf({ phase, done, total, speed, text }: ProgressRow) {
  if (phase === 'failed') return text ?? 'Failed'
  if (phase !== 'running') return WORDS[phase]
  if (!done) return 'Starting'
  if (total && done >= total) return 'Checking the file'
  return [total ? part(done, total) : bytes(done), speed > 0 && speedOf(speed)]
    .filter(Boolean)
    .join(', ')
}

/** What the downloads of a site do, over its window. The link is how it closes. */
export function Progress({ rows, all }: { rows: ProgressRow[]; all: number }) {
  return (
    <section className="at-progress" aria-label="Downloads">
      {rows.map((row, i) => {
        const { name, phase, done, total } = row
        const far = total ? Math.min(100, (done / total) * 100) : undefined
        const still = phase === 'waiting' || phase === 'paused'
        const at = still ? (far ?? 0) : phase === 'running' ? far : undefined
        const over = ['downloaded', 'installed', 'failed'].includes(phase)
        const words = wordsOf(row)
        return (
          <div key={i} className={'one' + (still ? ' still' : '')}>
            <span className={phase === 'failed' ? 'blocked' : undefined}>
              <Icon name={phase === 'failed' ? 'cross' : over ? 'check' : 'downloads'} />
            </span>
            <b className="t-strong n">{name}</b>
            <span
              className={'t-small muted n' + (phase === 'failed' ? ' why' : '')}
              role="status"
              title={words}
            >
              {words}
            </span>
            {!over && <Track name={name} at={at} />}
          </div>
        )
      })}
      {all > rows.length && (
        <p className="t-small muted">{(all - rows.length).toLocaleString('en-US')} more</p>
      )}
      <a className="x" href="/hide" aria-label="Hide" title="Hide">
        <Icon name="cross" />
      </a>
    </section>
  )
}
