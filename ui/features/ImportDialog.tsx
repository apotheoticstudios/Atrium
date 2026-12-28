import { useEffect, useId, useRef, useState, type FormEvent } from 'react'
import type {
  Choice,
  LibraryApi,
  Metadata,
  Offer,
  Profile,
  Progress,
  Target,
  Wizard,
  Workspace,
} from '../types'
import { Dialog } from './Dialog'
import { failure, type Failure } from './failure'
import { inferMetadata } from './format'
import { Installer } from './Installer'
import type { Assign } from './Library'
import type { Note } from './Notice'

/** Compares names as the library does. */
const key = (text: string) => text.trim().normalize('NFKC').toLowerCase()
/** Without its installer, a mod can still be imported whole. */
const whole = ['SCRIPTED_INSTALLER', 'BAD_INSTALLER']

/** Imports one ZIP file, with the pages of its installer if it has one. */
export function ImportDialog({
  offer,
  part,
  api,
  data,
  profile,
  save,
  refresh,
  assign,
  lock,
  tell,
  next,
  close,
}: {
  offer: Offer
  /** Which one of several files this is, such as "1 of 2". */
  part: string
  api: LibraryApi
  data: Workspace
  profile: Profile
  save: () => Promise<Target>
  refresh: () => Promise<Workspace>
  assign: Assign
  /** Atrium must not close while this is on. */
  lock: (on: boolean) => void
  tell: (note: Note) => void
  next: () => void
  close: () => void
}) {
  const id = useId()
  const [fields, setFields] = useState<Partial<Metadata>>(() => inferMetadata(offer.filename))
  const [to, setTo] = useState(profile.id)
  /** The pages of the installer, null without one, and undefined while Atrium looks for it. */
  const [plan, setPlan] = useState<Wizard | Failure | null>()
  const [tries, setTries] = useState(0)
  const [choices, setChoices] = useState<Choice[]>([])
  const [installing, setInstalling] = useState(false)
  const [progress, setProgress] = useState<Progress>()
  const [cancelling, setCancelling] = useState(false)
  const [error, setError] = useState('')
  const running = useRef(false)

  useEffect(() => {
    const sub = api.progress((update) => {
      if (update.token === offer.token) setProgress((now) => now && update.progress)
    })
    return () => void sub.then((stop) => stop())
  }, [api, offer.token])

  // The profile decides what the installer suggests, so another one starts it again.
  const others = useRef(data.profiles)
  others.current = data.profiles
  const own = to === profile.id
  useEffect(() => {
    let wanted = true
    setPlan(undefined)
    setChoices([])
    void (async () => {
      const other = others.current.find((p) => p.id === to)
      const target = own ? await save() : other ? { id: to, revision: other.revision } : null
      return api.installer(offer.token, target)
    })().then(
      (plan) => wanted && setPlan(plan),
      (err) => wanted && setPlan(failure(err)),
    )
    return () => {
      wanted = false
    }
  }, [api, offer.token, to, own, save, tries])

  const { name = '', version = '' } = fields
  const family = data.variants.filter((v) => key(v.name) === key(name))
  const same = family.find((v) => key(v.version) === key(version))
  // Importing the same file again repairs what the library lost of it.
  const again = same?.archive?.filename === offer.filename && same.archive.bytes === offer.bytes
  const { author = family[0]?.author ?? '', category = family[0]?.category ?? '' } = fields
  const wizard = plan && 'pages' in plan ? plan : undefined
  const refused = plan && 'message' in plan ? plan : undefined
  const script = refused && whole.includes(refused.code ?? '')
  const pages = !!wizard?.pages.length
  const ready = plan !== undefined && (!refused || script)
  const allowed = ready && !!name.trim() && !!version.trim() && (!same || again)

  async function run(choices: Choice[] | null) {
    if (running.current) return
    running.current = true
    lock(true)
    setInstalling(false)
    setError('')
    setProgress({ stage: 'Preparing', done: 0, total: 0, cancellable: true })
    try {
      const details = { name, version, author, category }
      const done = await api.importZip(offer.token, details, choices)
      const { variants } = await refresh()
      const mod = variants.find((v) => v.id === done.variantId)
      if (to && mod) await assign([to], [mod.modId], mod.id)
      const label = mod ? `${mod.name} ${mod.version}` : offer.filename
      if (done.repaired)
        tell({
          kind: 'check',
          title: 'Repaired ' + label,
          text: 'The library had lost or damaged some of its files.',
        })
      else if (done.alreadyImported)
        tell({ kind: 'check', title: 'Already in the library', text: label })
      next()
    } catch (err) {
      const { code, message } = failure(err)
      if (code === 'CANCELLED') return next()
      setError(message)
      setProgress(undefined)
      setCancelling(false)
    } finally {
      running.current = false
      lock(false)
    }
  }
  function submit(e: FormEvent) {
    e.preventDefault()
    if (!allowed || running.current) return
    if (pages) setInstalling(true)
    else void run(wizard ? [] : null)
  }
  if (installing && wizard)
    return (
      <Installer
        api={api}
        token={offer.token}
        title={name.trim()}
        version={version.trim()}
        profile={data.profiles.find((p) => p.id === to)?.name}
        wizard={wizard}
        setWizard={setPlan}
        choices={choices}
        setChoices={setChoices}
        go={() => void run(choices)}
        back={() => setInstalling(false)}
        close={close}
      />
    )

  const field = (
    label: string,
    name: keyof Metadata,
    value: string,
    maxLength: number,
    more: { placeholder?: string; list?: string } = {},
  ) => (
    <>
      <label className="t-small" htmlFor={id + name}>
        {label}
      </label>
      <input
        className="t-body"
        id={id + name}
        maxLength={maxLength}
        autoComplete="off"
        spellCheck={false}
        disabled={!!progress}
        value={value}
        onChange={(e) => setFields({ ...fields, [name]: e.currentTarget.value })}
        {...more}
      />
    </>
  )
  const known = [...new Set(data.variants.map((v) => v.category).filter(Boolean))].sort()
  return (
    <Dialog
      title="Import mod"
      beside={<span className="left t-small muted">{part}</span>}
      className="at-prof at-import"
      locked={!!progress}
      close={close}
    >
      <form noValidate onSubmit={submit}>
        <div className="at-form">
          <span className="label t-small">File</span>
          <span className="zip t-path">{offer.filename}</span>
          {script && (
            <p className="note t-small">
              {refused.code === 'SCRIPTED_INSTALLER'
                ? 'The installer of this mod is a script, which Atrium never runs. '
                : 'Atrium cannot read the installer of this mod. '}
              Some files can end up in the wrong place.
            </p>
          )}
          {field('Name', 'name', name, 64)}
          {field('Version', 'version', version, 40)}
          {family.length > 0 && !same && (
            <p className="note t-small">A new version. {family[0].version} stays in the library.</p>
          )}
          {again && (
            <p className="note t-small">
              The library has this file already. Importing it again repairs it.
            </p>
          )}
          {same && !again && (
            <p className="at-fail2 t-small" role="alert">
              The library already has this version.
            </p>
          )}
          {field('Author', 'author', author, 80, { placeholder: 'Optional' })}
          {field('Category', 'category', category, 40, {
            placeholder: 'Optional',
            list: id + 'known',
          })}
          <datalist id={id + 'known'}>
            {known.map((category) => (
              <option key={category} value={category} />
            ))}
          </datalist>
          <label className="t-small" htmlFor={id + 'to'}>
            Add to
          </label>
          <select
            className="t-body"
            id={id + 'to'}
            disabled={!!progress}
            value={to}
            onChange={(e) => setTo(e.currentTarget.value)}
          >
            <option value="">Library only</option>
            {data.profiles.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
          {(error || (refused && !script)) && (
            <p className="at-fail2 t-small" role="alert">
              {error || refused!.message}
            </p>
          )}
        </div>
        {progress && (
          <div className="work" role="status">
            <span className="t-small">{progress.stage}</span>
            <div className="at-track">
              <i
                style={{
                  width: progress.total ? (progress.done / progress.total) * 100 + '%' : 0,
                }}
              />
            </div>
          </div>
        )}
        <footer>
          <button
            type="button"
            className="at-btn t-strong cancel"
            disabled={!!progress && (cancelling || !progress.cancellable)}
            onClick={() => {
              if (!progress) return close()
              setCancelling(true)
              api.cancel(offer.token).catch(() => setCancelling(false))
            }}
          >
            Cancel
          </button>
          {!progress && (
            <>
              {part && (
                <button type="button" className="at-btn t-strong skip" onClick={next}>
                  Skip
                </button>
              )}
              {refused && !script ? (
                <button
                  type="button"
                  className="at-btn t-strong primary"
                  onClick={() => setTries(tries + 1)}
                >
                  Try again
                </button>
              ) : (
                <button className="at-btn t-strong primary" disabled={!allowed}>
                  {pages ? 'Next' : script ? 'Import all files' : 'Import'}
                </button>
              )}
            </>
          )}
        </footer>
      </form>
    </Dialog>
  )
}
