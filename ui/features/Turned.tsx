import { useEffect, useRef, useState } from 'react'
import { Arrow } from '../icons'
import { Tiles } from './Bench'
import { Dialog } from './Dialog'
import { Track } from './Downloads'
import { failure } from './failure'
import { Picture, type Pictures } from './Garments'
import { FRONT, paint, turned, zoomed, type View } from './model'

/** The clothes that somebody wants to see from all sides. */
export function Turned({ pictures }: { pictures: Pictures }) {
  const { turning, turn } = pictures
  return turning ? <Shown {...turning} pictures={pictures} close={() => turn!(undefined)} /> : null
}

function Shown({
  of,
  name,
  woman,
  pictures,
  close,
}: NonNullable<Pictures['turning']> & { pictures: Pictures; close: () => void }) {
  const views = pictures.all.get(of)
  const both = !!views?.men && !!views.women && views.men !== views.women
  // A person has one of them on. If only one was made, it is that one.
  const [female, setFemale] = useState(!!views?.women && (woman !== false || !views.men))
  const [state, setState] = useState<string>()
  return (
    <Dialog title={name} className="turned" close={close}>
      <div className="stage">
        <Canvas
          key={String(female)}
          name={state ? name : `${name} in 3D. The arrow keys turn it.`}
          ready={state === ''}
          load={() => pictures.model!(of, female)}
          done={setState}
        />
        {state !== '' && <Picture of={of} woman={female} pictures={pictures} />}
        {state === undefined && <Track name="Progress" at={undefined} />}
      </div>
      {both && woman !== false && woman !== true && (
        <Tiles
          label="Who wears it"
          all={[
            { value: 'women', name: 'On women' },
            { value: 'men', name: 'On men' },
          ]}
          chosen={(value) => (value === 'women') === female}
          press={(value) => {
            setState(undefined)
            setFemale(value === 'women')
          }}
        />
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

/** What `turned` takes for this much of the way around. */
const EIGHTH = 25 * Math.PI
const CANNOT = 'This computer cannot show it in 3D, so there is only the picture.'
function Canvas({
  name,
  ready,
  load,
  done,
}: {
  name: string
  ready: boolean
  load: () => ReturnType<NonNullable<Pictures['model']>>
  /** Says why there is nothing to see, or nothing if all is well. */
  done: (why: string) => void
}) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const view = useRef<View>(FRONT)
  const draw = useRef<(view: View) => void>(undefined)
  const look = (next: View) => draw.current?.((view.current = next))
  useEffect(() => {
    let here = true
    const box = canvas.current!
    const show = async () => {
      const model = await load()
      if (!here) return
      if ('why' in model) return `It ${model.why}, so there is only the picture.`
      const ready = await paint(box, model)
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
  // Not everybody can drag or use a keyboard. A press is an eighth of the way around.
  const step = (name: string, x: number) => (
    <button aria-label={name} onClick={() => look(turned(view.current, x, 0))}>
      <Arrow />
    </button>
  )
  const stage = (
    <canvas
      ref={canvas}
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
      {ready && step('Turn left', -EIGHTH)}
      {ready && step('Turn right', EIGHTH)}
    </>
  )
}
