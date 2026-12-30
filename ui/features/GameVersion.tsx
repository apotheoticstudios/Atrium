import { useEffect, useState, type KeyboardEvent, type ReactNode } from 'react'
import { useKept } from '../kept'
import type { LaunchState } from '../launcher'
import type { Desk, VersionDownload, VersionFit, VersionState } from '../requests'
import type { Target, Variant } from '../types'
import { Dialog } from './Dialog'
import { failure } from './failure'
import { bytes } from './format'
import { hint } from './Hint'
import { useTask } from './task'
import { count, list } from './words'

const NEWEST = 'newest'
const abouts: Record<string, string> = {
  '1.6.1170': 'Most mods have a file for it',
  '1.6.640': 'Before Creations',
  '1.5.97': 'Before the Anniversary Update',
}
/** How long Steam may take to begin with a part. */
const PATIENCE = 30_000
/** When Steam was last asked for a download or seen at one. It goes on without this window. */
let lastSign = 0

/** What the check found about the mods of the open profile and a version. */
function Fit({
  version,
  ...props
}: { version: string } & Pick<Props, 'desk' | 'save' | 'variants'>) {
  const { desk, save, variants } = props
  const [found, setFound] = useState<{ of: string; fit?: VersionFit; error?: string }>()
  useEffect(() => {
    if (version === NEWEST) return
    let wanted = true
    const take = (next: { fit?: VersionFit; error?: string }) =>
      wanted && setFound({ of: version, ...next })
    save()
      .then((target) => desk.ask('checkVersion', { target, version }))
      .then(
        (fit) => take({ fit }),
        (err) => take({ error: failure(err).message }),
      )
    return () => {
      wanted = false
    }
  }, [version, desk, save])
  if (version === NEWEST)
    return <p className="t-small muted">Atrium can only check the mods after the update</p>
  if (found?.of !== version) return <p className="t-small muted">Checking the mods</p>
  const { fit, error } = found
  if (!fit) return <p className="t-small warning">{error}</p>
  const names = (ids: string[]) =>
    list(
      ids.map((id) => variants.find((v) => v.id === id)?.name ?? id),
      8,
    )
  const { mods, unaided } = fit
  if (!mods.length && !unaided.length)
    return (
      <p className="t-small muted">
        Atrium found no mod in this profile that does not fit {version}
      </p>
    )
  return (
    <>
      {mods.length > 0 && (
        <p className="t-small warning">
          {count(mods.length, 'mod')} of this profile {mods.length > 1 ? 'do' : 'does'} not fit{' '}
          {version}: {names(mods)}
        </p>
      )}
      {unaided.length > 0 && (
        <p className="t-small warning">
          {count(unaided.length, 'mod')} {unaided.length > 1 ? 'need' : 'needs'} the Address Library
          for {version}: {names(unaided)}
        </p>
      )}
    </>
  )
}

const Progress = ({ label, done, total }: { label: string; done: number; total: number }) => (
  <>
    <p className="t-body" role="status">
      {label}
    </p>
    {total > 0 && (
      <div
        className="at-verbar"
        role="progressbar"
        aria-label={label}
        aria-valuenow={Math.round((done / total) * 100)}
      >
        <i style={{ width: (done / total) * 100 + '%' }} />
      </div>
    )}
  </>
)

type Props = {
  desk: Desk
  state: VersionState
  /** Looks at the version again. */
  look: () => Promise<unknown>
  variants: Variant[]
  /** Saves the open profile. */
  save: () => Promise<Target>
  /** Keeps the window open. */
  lock: (on: boolean) => void
  /** Another version is there. */
  changed: () => Promise<LaunchState | null>
  close: () => void
}

/** Changes the version of Skyrim with files that Steam downloads. */
export function VersionDialog(props: Props) {
  const { desk, state, look, lock, changed, close } = props
  const { version, kept, steam, stopped, update } = state
  const task = useTask(desk)
  const { progress } = task
  /** Why a version cannot be picked. */
  const off = (v: string) =>
    v === version
      ? 'Installed'
      : v === NEWEST
        ? !update && 'Steam does not know this copy of Skyrim'
        : kept?.fits && v === kept.from && 'Change back brings it back'
  const [last, setLast] = useKept('version', '')
  const [to, setTo] = useState(() => {
    const all = [last, ...state.choices].filter((v) => v === NEWEST || state.choices.includes(v))
    return all.find((v) => !off(v)) ?? NEWEST
  })
  const newest = to === NEWEST
  const [step, setStep] = useState(0)
  const steps = newest ? ['Version', 'Update'] : ['Version', 'Download', 'Change']
  const atEnd = step === steps.length - 1
  const [download, setDownload] = useState<VersionDownload>()
  const [copied, setCopied] = useState(false)
  /** `lastSign`, or 0 if nobody waits for one. */
  const [sign, setSign] = useState(() => (Date.now() - lastSign < PATIENCE ? lastSign : 0))
  /** Steam was asked for the newest version. `busy` says that it was seen at work since. */
  const [asked, setAsked] = useState<{ from: string | null; busy: boolean }>()
  const [done, setDone] = useState<{ text: string; version: string; skse?: string }>()
  const [error, setError] = useState('')
  const tell = (err: unknown) => setError(failure(err).message)
  const saw = (at = Date.now()) => setSign((lastSign = at))

  // Steam says nothing by itself, so look at its files as long as something depends on them.
  const watching = step > 0 && !done && !progress
  useEffect(() => {
    if (!watching) return
    let timer: ReturnType<typeof setTimeout> | undefined
    let wanted = true
    const again = async () => {
      try {
        if (atEnd) await look()
        else {
          const next = await desk.ask('versionDownload', { version: to })
          if (next.parts.some((part) => part.state === 'downloading')) saw()
          if (wanted) setDownload(next)
        }
      } catch (err) {
        if (wanted) tell(err)
      }
      if (wanted) timer = setTimeout(() => void again(), 1000)
    }
    void again()
    return () => {
      wanted = false
      clearTimeout(timer)
    }
  }, [watching, atEnd, desk, to, look])

  async function finish(text: string, version: string) {
    const next = await changed()
    const check = next?.game?.skse && next.checks.find((c) => c.label === 'SKSE')
    setDone({ text, version, skse: check && check.level !== 'ok' ? check.detail : undefined })
  }
  // Steam never says when it is done. Another version or a pause after work are sure signs.
  useEffect(() => {
    if (!asked || done || !update || !version) return
    if (!update.idle) {
      if (!asked.busy) setAsked({ ...asked, busy: true })
    } else if (version !== asked.from) void finish('Skyrim is now ' + version, version)
    else if (asked.busy) void finish(`Steam is done, and Skyrim is still ${version}`, version)
  }, [asked, done, update, version])

  async function change() {
    setError('')
    lock(true)
    try {
      await task.run(() => desk.ask('changeVersion', { version: to }))
      await finish('Skyrim is now ' + to, to)
    } catch (err) {
      const { code, message } = failure(err)
      setError(code === 'CANCELLED' ? 'Stopped. Nothing was changed.' : message)
      await look()
    }
    lock(false)
  }
  async function fetch() {
    setError('')
    saw()
    try {
      await desk.ask('downloadVersion', { version: to })
    } catch (err) {
      saw(0)
      tell(err)
    }
  }
  async function updateIt() {
    setError('')
    try {
      await desk.ask('updateVersion')
      setAsked({ from: version, busy: false })
    } catch (err) {
      tell(err)
    }
  }
  function leave() {
    // Steam may be done by now.
    if (asked && !done) void changed()
    close()
  }
  function turn(by: number) {
    setError('')
    setStep(step + by)
  }

  function choose() {
    const all = [...new Set([...state.choices, ...(version ? [version] : [])])]
    all.sort((a, b) => b.localeCompare(a, undefined, { numeric: true }))
    all.unshift(NEWEST)
    const pick = (v: string) => {
      setTo(v)
      setLast(v)
      setDownload(undefined)
      setCopied(false)
    }
    function onKeyDown(e: KeyboardEvent<HTMLElement>) {
      const by = { ArrowDown: 1, ArrowUp: -1 }[e.key]
      if (!by) return
      e.preventDefault()
      const open = all.filter((v) => !off(v))
      const next = open[(open.indexOf(to) + by + open.length) % open.length]
      pick(next)
      e.currentTarget.querySelector<HTMLElement>(`[value="${next}"]`)!.focus()
    }
    return (
      <>
        <p className="care t-small">
          Mods are made for certain versions of Skyrim. On another one they can stop working or
          crash the game, so check that yours have a file for the version you pick.
        </p>
        <div role="radiogroup" aria-label="Version" onKeyDown={onKeyDown}>
          {all.map((v) => (
            <button
              key={v}
              className="opt"
              role="radio"
              value={v}
              aria-checked={v === to}
              tabIndex={v === to ? 0 : -1}
              disabled={!!off(v)}
              onClick={() => pick(v)}
            >
              <i className="dot" />
              <span className="t-body">{v === NEWEST ? 'Newest' : v}</span>
              <span className="t-small muted">
                {off(v) || (v === NEWEST ? 'From Steam' : abouts[v])}
              </span>
            </button>
          ))}
        </div>
        <Fit {...props} version={to} />
      </>
    )
  }
  function load() {
    if (!download) return
    const { parts, steam } = download
    const there = parts.filter((part) => part.state === 'done').length
    if (there === parts.length)
      return (
        <p className="t-body" role="status">
          Skyrim {to} is downloaded
        </p>
      )
    const busy = parts.some((part) => part.state === 'downloading')
    if (busy || Date.now() - sign < PATIENCE)
      return (
        <>
          <p className="t-body" role="status">
            {busy ? 'Steam is downloading Skyrim' : 'Waiting for Steam'}
          </p>
          {busy && (
            <p className="t-small muted">
              {there} of {parts.length} parts done
              {download.bytes && `, ${bytes(download.bytes)} in total`}
            </p>
          )}
        </>
      )
    const lines = parts.map((part) => part.command).join('\n')
    return (
      <>
        <p className="t-body">
          Steam downloads Skyrim {to}. Your game stays as it is until the next step.
        </p>
        {!steam ? (
          <p className="say t-small warning">
            <span>Steam has to be open and signed in</span>
            <button
              className="at-use t-small"
              onClick={() => void desk.ask('openSteam', { page: 'main' }).catch(tell)}
            >
              Open Steam
            </button>
          </p>
        ) : (
          sign > 0 && (
            <p className="t-small warning" role="alert">
              Steam did not begin. You have to be signed in to Steam.
            </p>
          )
        )}
        <button
          className="at-btn t-strong primary get"
          disabled={!steam}
          onClick={() => void fetch()}
        >
          Download
        </button>
        <button
          className="at-tool t-small lines"
          onClick={() =>
            void navigator.clipboard.writeText(lines).then(() => setCopied(true), tell)
          }
        >
          {copied ? 'Copied' : 'Copy the lines for the console of Steam'}
        </button>
      </>
    )
  }
  function end() {
    if (done)
      return (
        <>
          <p className="t-body" role="status">
            {done.text}
          </p>
          {done.skse && <p className="t-small warning">SKSE: {done.skse}</p>}
          {newest && <Fit {...props} version={done.version} />}
        </>
      )
    if (progress) return <Progress {...progress} label={progress.stage} />
    if (asked) {
      const { done, total } = update ?? { done: 0, total: 0 }
      const label = asked.busy ? 'Steam is updating Skyrim' : 'Steam is working'
      return <Progress {...{ label, done, total }} />
    }
    const { keeps = 0, needs = 0 } = download ?? {}
    const facts: ReactNode[] = newest
      ? [
          'Steam checks all files of Skyrim and downloads the newest version',
          'Steam keeps Skyrim up to date again',
          'To go back, pick an older version here',
        ]
      : [
          `${version} becomes ${to}`,
          'The files it replaces are kept, so you can change back' +
            (keeps ? `. They take up to ${bytes(keeps)}` : ''),
          needs > 0 && `The change needs up to ${bytes(needs)} on the drive of Skyrim`,
          update && 'Steam only updates Skyrim when you start it there',
        ]
    return (
      <>
        <ul className="facts t-body">
          {facts.filter(Boolean).map((fact, i) => (
            <li key={i}>{fact}</li>
          ))}
        </ul>
        {steam && (
          <p className="say t-small warning">
            <span>Steam has to be closed first</span>
            <button
              className="at-use t-small"
              onClick={() => void desk.ask('openSteam', { page: 'exit' }).catch(tell)}
            >
              Close Steam
            </button>
          </p>
        )}
      </>
    )
  }

  const waits = !newest && step === 1 && !download?.parts.every((part) => part.state === 'done')
  const primary: [label: string, go: () => void, off?: boolean] = done
    ? ['Done', leave]
    : asked
      ? ['Check again', () => void look()]
      : !atEnd
        ? ['Next', () => turn(1), waits]
        : newest
          ? ['Update in Steam', () => void updateIt(), steam]
          : ['Change version', () => void change(), steam || !!stopped]
  const [label, go, disabled] = primary
  return (
    <Dialog title="Change Skyrim version" className="at-ver" locked={!!progress} close={leave}>
      <ol className="steps t-small">
        {steps.map((name, i) => (
          <li
            key={name}
            className={i < step ? 'past' : undefined}
            aria-current={i === step ? 'step' : undefined}
          >
            {name}
          </li>
        ))}
      </ol>
      <div className="pane">
        {atEnd ? end() : step ? load() : choose()}
        {error && (
          <p className="t-small warning" role="alert">
            {error}
          </p>
        )}
      </div>
      <footer>
        {step > 0 && !progress && !asked && !done && (
          <button className="at-btn t-strong quiet back" onClick={() => turn(-1)}>
            Back
          </button>
        )}
        {progress
          ? progress.cancellable && (
              <button
                className="at-btn t-strong quiet cancel"
                disabled={task.stopping}
                onClick={task.stop}
              >
                Cancel
              </button>
            )
          : !done && (
              <button className="at-btn t-strong quiet cancel" onClick={leave}>
                Close
              </button>
            )}
        {!progress && (
          <button
            className="at-btn t-strong primary"
            disabled={disabled}
            {...hint(waits ? 'Waits for the download' : undefined)}
            onClick={go}
          >
            {label}
          </button>
        )}
      </footer>
    </Dialog>
  )
}
