import { useEffect, useRef, useState, type Dispatch, type SetStateAction } from 'react'
import type { Desk, Edited } from '../requests'
import type { Target, Variant } from '../types'
import { failure } from './failure'
import { freeName } from './MakeMod'
import type { Note } from './Notice'
import { count, fileName, list } from './words'

const keyOf = (file: Edited) => file.variantId + '/' + file.path

/**
 * Asks about files that somebody changed in the folders of the mods. The library has the original
 * ones again by then, so nothing is lost if nobody answers.
 */
export function useEdited({
  desk,
  free,
  variants,
  save,
  reload,
  show,
}: {
  desk: Desk | undefined
  /** Nothing else is said or done, and neither Skyrim nor a tool runs. */
  free: boolean
  variants: () => Variant[]
  save: () => Promise<Target>
  reload: () => Promise<{ variants: Variant[] }>
  show: Dispatch<SetStateAction<Note | null>>
}) {
  const [files, setFiles] = useState<Edited[]>([])
  const asked = useRef(new Set<string>())
  const settling = useRef(false)
  const question = useRef<Note | null>(null)

  useEffect(() => {
    const sub = desk?.edited((next) => {
      if (settling.current) return
      const there = new Set(next.map(keyOf))
      // One that is changed once more later is a new question.
      asked.current = new Set([...asked.current].filter((key) => there.has(key)))
      setFiles((old) => (JSON.stringify(old) === JSON.stringify(next) ? old : next))
    })
    return () => void sub?.then((stop) => stop())
  }, [desk])

  useEffect(() => {
    // Somebody put the original back.
    if (!files.length) return show((note) => (note === question.current ? null : note))
    if (!free || files.every((file) => asked.current.has(keyOf(file)))) return
    asked.current = new Set(files.map(keyOf))
    const one = files.length === 1
    const settle = async (keep: boolean) => {
      settling.current = true
      show(null)
      try {
        const name = freeName({ kind: 'outside', subject: '' }, variants())
        const target = await save()
        const rest = await desk!.ask('settleEdited', {
          files,
          keep: keep ? { name, target } : null,
        })
        const next = await reload()
        asked.current = new Set()
        setFiles(rest)
        if (keep && next.variants.some((variant) => variant.name === name))
          show({
            kind: 'check',
            title: 'Added ' + name,
            text: `The ${one ? 'change is a mod' : 'changes are mods'} now, which you can turn off.`,
          })
      } catch (err) {
        show({
          kind: 'cross',
          title: keep ? 'Can’t keep the change' : 'Can’t put the original back',
          text: failure(err).message,
          actions: [{ label: 'Try again', go: () => void settle(keep) }],
        })
      } finally {
        settling.current = false
      }
    }
    const mods = new Map(variants().map((variant) => [variant.id, variant.name]))
    const names = [...new Set(files.map((file) => mods.get(file.variantId) ?? ''))].filter(Boolean)
    const word = one ? 'file' : 'files'
    question.current = {
      kind: 'warning',
      title: `${one ? 'A mod file was' : count(files.length, 'mod file') + ' were'} changed`,
      text: `${list(files.map(({ path }) => fileName(path)))} in the ${
        names.length === 1 ? 'folder' : 'folders'
      } of ${list(names)} ${one ? 'is' : 'are'} different now. Which ${one ? 'one' : 'ones'} do you want?`,
      actions: [
        { label: `Keep the changed ${word}`, go: () => void settle(true) },
        { label: `Use the original ${word}`, go: () => void settle(false) },
      ],
      files: files.length > 3 ? files.map(({ path }) => path) : undefined,
    }
    show(question.current)
  }, [free, files, desk, save, reload, show, variants])
}
