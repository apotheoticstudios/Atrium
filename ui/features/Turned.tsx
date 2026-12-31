import { useEffect, useRef, useState, type RefObject } from 'react'
import { Arrow } from '../icons'
import { Tiles } from './Bench'
import { Dialog } from './Dialog'
import { Track } from './Downloads'
import { failure } from './failure'
import { Picture, type Pictures } from './Garments'
import { FRONT, paint, turned, zoomed, type Frame, type View } from './model'

/** The clothes that somebody wants to see from all sides. */
export function Turned({
  pictures,
  next,
}: {
  pictures: Pictures
  /** Loads them as they will be after a build, if that changes them. */
  next?: (of: string) => Load | undefined
}) {
  const { turning, turn } = pictures
  if (!turning) return null
  const close = () => turn!(undefined)
  return <Shown {...turning} pictures={pictures} next={next?.(turning.of)} close={close} />
}
type Load = () => ReturnType<NonNullable<Pictures['model']>>

function Shown({
  of,
  name,
  woman,
  pictures,
  next,
  close,
}: NonNullable<Pictures['turning']> & { pictures: Pictures; next?: Load; close: () => void }) {
  const views = pictures.all.get(of)
  const both = !!views?.men && !!views.women && views.men !== views.women
  // A person has one of them on. If only one was made, it is that one.
  const female = !!views?.women && (woman !== false || !views.men)
  const [now, setNow] = useState<Which>(female ? 'women' : 'men')
  // What was there once stays, so that two of them can be compared without a pause.
  const [open, setOpen] = useState([now])
  const [states, setStates] = useState<Partial<Record<Which, string>>>({})
  const state = states[now]
  const view = useRef(FRONT)
  const frame = useRef<Frame>(undefined)
  const choices = (all: { value: Which; name: string }[], label: string) => (
    <Tiles
      label={label}
      all={all}
      chosen={(value) => value === now}
      press={(value) => {
        const which = value as Which
        setNow(which)
        if (!open.includes(which)) setOpen([...open, which])
      }}
    />
  )
  return (
    <Dialog title={name} className="turned" close={close}>
      <div className="stage">
        {open.map((which) => (
          <Canvas
            key={which}
            shown={which === now}
            name={state ? name : `${name} in 3D. The arrow keys turn it.`}
            ready={states[which] === ''}
            view={view}
            frame={next && frame}
            load={which === 'next' ? next! : () => pictures.model!(of, which === 'women')}
            done={(why) => setStates((old) => ({ ...old, [which]: why }))}
          />
        ))}
        {state !== '' && <Picture of={of} woman={now !== 'men'} pictures={pictures} />}
        {state === undefined && <Track name="Progress" at={undefined} />}
      </div>
      {next
        ? choices(
            [
              { value: female ? 'women' : 'men', name: 'Now' },
              { value: 'next', name: 'After the build' },
            ],
            'When',
          )
        : both &&
          woman !== false &&
          woman !== true &&
          choices(
            [
              { value: 'women', name: 'On women' },
              { value: 'men', name: 'On men' },
            ],
            'Who wears it',
          )}
      <footer>
        <p className="t-small muted" role="status">
          {state === undefined
            ? 'Getting it ready'
            : state || 'Drag it or use the arrows to turn it. Scroll or press + to come closer.'}
        </p>
        <button className="at-btn t-strong" onClick={close}>
          Close
        </button>
      </footer>
    </Dialog>
  )
}

type Which = 'women' | 'men' | 'next'

/** What `turned` takes for this much of the way around. */
const EIGHTH = 25 * Math.PI
const CANNOT = 'This computer cannot show it in 3D, so there is only the picture.'
function Canvas({
  shown,
  name,
  ready,
  view,
  frame,
  load,
  done,
}: {
  shown: boolean
  name: string
  ready: boolean
  /** All that are there turn together. */
  view: RefObject<View>
  /** From the first of them, if they have the same place and size. */
  frame?: RefObject<Frame | undefined>
  load: Load
  /** Says why there is nothing to see, or nothing if all is well. */
  done: (why: string) => void
}) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const draw = useRef<(view: View) => void>(undefined)
  const look = (next: View) => draw.current?.((view.current = next))
  useEffect(() => {
    let here = true
    const box = canvas.current!
    const show = async () => {
      const model = await load()
      if (!here) return
      if ('why' in model) return `It ${model.why}, so there is only the picture.`
      const ready = await paint(box, model, frame)
      if (!here) return
      if (!ready) return CANNOT
      draw.current = ready
      look(view.current)
      return ''
    }
    show()
      .catch((err) => failure(err).message)
      .then((why) => here && done(why!))
    const again = () => look(view.current)
    const lost = () => done(CANNOT)
    addEventListener('resize', again)
    box.addEventListener('webglcontextlost', lost)
    return () => {
      here = false
      box.removeEventListener('webglcontextlost', lost)
      // The memory would otherwise be free only much later.
      box.getContext('webgl2')?.getExtension('WEBGL_lose_context')?.loseContext()
      removeEventListener('resize', again)
    }
  }, [])
  useEffect(() => {
    if (shown) look(view.current)
  }, [shown])
  // Not everybody can drag or use a keyboard. A press is an eighth of the way around.
  const step = (name: string, x: number) => (
    <button aria-label={name} onClick={() => look(turned(view.current, x, 0))}>
      <Arrow />
    </button>
  )
  const stage = (
    <canvas
      ref={canvas}
      hidden={!shown}
      tabIndex={0}
      role="img"
      aria-label={name}
      onPointerDown={(e) => e.currentTarget.setPointerCapture(e.pointerId)}
      onPointerMove={(e) => e.buttons && look(turned(view.current, e.movementX, e.movementY))}
      onDoubleClick={() => look(FRONT)}
      onWheel={({ deltaY, clientX, clientY, currentTarget }) => {
        const { left, top, width, height } = currentTarget.getBoundingClientRect()
        const x = ((clientX - left) / width) * 2 - 1
        const y = 1 - ((clientY - top) / height) * 2
        look(zoomed(view.current, Math.exp(-deltaY * 0.002), [x, y]))
      }}
      onKeyDown={(e) => {
        const now = view.current
        const next = {
          ArrowLeft: () => turned(now, -20, 0),
          ArrowRight: () => turned(now, 20, 0),
          ArrowUp: () => turned(now, 0, -20),
          ArrowDown: () => turned(now, 0, 20),
          '+': () => zoomed(now, 1.25),
          '=': () => zoomed(now, 1.25),
          '-': () => zoomed(now, 0.8),
          Home: () => FRONT,
        }[e.key]
        if (!next || e.ctrlKey || e.metaKey || e.altKey) return
        e.preventDefault()
        look(next())
      }}
    />
  )
  return (
    <>
      {stage}
      {shown && ready && step('Turn left', -EIGHTH)}
      {shown && ready && step('Turn right', EIGHTH)}
    </>
  )
}
