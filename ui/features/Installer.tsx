import { useEffect, useRef, useState, type ReactNode } from 'react'
import { Icon, type IconName } from '../icons'
import type { Choice, InstallerGroup, InstallerOption, LibraryApi, Wizard } from '../types'
import { Dialog } from './Dialog'
import { failure } from './failure'
import { bytes } from './format'
import { hint } from './Hint'
import { count, list as listed } from './words'

const hints: Partial<Record<InstallerGroup['kind'], string>> = {
  exactlyOne: 'Choose one',
  atMostOne: 'Choose one or none',
  atLeastOne: 'Choose at least one',
}
const fixed = (group: InstallerGroup) => group.options.every((option) => option.locked)
const wants = (group: InstallerGroup) => (fixed(group) ? undefined : hints[group.kind])

/** What to know about an option, as signs with words. */
function signs(option: InstallerOption, profile: string | undefined) {
  const found: [IconName, string][] = []
  if (option.kind === 'recommended') found.push(['recommended', 'Recommended by the mod'])
  if (option.fits.length) found.push(['suggested', 'Goes with ' + listed(option.fits)])
  if (option.lacks.length) {
    const lacking = `Needs ${listed(option.lacks)}, which ${profile ?? 'the profile'} does not have`
    found.push(['warning', lacking])
  }
  if (option.kind === 'couldBeUsable') found.push(['warning', 'Can make the game unstable'])
  if (option.kind === 'notUsable') found.push(['cross', 'Does not go with your other choices'])
  if (option.kind === 'required') found.push(['check', 'Always installed'])
  return found
}
const Mark = ({ name }: { name: IconName }) => (
  <span className={'sign ' + name}>
    <Icon name={name} />
  </span>
)
const Said = ({ name, children }: { name: IconName; children: ReactNode }) => (
  <p className="t-small unmet">
    <Mark name={name} />
    <span>{children}</span>
  </p>
)

/** Images can only come from the page itself, so they become a part of it. */
function dataUrl(image: ArrayBuffer) {
  return new Promise<string>((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(reader.result as string)
    reader.onerror = () => reject(reader.error)
    // The browser finds out by itself which kind of image it is.
    reader.readAsDataURL(new Blob([image], { type: 'image/png' }))
  })
}
type Load = (image: string) => Promise<string>
/** Loads each picture once, and only a few at a time, since each of them keeps a thread waiting. */
class Pictures {
  private found = new Map<string, Promise<string>>()
  private waiting: (() => void)[] = []
  private free = 4
  constructor(private read: Load) {}
  load: Load = (image) => {
    let found = this.found.get(image)
    if (!found) {
      found = new Promise((resolve, reject) => {
        this.waiting.push(() => {
          this.free--
          this.read(image)
            .then(resolve, reject)
            .finally(() => {
              this.free++
              this.next()
            })
        })
      })
      this.found.set(image, found)
      this.next()
    }
    return found
  }
  close() {
    this.waiting = []
  }
  private next() {
    if (this.free) this.waiting.shift()?.()
  }
}

function Picture({ load, image, alt }: { load: Load; image: string; alt: string }) {
  const [src, setSrc] = useState<string>()
  useEffect(() => {
    let wanted = true
    setSrc(undefined)
    load(image).then(
      (src) => wanted && setSrc(src),
      () => {
        // Without its picture, an option still has its name and text.
      },
    )
    return () => {
      wanted = false
    }
  }, [load, image])
  // Some mods name pictures that no browser can show, such as DDS files.
  return <img src={src} alt={src ? alt : ''} onError={() => setSrc(undefined)} />
}

/** The pages of a FOMOD installer. The backend decides everything again after every choice. */
export function Installer({
  api,
  token,
  title,
  version,
  profile,
  wizard,
  setWizard,
  choices,
  setChoices,
  go,
  back,
  close,
}: {
  api: LibraryApi
  token: number
  title: string
  version: string
  profile: string | undefined
  wizard: Wizard
  setWizard: (wizard: Wizard) => void
  choices: Choice[]
  setChoices: (choices: Choice[]) => void
  go: () => void
  back: () => void
  close: () => void
}) {
  const { pages } = wizard
  const many = pages.length > 1
  // Several pages end with a summary.
  const last = pages.length - (many ? 0 : 1)
  const [wanted, setPage] = useState(0)
  const at = Math.min(wanted, last)
  const page: Wizard['pages'][number] | undefined = pages[at]
  const [seen, setSeen] = useState(new Set([pages[0].step]))
  const [look, setLook] = useState<string>()
  const [big, setBig] = useState(false)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const main = useRef<HTMLDivElement>(null)
  const asked = useRef(0)
  const [pictures] = useState(() => new Pictures((image) => api.image(token, image).then(dataUrl)))
  // Atrium may still be unpacking the archive for pictures that nobody sees any more.
  useEffect(
    () => () => {
      pictures.close()
      void api.closeInstaller(token)
    },
    [api, token, pictures],
  )
  // The dialog puts the focus on its first button, but the choices matter.
  useEffect(() => {
    const input =
      main.current!.querySelector<HTMLElement>('input:checked:not(:disabled)') ??
      main.current!.querySelector<HTMLElement>('input:not(:disabled)')
    input?.focus()
  }, [])

  function turn(to: number) {
    setPage(to)
    setLook(undefined)
    setBig(false)
    if (pages[to]) setSeen(new Set(seen).add(pages[to].step))
    main.current?.scrollTo?.(0, 0)
  }
  async function choose(step: number, group: number, options: number[]) {
    const before = choices
    const rest = choices.filter((c) => c.step !== step || c.group !== group)
    const next = [...rest, { step, group, options }]
    setChoices(next)
    setError('')
    setBusy(true)
    const request = ++asked.current
    try {
      const pages = await api.pages(token, next)
      if (request === asked.current) setWizard(pages)
    } catch (err) {
      if (request !== asked.current) return
      setChoices(before)
      const { code, message } = failure(err)
      setError(
        code === 'CHANGED_ZIP' || code === 'EXPIRED'
          ? 'This file changed after you opened it. Choose it again.'
          : message,
      )
    } finally {
      if (request === asked.current) setBusy(false)
    }
  }

  const options = page
    ? page.groups.flatMap((group, g) =>
        group.options.map((option, o) => ({ id: g + '.' + o, option, fixed: fixed(group) })),
      )
    : []
  const shown =
    options.find(({ id }) => id === look) ??
    options.find(({ option, fixed }) => option.on && !fixed) ??
    options[0]
  const end = at === last
  const stop = !wizard.files
    ? 'Choose at least one option with files'
    : !wizard.ready
      ? 'A page needs a choice'
      : undefined
  const needs = (groups: InstallerGroup[]) => groups.some((group) => !group.complete)
  return (
    <Dialog
      title={title}
      beside={<span className="t-small muted">{version}</span>}
      className="at-inst"
      close={() => (big ? setBig(false) : back())}
    >
      <div className={'cols' + (many ? '' : ' one') + (page ? '' : ' end')}>
        {many && (
          <nav aria-label="Pages">
            {[...pages, null].map((p, i) => {
              const open = !!p && needs(p.groups)
              return (
                <button
                  key={p?.step ?? 'end'}
                  className="ln"
                  aria-current={i === at ? 'step' : undefined}
                  {...hint(open ? 'Needs a choice' : undefined)}
                  onClick={() => turn(i)}
                >
                  <span>{p ? p.name || `Page ${i + 1}` : 'Summary'}</span>
                  {open ? (
                    <Mark name="warning" />
                  ) : (
                    p && i !== at && seen.has(p.step) && <Mark name="check" />
                  )}
                </button>
              )
            })}
          </nav>
        )}
        <div ref={main} className="main">
          {error && (
            <p className="t-small unmet" role="alert">
              <span className="sign blocked">
                <Icon name="cross" />
              </span>
              <span>{error}</span>
            </p>
          )}
          {wizard.unmet && (at === 0 || !page) && (
            <Said name="warning">This mod asks for {wizard.unmet}. You can import it anyway.</Said>
          )}
          {page?.groups.map((group, g) => (
            <Group
              key={page.step + '.' + g}
              group={group}
              name={`${token}.${page.step}.${g}`}
              load={pictures.load}
              profile={profile}
              look={shown && shown.id.startsWith(g + '.') ? shown.id.slice(2) : undefined}
              setLook={(o) => setLook(g + '.' + o)}
              choose={(options) => void choose(page.step, g, options)}
            />
          ))}
          {!page && (
            <div className="recap">
              {pages.map((p, i) =>
                p.groups.map((group, g) => {
                  const on = group.options.filter((option) => option.on).map(({ name }) => name)
                  return (
                    <button
                      key={p.step + '.' + g}
                      className={'line' + (g ? '' : ' first')}
                      onClick={() => turn(i)}
                    >
                      <span className="t-small muted">{g ? '' : p.name || `Page ${i + 1}`}</span>
                      <span className="t-body">{group.name}</span>
                      <span
                        className={
                          't-strong' + (!group.complete ? ' bad' : on.length ? '' : ' muted')
                        }
                      >
                        {group.complete ? on.join(', ') || 'None' : hints[group.kind]}
                      </span>
                    </button>
                  )
                }),
              )}
            </div>
          )}
          {!page && wizard.missing.length > 0 && (
            <Said name="warning">The mod does not have {listed(wizard.missing, 8)}.</Said>
          )}
        </div>
        {page && (
          <aside className={big && shown?.option.image ? 'big' : ''} aria-live="polite">
            {shown?.option.image && (
              <button
                className="pic"
                {...hint(big ? 'Make smaller' : 'Make larger')}
                onClick={() => setBig(!big)}
              >
                <Picture load={pictures.load} image={shown.option.image} alt={shown.option.name} />
              </button>
            )}
            {shown && (
              <div className="txt">
                <h3 className="t-strong">{shown.option.name}</h3>
                {shown.option.description && <p className="t-body">{shown.option.description}</p>}
                {signs(shown.option, profile).map(([name, text]) => (
                  <p key={text} className="t-small why">
                    <Mark name={name} />
                    <span>{text}</span>
                  </p>
                ))}
              </div>
            )}
          </aside>
        )}
      </div>
      <footer>
        <button className="at-btn t-strong cancel" onClick={close}>
          Cancel
        </button>
        <span className="sum t-small muted" role="status">
          {wizard.files
            ? `${count(wizard.files, 'file')}, ${bytes(wizard.bytes)}`
            : 'These choices install no files.'}
        </span>
        <button className="at-btn t-strong back" onClick={() => (at ? turn(at - 1) : back())}>
          Back
        </button>
        <button
          className="at-btn t-strong primary next"
          disabled={end && (busy || !!stop)}
          {...hint(end ? stop : undefined)}
          onClick={() => (end ? go() : turn(at + 1))}
        >
          {end ? 'Import' : 'Next'}
        </button>
      </footer>
    </Dialog>
  )
}

function Group({
  group,
  name,
  load,
  profile,
  look,
  setLook,
  choose,
}: {
  group: InstallerGroup
  name: string
  load: Load
  profile: string | undefined
  look: string | undefined
  setLook: (option: number) => void
  /** All options of the group that are on. */
  choose: (options: number[]) => void
}) {
  const hint = wants(group)
  const single = group.kind === 'exactlyOne' || group.kind === 'atMostOne'
  const cards = group.options.length > 0 && group.options.every((option) => option.image)
  const on = group.options.flatMap((option, o) => (option.on ? [o] : []))
  return (
    <fieldset className={cards ? 'pics' : ''}>
      <legend>
        <span className="t-strong">{group.name}</span>
        {hint && <span className={'t-small ' + (group.complete ? 'muted' : 'bad')}>{hint}</span>}
      </legend>
      <div className="opts">
        {group.options.map((option, o) => (
          <label
            key={o}
            className={
              'opt' +
              (option.locked ? ' locked' : '') +
              (option.kind === 'notUsable' ? ' no' : '') +
              (look === String(o) ? ' look' : '')
            }
            onPointerEnter={() => setLook(o)}
          >
            {cards && <Picture load={load} image={option.image!} alt="" />}
            <input
              type={single ? 'radio' : 'checkbox'}
              name={name}
              checked={option.on}
              disabled={option.locked}
              onFocus={() => setLook(o)}
              onChange={() =>
                choose(single ? [o] : option.on ? on.filter((i) => i !== o) : [...on, o])
              }
            />
            <span className="name t-body">{option.name}</span>
            <span className="signs">
              {signs(option, profile)
                .filter(([name]) => name !== 'check')
                .map(([name, text]) => (
                  <span
                    key={text}
                    className={'sign ' + name}
                    role="img"
                    aria-label={text}
                    data-hint={text}
                  >
                    <Icon name={name} />
                  </span>
                ))}
            </span>
          </label>
        ))}
        {group.kind === 'atMostOne' && !fixed(group) && (
          <label className="opt">
            <input type="radio" name={name} checked={!on.length} onChange={() => choose([])} />
            <span className="name t-body">None</span>
          </label>
        )}
      </div>
    </fieldset>
  )
}
