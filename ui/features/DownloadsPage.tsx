import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type RefObject } from 'react'
import { Icon } from '../icons'
import type { Load, NexusApi, Speed } from '../nexus'
import type { Variant } from '../types'
import { Confirm, Menu, menuAt, type Item, type MenuAt } from './Dialog'
import { again, siteOnly, Track } from './Downloads'
import { Empty } from './Empty'
import { failure } from './failure'
import { bytes, nexusId, part, sameFile, speedOf } from './format'
import { hint } from './Hint'
import { Lines } from './Lines'
import { useList, type Column } from './List'
import { going, SIGN_IN, type Nexus } from './nexus'
import { Tool } from './Toolbar'
import { hour, lasted, moment, when } from './words'

/** A download that is over, with what it is now. */
type Past = {
  load: Load
  name: string
  status: string
  /** Why it failed. */
  why?: string
  /** Its file is still there and not in the library. */
  fresh: boolean
  /** The version in the library that came from it. */
  own?: Variant
  action: 'Install' | 'Update' | 'Reinstall' | 'Try again' | 'Download'
}

const columns: Column<Past>[] = [
  { label: 'Name', find: 'Search past downloads', value: (past) => past.name },
  { label: 'Version', grow: true, value: (past) => past.load.version },
  { label: 'Size', grow: true, value: (past) => past.load.total ?? undefined },
  { label: 'Date', grow: true, value: (past) => past.load.at ?? undefined },
  { label: 'Status', grow: true, value: (past) => past.status },
  { label: '', name: 'Actions' },
]
const text = (past: Past) => past.name
const left = (bytes: number, speed: number) =>
  speed && bytes ? lasted(Math.max(1, bytes / speed) * 1000) + ' left' : ''
function dayOf(at: number) {
  const day = new Date(at).toDateString()
  if (day === new Date().toDateString()) return 'Today ' + hour(at)
  const before = new Date()
  before.setDate(before.getDate() - 1)
  return day === before.toDateString() ? 'Yesterday' : when(at)
}

/** Finds the version that came from a download, without a look at every version for each. */
function finder(variants: Variant[]) {
  const known = new Map<string, Variant>()
  const others: Variant[] = []
  for (const v of variants) {
    const { modId, fileId } = v.archive?.nexus ?? {}
    if (fileId) known.set(`${modId}-${fileId}`, v)
    else if (v.archive) others.push(v)
  }
  return ({ modId, fileId, filename, site }: Load) =>
    site
      ? others.find((v) => v.page === site.page && v.archive!.filename === filename)
      : (known.get(`${modId}-${fileId}`) ??
        others.find((v) => nexusId(v.archive) === modId && sameFile(v.archive!.filename, filename)))
}

/** What Atrium downloads, how fast, and everything that it downloaded before. */
export function Downloads({
  nexus,
  variants,
  reinstall,
  show,
  browse,
}: {
  nexus: Nexus
  variants: Variant[]
  /** Opens the stored files of these versions again. */
  reinstall: (ids: string[]) => Promise<void>
  /** Opens a mod in the library. */
  show: (modId: string) => void
  browse: () => void
}) {
  const { loads, lost, account, api, act } = nexus
  const [asked, setAsked] = useState<Past>()
  const [menu, setMenu] = useState<{ at: MenuAt; label: string; items: (Item | null)[] }>()
  const field = useRef<HTMLInputElement>(null)
  const table = useRef<HTMLDivElement>(null)
  const active = useMemo(() => loads?.filter(going) ?? [], [loads])
  const past = useMemo(() => {
    const find = finder(variants)
    const all = loads?.filter((load) => !going(load)) ?? []
    return all
      .sort((a, b) => (b.at ?? Infinity) - (a.at ?? Infinity) || 0)
      .map((load): Past => {
        const about = { load, name: nexus.name(load), fresh: false }
        const here = load.state === 'finished'
        if (load.state === 'failed' || (here && load.error))
          return {
            ...about,
            ...{ status: 'Failed', why: load.error?.message, fresh: here, action: 'Try again' },
          }
        if (load.state === 'cancelled') return { ...about, status: 'Cancelled', action: 'Download' }
        if (load.collection)
          return load.state === 'finished'
            ? { ...about, status: 'New', fresh: true, action: 'Install' }
            : { ...about, status: 'Added', action: 'Download' }
        // The next version of a file on another site can have the same name.
        const own = load.site && here ? undefined : find(load)
        if (own) return { ...about, own, status: 'In library', action: 'Reinstall' }
        if (load.state === 'imported')
          return { ...about, status: 'Not in library', action: 'Download' }
        const old = nexus.replaces(load, variants)
        return old
          ? { ...about, status: 'Newer than ' + old.version, fresh: true, action: 'Update' }
          : { ...about, status: 'New', fresh: true, action: 'Install' }
      })
    // The names and what is newer come from there.
  }, [loads, variants, nexus.sources])
  const list = useList('downloads', columns, past, text, 'downloads')
  const heights = useMemo(() => list.shown.map(() => 32), [list.shown])
  if (!api) return <Empty text="Open the desktop app to download mods." />

  const fresh = past.filter((one) => one.fresh).length
  const good = past.filter((one) => one.fresh && one.status !== 'Failed').length
  // The window of a site does not pause.
  const own = active.filter((load) => !load.outside)
  const stopped = own.length > 0 && own.every((load) => load.state === 'paused')
  const free = account === null || account?.premium === false

  /** Whether only the website can start this one. */
  const outside = ({ load, action }: Past) =>
    !load.collection &&
    !load.site &&
    (action === 'Download' || action === 'Try again') &&
    (free || siteOnly(load))
  function next(one: Past) {
    const { load, own, action } = one
    if (load.site && !own) {
      // A damaged file stays damaged.
      if (one.fresh && load.error?.code !== 'DAMAGED') void act({ type: 'offer', id: load.id })
      else void nexus.sites.openPage(load.site.page)
    } else if (outside(one)) void nexus.visit(load.modId, load.fileId)
    else if (action === 'Reinstall') void reinstall([own!.id])
    else if (action === 'Try again') void act({ type: 'resume', id: load.id })
    else void act(again(load))
  }
  /** Keeps the focus near a row that goes away. */
  async function drop({ load }: Past) {
    const rows = [...table.current!.querySelectorAll<HTMLElement>('.at-mod')]
    const at = rows.findIndex((row) => row.dataset.load === load.id)
    const near = (rows[at + 1] ?? rows[at - 1])?.querySelector<HTMLElement>('.sq')
    if (await act({ type: 'remove', id: load.id })) (near ?? field.current)?.focus()
  }
  const cross = (one: Past) => (one.fresh ? setAsked(one) : void drop(one))
  async function clear() {
    // These have a file, but the library has it too.
    const spare = past.filter(({ own, load }) => own && load.state === 'finished')
    for (const { load } of spare) await act({ type: 'remove', id: load.id })
    if (await act({ type: 'clear' })) field.current?.focus()
  }
  function open(e: Parameters<typeof menuAt>[0], row: HTMLElement, one: Past) {
    const { load, own } = one
    const file = load.state === 'finished'
    setMenu({
      at: menuAt(e, row, row.querySelector<HTMLElement>('button')!),
      label: one.name,
      items: [
        load.site
          ? { label: 'Open page', go: () => void nexus.sites.openPage(load.site!.page) }
          : {
              label: 'Nexus page',
              disabled: !!load.collection,
              title: load.collection ? 'Collections shows it' : undefined,
              go: () => void nexus.visit(load.modId),
            },
        {
          label: 'Show in library',
          disabled: !own,
          title: own ? undefined : 'It is not in the library',
          go: () => show(own!.modId),
        },
        {
          label: 'Show file',
          disabled: !file,
          title: file ? undefined : 'Atrium has no file of it any more',
          go: () => void act({ type: 'openFolder', id: load.id }),
        },
        null,
        {
          label: 'Remove from list',
          disabled: one.fresh,
          title: one.fresh ? 'Delete the file first' : undefined,
          go: () => void drop(one),
        },
      ],
    })
  }

  return (
    <div className="at-dls" aria-busy={!loads && !lost}>
      <div className="at-tools" role="toolbar" aria-label="Downloads">
        <div>
          {good > 1 && (
            <button
              className="at-tool t-small primary"
              onClick={() => void act({ type: 'importAll' })}
            >
              Install all {good}
            </button>
          )}
          <Tool
            className="pause"
            disabled={!own.length}
            onClick={() => void act({ type: 'pauseAll', on: !stopped })}
          >
            {stopped ? 'Resume all' : 'Pause all'}
          </Tool>
          <Tool
            title="Removes all downloads that are done. Files that are not in the library yet stay"
            disabled={past.length === fresh}
            onClick={() => void clear()}
          >
            Clear list
          </Tool>
          <Tool
            title="Opens the folder that has the files"
            onClick={() => void act({ type: 'openFolder', id: null })}
          >
            Open folder
          </Tool>
          {nexus.sites.list.length > 0 && (
            <button
              className="at-tool t-small"
              aria-haspopup="menu"
              onClick={(e) =>
                setMenu({
                  at: { anchor: e.currentTarget },
                  label: 'Open site',
                  items: nexus.sites.list.map(({ host, name }) => ({
                    label: name,
                    title: name === host ? undefined : host,
                    go: () => void nexus.sites.open(host),
                  })),
                })
              }
            >
              Open site
            </button>
          )}
        </div>
        <Link api={api} field={field} off={account === null ? SIGN_IN : undefined} />
      </div>
      {lost ? (
        <div className="empty at-off" role="alert">
          <p className="t-body">{lost}</p>
          <div className="row">
            <button className="at-btn t-strong" onClick={() => void nexus.start()}>
              Try again
            </button>
          </div>
        </div>
      ) : (
        loads &&
        !loads.length && (
          <div className="empty at-off">
            <p className="t-body">No downloads yet.</p>
            <div className="row">
              <button className="at-btn t-strong primary" onClick={browse}>
                Browse
              </button>
            </div>
          </div>
        )
      )}
      {!lost && !!loads?.length && <Now nexus={nexus} api={api} active={active} />}
      {!lost && past.length > 0 && (
        <div
          ref={table}
          role="table"
          aria-label="Past downloads"
          aria-rowcount={list.shown.length + 1}
          className="at-sheet table at-mods at-dlist"
          style={list.style}
        >
          {list.head}
          <Lines heights={heights}>
            {(at, placed) => {
              const one = list.shown[at]
              return (
                <div
                  {...placed}
                  key={one.load.id}
                  role="row"
                  aria-rowindex={at + 2}
                  className="at-mod"
                  data-load={one.load.id}
                  onContextMenu={(e) => {
                    e.preventDefault()
                    open(e, e.currentTarget, one)
                  }}
                >
                  <Cells one={one} />
                  <span role="cell" className="acts">
                    <button
                      className={
                        (['Reinstall', 'Download'].includes(one.action) ? 'at-tool' : 'at-use') +
                        ' t-small'
                      }
                      aria-label={`${one.action} ${one.name}`}
                      {...hint(
                        outside(one)
                          ? 'Opens its page on Nexus Mods'
                          : one.load.site && !one.own && !one.fresh
                            ? 'Opens its page'
                            : one.action === 'Reinstall'
                              ? 'Install it again, for example with other choices'
                              : undefined,
                      )}
                      onClick={() => next(one)}
                    >
                      {one.action}
                    </button>
                    <button
                      className="sq"
                      aria-label={(one.fresh ? 'Delete file: ' : 'Remove from list: ') + one.name}
                      data-hint={one.fresh ? 'Delete file' : 'Remove from list'}
                      onClick={() => cross(one)}
                    >
                      <Icon name="cross" />
                    </button>
                  </span>
                </div>
              )
            }}
          </Lines>
          {!list.shown.length && <p className="at-none t-small">No downloads match.</p>}
        </div>
      )}
      {menu && <Menu {...menu} id="at-dlmenu" close={() => setMenu(undefined)} />}
      {asked && (
        <Confirm
          title={`Delete ${[asked.name, asked.load.version].filter(Boolean).join(' ')}?`}
          action="Delete"
          close={() => setAsked(undefined)}
          go={() => {
            setAsked(undefined)
            void drop(asked)
          }}
        >
          It is not in the library yet.
        </Confirm>
      )}
    </div>
  )
}

function Cells({ one: { load, name, status, why } }: { one: Past }) {
  const at = load.at && load.at * 1000
  return (
    <>
      <span role="cell" className="name t-strong" data-hint={load.filename || name}>
        {name}
      </span>
      <span role="cell" className="t-small muted" data-hint={load.version}>
        {load.version}
      </span>
      <span role="cell" className="t-small muted">
        {load.total ? bytes(load.total) : ''}
      </span>
      <span role="cell" className="t-small muted" data-hint={at ? moment(at) : undefined}>
        {at ? dayOf(at) : ''}
      </span>
      <span
        role="cell"
        className={
          't-small st' +
          (status === 'Failed'
            ? ' bad'
            : / library$|^(Added|Cancelled)/.test(status)
              ? ' muted'
              : '')
        }
        {...(why ? hint(why) : { 'data-hint': status })}
      >
        {status === 'Failed' && (
          <span className="ic">
            <Icon name="cross" />
          </span>
        )}
        <span>{status}</span>
      </span>
    </>
  )
}

/** Takes a link of the button on the website. */
function Link({
  api,
  field,
  off,
}: {
  api: NexusApi
  field: RefObject<HTMLInputElement | null>
  off: string | undefined
}) {
  const [link, setLink] = useState('')
  const [error, setError] = useState('')
  const [sending, setSending] = useState(false)
  async function send(text: string) {
    if (!text.trim() || sending) return
    setSending(true)
    setError('')
    try {
      await api.act({ type: 'openLink', link: text })
      setLink('')
    } catch (err) {
      setError(failure(err).message)
    }
    setSending(false)
  }
  return (
    <>
      <input
        ref={field}
        className={'link t-small' + (error ? ' bad' : '')}
        type="text"
        placeholder="Paste a download link"
        aria-label="Paste a download link from Nexus Mods"
        aria-invalid={!!error}
        {...hint(error || (off ?? 'From “Mod manager download” on the website'))}
        autoComplete="off"
        spellCheck={false}
        disabled={!!off}
        value={link}
        onChange={(e) => {
          setLink(e.currentTarget.value)
          setError('')
        }}
        onKeyDown={(e) => {
          if (e.key === 'Enter') void send(link)
        }}
        onPaste={(e) => {
          const text = e.clipboardData.getData('text')
          // Anything else could be one part of an address.
          if (!/^\s*nxm:/i.test(text)) return
          e.preventDefault()
          setLink(text.trim())
          void send(text)
        }}
      />
      <span className="sr" role="alert">
        {error}
      </span>
    </>
  )
}

/** The speed, and what is on its way. The desktop measures it, also while no page asks. */
function Now({ nexus, api, active }: { nexus: Nexus; api: NexusApi; active: Load[] }) {
  const [speed, setSpeed] = useState<Speed>({ seconds: [], running: [] })
  const box = useRef<HTMLElement>(null)
  const live = active.some((load) => load.state !== 'paused')
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined
    let wanted = true
    const look = async () => {
      const next = await api.speed().catch(() => undefined)
      if (!wanted) return
      if (next) setSpeed(next)
      // After the last download, the line still has to run out.
      if (live || next?.seconds.some(Boolean)) timer = setTimeout(() => void look(), 1000)
    }
    void look()
    return () => {
      wanted = false
      clearTimeout(timer)
    }
  }, [api, live])
  const far = new Map(speed.running.map((one) => [one.id, one]))
  const all = active.map((load) => ({ load, ...load, ...far.get(load.id) }))
  const going = all.filter(({ load }) => load.state !== 'paused')
  const waiting = going.filter(({ load, total }) => !total && !load.outside).length
  const sized = going.filter(({ total }) => total)
  const sum = (pick: (one: (typeof all)[number]) => number) =>
    sized.reduce((sum, one) => sum + pick(one), 0)
  const [done, total] = [sum((one) => one.done), sum((one) => one.total!)]
  const rate = speed.running.reduce((sum, one) => sum + one.speed, 0)
  async function cancel(id: string, row: Element) {
    const next = (row.nextElementSibling ?? row.previousElementSibling) as HTMLElement | null
    if (!(await nexus.act({ type: 'remove', id }))) return
    const near = next?.querySelector<HTMLElement>('.sq:last-child') ?? box.current
    near?.focus()
  }
  return (
    <section ref={box} tabIndex={-1} className="at-sheet at-now" aria-label="Downloading">
      <div className="top">
        <div className="fig">
          <b className="rate t-title">
            {sized.length || rate
              ? speedOf(rate)
              : going.length
                ? 'Starting'
                : active.length
                  ? 'Paused'
                  : 'No downloads'}
          </b>
          <span className="eta t-small muted">
            {/* Nexus Mods only says how large a file is once it is its turn, and a site never. */}
            {waiting
              ? `${waiting.toLocaleString('en-US')} waiting`
              : sized.length === going.length && left(total - done, rate)}
          </span>
          <span className="sum t-small muted">{total > 0 && part(done, total)}</span>
        </div>
        <Graph seconds={speed.seconds} />
      </div>
      {all.length > 0 && (
        <ul className="at-active">
          {all.map(({ load, done, total, speed = 0 }) => {
            const name = nexus.name(load)
            const paused = load.state === 'paused'
            const runs = load.state === 'running'
            return (
              <li
                key={load.id}
                data-load={load.id}
                className={runs ? 'run' : paused ? 'stop' : 'wait'}
              >
                <span
                  className="t-strong n"
                  data-hint={[name, load.version].filter(Boolean).join(' ')}
                >
                  {name}
                </span>
                <Track
                  at={total ? (done / total) * 100 : load.outside ? undefined : 0}
                  name={name}
                />
                <span className="t-small muted">
                  {total ? part(done, total) : done ? bytes(done) : ''}
                </span>
                <span className="t-small muted" {...hint(runs ? load.error?.message : undefined)}>
                  {paused
                    ? 'Paused'
                    : !runs
                      ? 'Waiting'
                      : load.error
                        ? 'Retrying'
                        : !total && !(load.outside && done)
                          ? 'Starting'
                          : !total || done < total
                            ? speedOf(speed)
                            : 'Checking'}
                </span>
                <span className="t-small muted">{runs && total && left(total - done, speed)}</span>
                {load.outside ? (
                  <span />
                ) : (
                  <button
                    className="sq"
                    aria-label={(paused ? 'Resume ' : 'Pause ') + name}
                    data-hint={paused ? 'Resume' : 'Pause'}
                    onClick={() =>
                      void nexus.act({ type: paused ? 'resume' : 'pause', id: load.id })
                    }
                  >
                    <Icon name={paused ? 'run' : 'pause'} />
                  </button>
                )}
                <button
                  className="sq"
                  aria-label={'Cancel ' + name}
                  data-hint="Cancel"
                  onClick={(e) => void cancel(load.id, e.currentTarget.closest('li')!)}
                >
                  <Icon name="cross" />
                </button>
              </li>
            )
          })}
        </ul>
      )}
    </section>
  )
}

const MB = 1024 * 1024
const SPAN = 300
/** The next round number of MB a second. */
const round = (most: number) =>
  [1, 2, 4, 6, 10, 20, 40, 60, 80, 100, 120, 160, 200, 300, 400, 600, 1000, 2000].find(
    (n) => n * MB >= most,
  ) ?? Math.ceil(most / MB)
const ago = (s: number) =>
  s < 1
    ? 'Now'
    : s < 60
      ? `${s} s ago`
      : `${Math.floor(s / 60)} min${s % 60 ? ` ${s % 60} s` : ''} ago`

/** One number for each of the last 300 seconds. The pointer or the arrow keys read one of them. */
function Graph({ seconds }: { seconds: number[] }) {
  const [on, setOn] = useState<number>()
  // It stays with its second while that moves on.
  useEffect(() => setOn((on) => on && on - 1), [seconds])
  const line = seconds.length ? seconds : Array<number>(SPAN).fill(0)
  const top = round(Math.max(...line))
  // The height is the one in the style sheet, and the width stretches.
  const y = (n: number) => 95 - (93 * n) / (top * MB)
  const points = line.map((n, i) => `${i} ${y(n).toFixed(1)}`).join('L')
  const last = SPAN - 1
  const at = on ?? last
  const x = (at / last) * 100 + '%'
  function onKeyDown(e: KeyboardEvent) {
    const step = { ArrowLeft: -5, ArrowRight: 5 }[e.key]
    if (step) setOn(Math.max(0, Math.min(last, at + step)))
    else if (e.key === 'Escape') setOn(undefined)
    else return
    e.preventDefault()
  }
  return (
    <div className="g t-small">
      <div
        className="at-plot"
        role="slider"
        tabIndex={0}
        aria-label="Download speed in the last 5 minutes"
        aria-valuemin={0}
        aria-valuemax={last}
        aria-valuenow={at}
        aria-valuetext={`${speedOf(line[at])}, ${ago(last - at)}`}
        onPointerMove={(e) => {
          const { left, width } = e.currentTarget.getBoundingClientRect()
          const part = (e.clientX - left) / (width || 1)
          setOn(Math.max(0, Math.min(last, Math.round(part * last))))
        }}
        onPointerLeave={() => setOn(undefined)}
        onBlur={() => setOn(undefined)}
        onKeyDown={onKeyDown}
      >
        <svg viewBox={`0 0 ${last} 96`} preserveAspectRatio="none" aria-hidden="true">
          <path className="fill" d={`M0 96L${points}L${last} 96Z`} />
          <path className="line" d={'M' + points} />
        </svg>
        {on !== undefined && (
          <>
            <i className="cur" style={{ left: x }} />
            <i className="dot" style={{ left: x, top: y(line[on]) }} />
            <div className={'tip t-small' + (on > last / 2 ? ' before' : '')} style={{ left: x }}>
              <b>{speedOf(line[on])}</b>
              <span className="muted">{ago(last - on)}</span>
            </div>
          </>
        )}
      </div>
      <div className="ys" aria-hidden="true">
        <span className="y">{top} MB/s</span>
        <span className="y">{top / 2}</span>
      </div>
      <div className="xs" aria-hidden="true">
        <span>5 min ago</span>
        <span>Now</span>
      </div>
    </div>
  )
}
