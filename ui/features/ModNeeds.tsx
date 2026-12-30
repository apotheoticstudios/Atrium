import { useEffect, useId, useState, type FormEvent } from 'react'
import { Icon } from '../icons'
import type { Need, Needs, ProblemsApi } from '../problems'
import type { Variant } from '../types'
import { failure } from './failure'
import { Quick } from './Downloads'
import { nexusId, pageId } from './format'
import { hint } from './Hint'
import type { Nexus } from './nexus'

/** What a mod needs. The person can add to what its page on Nexus Mods says. */
export function ModNeeds({
  api,
  nexus,
  mod,
  variants,
  changed,
}: {
  api: ProblemsApi | undefined
  nexus: Nexus
  mod: Variant
  variants: Variant[]
  /** Called after a change. */
  changed: () => void
}) {
  const id = useId()
  const [needs, setNeeds] = useState<Needs>()
  const [error, setError] = useState('')
  const [text, setText] = useState('')
  const [busy, setBusy] = useState(false)
  useEffect(() => {
    let wanted = true
    api?.needs().then(
      (all) => wanted && setNeeds(all[mod.modId] ?? { own: [], page: [] }),
      (err) => wanted && setError(failure(err).message),
    )
    return () => {
      wanted = false
    }
  }, [api, mod.modId])

  // The newest name of each mod comes first.
  const others = new Map<string, string>()
  for (const { modId, name } of variants)
    if (modId !== mod.modId && !others.has(name.toLowerCase()))
      others.set(name.toLowerCase(), modId)
  const here = new Set(variants.map((v) => nexusId(v.archive)))
  const page = pageId(text)
  const other = others.get(text.trim().toLowerCase())
  async function save(own: Need[]) {
    setBusy(true)
    setError('')
    try {
      await api!.setNeeds(mod.modId, own)
      // The library fills in the names.
      setNeeds((await api!.needs())[mod.modId] ?? { own: [], page: [] })
      changed()
      return true
    } catch (err) {
      setError(failure(err).message)
      return false
    } finally {
      setBusy(false)
    }
  }
  async function add(e: FormEvent) {
    e.preventDefault()
    if (busy || !needs || (!page && !other)) return
    const same = (need: Need) => (page ? need.nexusMod === page : need.modId === other)
    if (needs.own.some(same)) return setText('')
    setBusy(true)
    // Without a connection, its number has to do.
    const name = page && (await nexus.api?.details(page).catch(() => undefined))?.mod.name
    const need = {
      modId: page ? null : other!,
      nexusMod: page ?? null,
      name: name || '',
      note: '',
      optional: false,
    }
    if (await save([...needs.own, need])) setText('')
  }
  if (!needs) return <p className="t-small muted">{error || 'Reading'}</p>
  const line = (need: Need, own: boolean, i: number) => (
    <li key={(own ? 'own' : 'page') + i}>
      <b className="t-strong" data-hint={need.name}>
        {need.name}
      </b>
      <span className="t-small muted" data-hint={need.note}>
        {need.note}
      </span>
      {own ? (
        <button
          className="at-tool x"
          aria-label={'Remove ' + need.name}
          {...hint('Remove')}
          disabled={busy}
          onClick={() => void save(needs.own.filter((other) => other !== need))}
        >
          <Icon name="cross" />
        </button>
      ) : (
        <span className="t-small muted">
          {need.optional
            ? 'Optional'
            : need.check
              ? 'Check this one'
              : need.choice == null
                ? 'Required'
                : 'One is enough'}
        </span>
      )}
      {!!need.nexusMod && !here.has(need.nexusMod) && nexus.api && (
        <Quick nexus={nexus} id={need.nexusMod} name={need.name} />
      )}
    </li>
  )
  return (
    <>
      <form className="at-form" onSubmit={(e) => void add(e)}>
        <label className="t-small" htmlFor={id}>
          Needs
        </label>
        <div className="at-pick">
          <input
            className="t-body"
            id={id}
            list={id + 'mods'}
            placeholder="Mod in the library, or a link"
            autoComplete="off"
            spellCheck={false}
            value={text}
            onChange={(e) => setText(e.currentTarget.value)}
          />
          <button
            className="at-tool t-small"
            disabled={busy || (!page && !other)}
            {...hint(
              page || other ? undefined : 'Pick a mod of the library or paste a Nexus Mods link',
            )}
          >
            Add
          </button>
        </div>
        <datalist id={id + 'mods'}>
          {[...others.values()].map((modId) => (
            <option key={modId} value={variants.find((v) => v.modId === modId)!.name} />
          ))}
        </datalist>
        {error && (
          <p className="at-fail2 t-small" role="alert">
            {error}
          </p>
        )}
      </form>
      <ul className="at-facts">
        {needs.own.map((need, i) => line(need, true, i))}
        {/* Its page lists them. What everybody needs comes first. */}
        {[...needs.page]
          .sort((a, b) => Number(a.optional) - Number(b.optional))
          .map((need, i) => line(need, false, i))}
        {!needs.own.length && !needs.page.length && (
          <li className="t-small muted">Nothing is known.</li>
        )}
      </ul>
    </>
  )
}
