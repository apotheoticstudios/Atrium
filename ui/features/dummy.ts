import type { Form, Ring, Shown } from '../looks'
import { bytes, FRONT, type Model } from './model'

/** How softly parts go over into each other. */
const SOFT = 30

const near = <T>(all: T[], i: number) => all[Math.max(0, Math.min(all.length - 1, i))]!
/** From b to c, as soft as cloth: the curve only comes near to each of them, and has no bumps of its own. */
function soft(a: number, b: number, c: number, d: number, t: number) {
  // It is asked for tens of thousands of times for one dummy, and this is faster than `**`.
  const [left, two, three] = [1 - t, t * t, t * t * t]
  const middle = (3 * three - 6 * two + 4) * b + (-3 * three + 3 * two + 3 * t + 1) * c
  return (left * left * left * a + middle + three * d) / 6
}

/** How far a place is from a ring, and below zero inside of it. `most` is the farthest side of the ring: what
 * is well away from it is only about that far, since nobody looks at it closer and most places are. */
function away(ring: Ring, most: number, toX: number, toY: number) {
  const [x, y] = [toX - ring[1], toY - ring[2]]
  const far = Math.sqrt(x * x + y * y)
  if (far - most > 2 * SOFT) return far - most
  // The first three numbers are its place.
  const sides = ring.length - 3
  const at = ((Math.atan2(y, x) / (2 * Math.PI) + 1) % 1) * sides
  const from = Math.floor(at)
  const [a, b, c, d] = [from + sides - 1, from, from + 1, from + 2]
  const [before, one] = [ring[3 + (a % sides)]!, ring[3 + (b % sides)]!]
  return far - soft(before, one, ring[3 + (c % sides)]!, ring[3 + (d % sides)]!, at - from)
}
const farthest = (ring: Ring) => Math.max(...ring.slice(3))
/** Its ring at this height, between those that were measured. Nothing above and below them. */
function between(rings: Ring[], height: number): Ring[] {
  const i = rings.findIndex(([up]) => up <= height) - 1
  if (i < 0) return []
  const [a, b, c, d] = [-1, 0, 1, 2].map((n) => near(rings, i + n)) as [Ring, Ring, Ring, Ring]
  const t = (b[0] - height) / (b[0] - c[0])
  return [b.map((n, k) => soft(a[k]!, n, c[k]!, d[k]!, t)) as Ring]
}
/** Without an edge between them. */
function joined(a: number, b: number) {
  const both = Math.max(SOFT - Math.abs(a - b), 0)
  return Math.min(a, b) - (both * both) / SOFT / 4
}

/** A plain dummy with this form, as a shop has it: no head, no skin and nothing small. Each point has three
 * numbers, and people look along the second one. The surface goes through cells of this size. */
export function dummy(form: Form, cell: number) {
  const reach = (k: 1 | 2) =>
    Math.max(...form.flat().map((ring) => Math.abs(ring[k]) + farthest(ring)))
  // One more on each side, so that all of it is closed.
  const [half, deep] = [1, 2].map((k) => Math.ceil(reach(k as 1 | 2) / cell) + 1) as [
    number,
    number,
  ]
  const [wide, long, high] = [half * 2 + 1, deep * 2 + 1, Math.ceil(1000 / cell) + 2]

  // How far each place is from the body, at each height where it was measured.
  const heights = [...new Set(form.flat().map(([up]) => up))].sort((a, b) => a - b)
  const cuts = heights.map((height) => {
    const rings = form.flatMap((all) => all.filter(([up]) => up === height))
    const most = rings.map(farthest)
    const cut = new Float32Array(long * (half + 1))
    for (let at = 0; at < cut.length; at++) {
      const x = (at % (half + 1)) * cell
      const y = (Math.floor(at / (half + 1)) - deep) * cell
      let far = away(rings[0]!, most[0]!, x, y)
      for (let i = 1; i < rings.length; i++) far = joined(far, away(rings[i]!, most[i]!, x, y))
      // What is far away counts no more than that, or it would pull at the end of an arm.
      cut[at] = Math.min(SOFT, far)
    }
    return cut
  })
  // Between two of them, one goes over into the other. So the legs come out of the hips without an edge.
  const field = new Float32Array(wide * long * high)
  const index = (x: number, y: number, up: number) => (up * long + y) * wide + x
  for (let up = 0; up < high; up++) {
    const height = (up - 1) * cell
    const inside = Math.max(heights[0]!, Math.min(heights.at(-1)!, height))
    const i = Math.max(0, heights.findIndex((one) => one >= inside) - 1)
    const t = (inside - heights[i]!) / (heights[i + 1]! - heights[i]!)
    const [a, b, c, d] = [-1, 0, 1, 2].map((n) => near(cuts, i + n)) as [
      Float32Array,
      Float32Array,
      Float32Array,
      Float32Array,
    ]
    // An arm goes far to the side from one height to the next, and would be thin between them.
    // It begins inside the shoulder, so that nobody sees where.
    const [arm] = between(form[2], height)
    const most = arm ? farthest(arm) : 0
    const inner = Math.max(0, height - form[2][0]![0] + 75) / 5
    for (let at = 0; at < b.length; at++) {
      const [x, y] = [at % (half + 1), Math.floor(at / (half + 1))]
      let own = soft(a[at]!, b[at]!, c[at]!, d[at]!, t)
      if (arm) own = Math.min(own, away(arm, most, x * cell, (y - deep) * cell) + inner)
      const far = height === inside ? own : Math.hypot(Math.max(own, 0), height - inside)
      field[index(half + x, y, up)] = field[index(half - x, y, up)] = far
    }
  }

  // Each cell that the surface goes through has a point, in the middle of where it does.
  const points: number[] = []
  /** Where the surface looks to at each point: the way out of the body. */
  const normals: number[] = []
  const triangles: number[] = []
  const known = new Int32Array(field.length)
  const steps = [1, wide, wide * long] as const
  // The corners of a cell: each bit of their number is one step.
  const places = [0, 1, 2, 3, 4, 5, 6, 7].map((i) =>
    steps.reduce((sum, step, k) => sum + ((i >> k) & 1) * step, 0),
  )
  for (let here = 0; here < field.length; here++) {
    let inside = 0
    for (let i = 0; i < 8; i++) if (field[here + places[i]!]! < 0) inside++
    if (!inside || inside === 8) continue
    const at = [
      here % wide,
      Math.floor(here / wide) % long,
      Math.floor(here / wide / long),
    ] as const
    if (at[0] === wide - 1 || at[1] === long - 1 || at[2] === high - 1) continue
    // Thousands of cells come here for each dummy, so these are plain numbers and no lists.
    let [x, y, z, count] = [0, 0, 0, 0]
    let [toX, toY, toZ] = [0, 0, 0]
    for (let i = 0; i < 8; i++) {
      const from = field[here + places[i]!]!
      toX += i & 1 ? from : -from
      toY += i & 2 ? from : -from
      toZ += i & 4 ? from : -from
      for (let bit = 1; bit < 8; bit *= 2) {
        if (i & bit) continue
        const to = field[here + places[i + bit]!]!
        if (from < 0 === to < 0) continue
        const share = from / (from - to)
        count++
        x += bit === 1 ? share : i & 1
        y += bit === 2 ? share : (i >> 1) & 1
        z += bit === 4 ? share : i >> 2
      }
    }
    known[here] = points.length / 3
    points.push((at[0] - half + x / count) * cell, (at[1] - deep + y / count) * cell)
    points.push((at[2] - 1 + z / count) * cell)
    normals.push(toX, toY, toZ)
    // The four cells around each edge that the surface goes through.
    for (let k = 0; k < 3; k++) {
      const isIn = field[here]! < 0
      if (isIn === field[here + steps[k]!]! < 0) continue
      const [one, two] = [steps[(k + 1) % 3]!, steps[(k + 2) % 3]!]
      const [p, q, r, s] = [here - one - two, here - two, here, here - one].map((at) => known[at]!)
      triangles.push(...(isIn ? [p!, q!, r!, p!, r!, s!] : [p!, r!, q!, p!, s!, r!]))
    }
  }
  return { points, triangles, normals }
}

const packed = (numbers: Float32Array | Uint16Array) => {
  let text = ''
  for (const byte of new Uint8Array(numbers.buffer)) text += String.fromCharCode(byte)
  return btoa(text)
}
/** For the window that turns it around. */
export function modelOf(form: Form): Model {
  const { points, normals, triangles } = dummy(form, 8)
  const shape = {
    points: packed(new Float32Array(points)),
    normals: packed(new Float32Array(normals)),
    triangles: packed(new Uint16Array(triangles)),
  }
  return { shapes: [{ ...shape, places: '', texture: null, hole: null }], textures: [] }
}

/** For the largest tile on a sharp screen. It is narrow, so that two have room beside each other. */
const [WIDE, TALL] = [160, 280]
/** Each pixel is this many dots wide and tall, for soft edges. */
const DOTS = 2
/** Those that were drawn before. The window asks for all it shows after each choice, and when it opens again.
 * shortcut: they stay until Atrium is closed, 5 KB each, which is little for some hundred shapes. */
const pictures = new Map<string, string>()
/** When the one before is drawn. */
let free = Promise.resolve()
/** The first picture of it, for `src` of an image, with the same light as in 3D. All have one scale, so a
 * wider one looks wider. Null without a form, or if this computer cannot draw. */
export async function still(form?: Form) {
  if (!form) return null
  const name = JSON.stringify(form)
  const known = pictures.get(name)
  if (known) return known
  // Many can be asked for at once, and the window has to go on meanwhile, so each is a turn of its own.
  free = free.then(() => new Promise((go) => setTimeout(go)))
  await free
  const picture = image(() => drawn(form))
  if (picture) pictures.set(name, picture)
  return picture
}
/** These pixels for `src` of an image. Null if this computer cannot draw. */
function image(pixels: () => Uint8ClampedArray) {
  const canvas = document.createElement('canvas')
  // It is only read, so the graphics card would be a detour.
  const to = canvas.getContext('2d', { willReadFrequently: true })
  if (!to) return null
  Object.assign(canvas, { width: WIDE, height: TALL })
  const image = to.createImageData(WIDE, TALL)
  image.data.set(pixels())
  to.putImageData(image, 0, 0)
  return canvas.toDataURL()
}

/** The pixels of a picture from the program: for each how solid it is and how light. After a 0 comes how many of
 * them are empty. */
export function dots(picture: string) {
  const pixels = new Uint8ClampedArray(WIDE * TALL * 4)
  const all = bytes(picture)
  for (let i = 0, at = 0; i < all.length; i += 2) {
    const [solid, light] = [all[i]!, all[i + 1]!]
    if (solid) pixels.set([light, light, light, solid], at * 4)
    at += solid ? 1 : light
  }
  return pixels
}
/** What a shape looks like, for `src` of an image. */
export const seen = async ({ picture, form }: Shown = {}) =>
  picture ? image(() => dots(picture)) : still(form)
/** The same for the window that turns it around. */
export function turnable({ model, form }: Shown = {}): Model | undefined {
  if (!model) return form && modelOf(form)
  const [points, normals, triangles] = model
  const shape = { points, normals, triangles, places: '', texture: null, hole: null }
  return { shapes: [shape], textures: [], person: true }
}

/** Its pixels. A canvas takes twenty times as long for these thousands of triangles. */
export function drawn(form: Form) {
  const { points, normals, triangles } = dummy(form, 13)
  const [sin, cos] = [Math.sin(FRONT.turn), Math.cos(FRONT.turn)]
  const [wide, tall] = [WIDE * DOTS, TALL * DOTS]
  const scale = (tall * 0.96) / 1000
  // Of each point: to the right and down in dots, how near it is, and its light.
  const seen = new Float32Array((points.length / 3) * 4)
  for (let n = 0; n < points.length; n += 3) {
    const [x, y, z] = [points[n]!, points[n + 1]!, points[n + 2]!]
    const [a, b, c] = [normals[n]!, normals[n + 1]!, normals[n + 2]!]
    const light = -0.4 * (b * sin - a * cos) + 0.56 * c + 0.72 * (a * sin + b * cos)
    const soft = 0.5 + (0.5 * light) / Math.sqrt(a * a + b * b + c * c)
    seen[(n / 3) * 4] = wide / 2 + (y * sin - x * cos) * scale
    seen[(n / 3) * 4 + 1] = tall / 2 - (z - 500) * scale
    seen[(n / 3) * 4 + 2] = x * sin + y * cos
    seen[(n / 3) * 4 + 3] = 255 * 0.75 * (0.16 + 0.8 * soft * soft)
  }
  const greys = new Float32Array(wide * tall)
  const nearest = new Float32Array(wide * tall).fill(-Infinity)
  for (let n = 0; n < triangles.length; n += 3) {
    const [p, q, r] = [triangles[n]! * 4, triangles[n + 1]! * 4, triangles[n + 2]! * 4]
    const [px, py] = [seen[p]!, seen[p + 1]!]
    const [qx, qy] = [seen[q]! - px, seen[q + 1]! - py]
    const [rx, ry] = [seen[r]! - px, seen[r + 1]! - py]
    const area = qx * ry - qy * rx
    // What looks away is behind something else.
    if (area >= 0) continue
    const last = Math.min(tall - 1, Math.floor(py + Math.max(0, qy, ry)))
    const end = Math.min(wide - 1, Math.floor(px + Math.max(0, qx, rx)))
    for (let y = Math.max(0, Math.ceil(py + Math.min(0, qy, ry))); y <= last; y++)
      for (let x = Math.max(0, Math.ceil(px + Math.min(0, qx, rx))); x <= end; x++) {
        // How much of each corner this dot has.
        const b = ((x - px) * ry - (y - py) * rx) / area
        const c = ((y - py) * qx - (x - px) * qy) / area
        const a = 1 - b - c
        // A bit more than the triangle, so that there is no hole between two of them.
        if (a < -1e-4 || b < -1e-4 || c < -1e-4) continue
        const near = a * seen[p + 2]! + b * seen[q + 2]! + c * seen[r + 2]!
        if (near <= nearest[y * wide + x]!) continue
        nearest[y * wide + x] = near
        greys[y * wide + x] = a * seen[p + 3]! + b * seen[q + 3]! + c * seen[r + 3]!
      }
  }
  const pixels = new Uint8ClampedArray(WIDE * TALL * 4)
  for (let at = 0; at < WIDE * TALL; at++) {
    const first = (Math.floor(at / WIDE) * wide + (at % WIDE)) * DOTS
    let sum = 0
    let count = 0
    for (let dot = 0; dot < DOTS * DOTS; dot++) {
      const one = first + Math.floor(dot / DOTS) * wide + (dot % DOTS)
      if (nearest[one] === -Infinity) continue
      sum += greys[one]!
      count++
    }
    if (!count) continue
    pixels[at * 4] = pixels[at * 4 + 1] = pixels[at * 4 + 2] = sum / count
    pixels[at * 4 + 3] = (255 * count) / DOTS ** 2
  }
  return pixels
}
