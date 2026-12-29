import { useEffect, useId, useMemo, useRef, useState, type FormEvent } from 'react'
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
import type { NexusApi } from '../nexus'
import { AT_ONCE, useAhead } from './ahead'
import { categories } from './categories'
import { Bar, Dialog } from './Dialog'
import { failure, type Failure } from './failure'
import { fitting, inferMetadata, isFile, nexusFile, nexusId, sameFile } from './format'
import { Installer } from './Installer'
import type { Assign } from './Library'
import { aboutFile } from './nexus'
import type { Note } from './Notice'

/** Compares names as the library does. */
const key = (text: string) => text.trim().normalize('NFKC').toLowerCase()
/** Without its installer, a mod can still be imported whole. */
const whole = ['SCRIPTED_INSTALLER', 'BAD_INSTALLER']
/** An import does not wait longer than this for what Nexus Mods knows. */
const PATIENCE = 4000
/** Most archives are read before anyone could see how far that is. */
const QUICK = 300

/** Imports archives one after another. The next ones are unpacked in the meantime. */
export function ImportQueue({
  offers,
  at,
  ...props
}: Omit<Parameters<typeof ImportDialog>[0], 'offer' | 'part' | 'after'> & {
  offers: Offer[]
  at: number
}) {
  const left = useMemo(() => offers.slice(at), [offers, at])
  const states = useAhead(props.api, left)
  return (
    <ImportDialog
      key={left[0].token}
      offer={left[0]}
      part={offers.length > 1 ? `${at + 1} of ${offers.length}` : ''}
      after={left.slice(1, AT_ONCE).map(({ token, filename }) => ({
        filename,
        state: states.get(token) ?? 'Waiting',
      }))}
      {...props}
    />
  )
}

/** Imports one ZIP file, with the pages of its installer if it has one. */
function ImportDialog({
  offer,
  part,
  after,
  api,
  nexus,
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
  /** The next ones, and how far they are. */
  after: { filename: string; state: string }[]
  api: LibraryApi
  nexus?: NexusApi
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
  /** What was typed here. */
  const [fields, setFields] = useState<Partial<Metadata>>({})
  // A download knows less about itself than its page does.
  const [about, setAbout] = useState(
    offer.about ?? (offer.nexus && offer.details ? fitting(offer.details) : undefined),
  )
  const [source, setSource] = useState(offer.nexus)
  const [group, setGroup] = useState<string>()
  const [asking, setAsking] = useState(false)
  // An update of a mod that this profile does not have is not meant for it.
  const [to, setTo] = useState(() => {
    const mods = new Map(data.variants.map((v) => [v.id, v.modId]))
    const here = profile.rows.some((row) => mods.get(row.variantId) === offer.as)
    return offer.as && !here ? '' : profile.id
  })
  /** The pages of the installer, null without one, and undefined while Atrium looks for it. */
  const [plan, setPlan] = useState<Wizard | Failure | null>()
  const [tries, setTries] = useState(0)
  const [choices, setChoices] = useState<Choice[]>([])
  const [installing, setInstalling] = useState(false)
  const [progress, setProgress] = useState<Progress>()
  /** How far Atrium is with reading the archive, if that takes longer. */
  const [reading, setReading] = useState<Progress>()
  const [cancelling, setCancelling] = useState(false)
  const [error, setError] = useState('')
  const running = useRef(false)

  useEffect(() => {
    const sub = api.progress((update) => {
      if (update.token !== offer.token) return
      setProgress((now) => now && update.progress)
      setReading((now) => now && update.progress)
    })
    return () => void sub.then((stop) => stop())
  }, [api, offer.token])

  const library = useRef(data.variants)
  library.current = data.variants
  // A ZIP from the website has the number of its mod in its name.
  useEffect(() => {
    const id = offer.nexus?.modId ?? nexusFile(offer.filename)?.id
    if (offer.about || !id || !nexus) return
    let wanted = true
    const stop = () => wanted && setAsking(false)
    const timer = setTimeout(stop, PATIENCE)
    setAsking(true)
    nexus.details(id).then(
      (details) => {
        const found = details.files.filter((file) =>
          offer.nexus
            ? file.fileId === offer.nexus.fileId
            : sameFile(file.filename, offer.filename),
        )
        // Two files from the same minute could both be it.
        const same = found.length === 1 ? found[0] : undefined
        if (wanted) {
          setAbout(aboutFile(details, same))
          if (same) setSource({ modId: id, fileId: same.fileId })
          // Nexus Mods knows which file it is a version of, whatever that was called then.
          const files = details.files.filter((f) => f.groupId && f.groupId === same?.groupId)
          const kin = library.current.find(
            (v) => nexusId(v.archive) === id && files.some((f) => isFile(v.archive, f)),
          )
          setGroup(kin?.modId)
        }
        stop()
      },
      // Without a connection, the name of the file has to do.
      stop,
    )
    return () => {
      wanted = false
      clearTimeout(timer)
    }
  }, [nexus, offer])

  // The profile decides what the installer suggests, so another one starts it again.
  const others = useRef(data.profiles)
  others.current = data.profiles
  const own = to === profile.id
  useEffect(() => {
    let wanted = true
    setPlan(undefined)
    setChoices([])
    const slow = setTimeout(
      () => setReading({ stage: 'Reading archive', done: 0, total: 0, cancellable: true }),
      QUICK,
    )
    const stop = () => {
      clearTimeout(slow)
      setReading(undefined)
    }
    void (async () => {
      const other = others.current.find((p) => p.id === to)
      const target = own ? await save() : other ? { id: to, revision: other.revision } : null
      const plan = await api.installer(offer.token, target)
      if (!plan?.pages.length || !offer.choices?.length) return plan
      // It suggests its own again if the old ones do not fit.
      const old = await api.pages(offer.token, offer.choices).catch(() => null)
      if (old && wanted) setChoices(offer.choices)
      return old ?? plan
    })()
      .catch(failure)
      .then((plan) => {
        if (!wanted) return
        stop()
        setPlan(plan)
      })
    return () => {
      wanted = false
      stop()
    }
  }, [api, offer, to, own, save, tries])

  const inferred = useMemo(() => inferMetadata(offer.filename), [offer.filename])
  // An update goes to the mod that the library has already, whatever that is called there.
  const known = useMemo(() => {
    const id = nexusFile(offer.filename)?.id
    const own = offer.as ?? group
    const same = data.variants.find(({ modId, archive }) => {
      if (own) return modId === own
      if (!id || !archive || nexusId(archive) !== id) return false
      return key(inferMetadata(archive.filename).name) === key(inferred.name)
    })
    return same?.name
  }, [data.variants, offer, group, inferred])
  // Only what nobody knows can be typed in.
  const fixed = about?.version ?? inferred.version
  const version = fixed ?? fields.version ?? '1.0'
  const name = fields.name ?? known ?? about?.name ?? inferred.name
  const family = data.variants.filter((v) => key(v.name) === key(name))
  const same = family.find((v) => key(v.version) === key(version))
  // Importing the same file again repairs what the library lost of it.
  const again = same?.archive?.filename === offer.filename && same.archive.bytes === offer.bytes
  const maker = about?.author || family[0]?.author
  const author = maker || fields.author || ''
  const category = fields.category ?? (family[0]?.category || about?.category || '')
  const wizard = plan && 'pages' in plan ? plan : undefined
  const refused = plan && 'message' in plan ? plan : undefined
  const script = refused && whole.includes(refused.code ?? '')
  const pages = !!wizard?.pages.length
  const ready = plan !== undefined && (!refused || script)
  const work = progress ?? reading
  const allowed = ready && !asking && !!name.trim() && !!version.trim() && (!same || again)

  async function run(choices: Choice[] | null) {
    if (running.current) return
    running.current = true
    lock(true)
    setInstalling(false)
    setError('')
    setProgress({ stage: 'Preparing', done: 0, total: 0, cancellable: true })
    try {
      const details = { name, version, author, category }
      const done = await api.importZip(offer.token, details, choices, source)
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
    more: { placeholder?: string; disabled?: boolean } = {},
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
        value={value}
        onChange={(e) => setFields({ ...fields, [name]: e.currentTarget.value })}
        {...more}
        disabled={!!progress || more.disabled}
      />
    </>
  )
  // The library can have others from before there was a list.
  const unlisted = category && !categories.includes(category) ? [category] : []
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
          {field('Version', 'version', version, 40, { disabled: !!fixed })}
          {family.length > 0 && !same && (
            <p className="note t-small">A new version. {family[0].version} stays in the library.</p>
          )}
          {again && !offer.stored && (
            <p className="note t-small">
              The library has this file already. Importing it again repairs it.
            </p>
          )}
          {offer.stored && ready && !pages && (
            <p className="note t-small">
              This file leaves nothing to choose, so its files go to the same place again.
            </p>
          )}
          {same && !again && (
            <p className="at-fail2 t-small" role="alert">
              The library already has this version. Give this file another name to keep both.
            </p>
          )}
          {field('Author', 'author', author, 80, { placeholder: 'Optional', disabled: !!maker })}
          <label className="t-small" htmlFor={id + 'category'}>
            Category
          </label>
          <select
            className="t-body"
            id={id + 'category'}
            disabled={!!progress}
            value={category}
            onChange={(e) => setFields({ ...fields, category: e.currentTarget.value })}
          >
            <option value="">No category</option>
            {[...unlisted, ...categories].map((name) => (
              <option key={name} value={name}>
                {name}
              </option>
            ))}
          </select>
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
        {work && <Bar {...work} />}
        {after.length > 0 && (
          <ul className="at-after t-small" aria-label="Next files">
            {after.map(({ filename, state }, i) => (
              <li key={i}>
                <span className="t-path">{filename}</span>
                <span>{state}</span>
              </li>
            ))}
          </ul>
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
