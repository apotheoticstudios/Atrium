import type { Form, Ring } from '../looks'
import { FRONT, type Model } from './model'

/** How softly parts go over into each other. */
const SOFT = 30

const near = <T>(all: T[], i: number) => all[Math.max(0, Math.min(all.length - 1, i))]!
/** From b to c, as soft as cloth: the curve only comes near to each of them, and has no bumps of its own. */
const soft = (a: number, b: number, c: number, d: number, t: number) =>
  ((1 - t) ** 3 * a + (3 * t ** 3 - 6 * t ** 2 + 4) * b + d * t ** 3) / 6 +
  ((-3 * t ** 3 + 3 * t ** 2 + 3 * t + 1) * c) / 6

/** How far a place is from a ring, and below zero inside of it. */
function away([, x, y, ...sides]: Ring, toX: number, toY: number) {
  const at = ((Math.atan2(toY - y, toX - x) / (2 * Math.PI) + 1) % 1) * sides.length
  const from = Math.floor(at)
  const side = (i: number) => sides[(from + i + sides.length) % sides.length]!
  return Math.hypot(toX - x, toY - y) - soft(side(-1), side(0), side(1), side(2), at - from)
}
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
    Math.max(...form.flat().map((ring) => Math.abs(ring[k]) + Math.max(...ring.slice(3))))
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
    const cut = new Float32Array(long * (half + 1))
    for (let at = 0; at < cut.length; at++) {
      const [x, y] = [at % (half + 1), Math.floor(at / (half + 1)) - deep]
      // What is far away counts no more than that, or it would pull at the end of an arm.
      cut[at] = Math.min(SOFT, rings.map((ring) => away(ring, x * cell, y * cell)).reduce(joined))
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
    const inner = Math.max(0, height - form[2][0]![0] + 75) / 5
    for (let at = 0; at < b.length; at++) {
      const [x, y] = [at % (half + 1), Math.floor(at / (half + 1))]
      let own = soft(a[at]!, b[at]!, c[at]!, d[at]!, t)
      if (arm) own = Math.min(own, away(arm, x * cell, (y - deep) * cell) + inner)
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
  const corners = Array.from({ length: 8 }, (_, i) => [i & 1, (i >> 1) & 1, i >> 2] as const)
  const places = corners.map((at) => at[0] * steps[0] + at[1] * steps[1] + at[2] * steps[2])
  const edges = corners.flatMap((_, a) =>
    [1, 2, 4].flatMap((bit) => (a & bit ? [] : [[a, a | bit]])),
  )
  for (let here = 0; here < field.length; here++) {
    const at = [
      here % wide,
      Math.floor(here / wide) % long,
      Math.floor(here / wide / long),
    ] as const
    if (at[0] === wide - 1 || at[1] === long - 1 || at[2] === high - 1) continue
    let inside = 0
    for (const place of places) if (field[here + place]! < 0) inside++
    if (!inside || inside === 8) continue
    const sum = [0, 0, 0]
    let count = 0
    for (const [a, b] of edges) {
      const [from, to] = [field[here + places[a!]!]!, field[here + places[b!]!]!]
      if (from < 0 === to < 0) continue
      count++
      const share = from / (from - to)
      for (let k = 0; k < 3; k++)
        sum[k]! += corners[a!]![k]! + (corners[b!]![k]! - corners[a!]![k]!) * share
    }
    known[here] = points.length / 3
    points.push(
      ...([half, deep, 1] as const).map((middle, k) => (at[k]! - middle + sum[k]! / count) * cell),
    )
    for (let k = 0; k < 3; k++)
      normals.push(
        places.reduce((sum, place, i) => sum + field[here + place]! * (corners[i]![k]! * 2 - 1), 0),
      )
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
/** The first picture of it, for `src` of an image, with the same light as in 3D. All have one scale, so a
 * wider one looks wider. Null without a form, or if this computer cannot draw. */
export async function still(form?: Form) {
  if (!form) return null
  // Many can be asked for at once, and the window has to go on meanwhile.
  await new Promise((go) => setTimeout(go))
  const canvas = document.createElement('canvas')
  const to = canvas.getContext('2d')
  if (!to) return null
  const { points, normals, triangles } = dummy(form, 13)
  Object.assign(canvas, { width: WIDE, height: TALL })
  const [sin, cos] = [Math.sin(FRONT.turn), Math.cos(FRONT.turn)]
  /** To the right, up and to the one who looks. */
  const seen = (all: number[], at: number) => {
    const [x, y, z] = [all[at * 3]!, all[at * 3 + 1]!, all[at * 3 + 2]!]
    return [y * sin - x * cos, z, x * sin + y * cos] as const
  }
  const scale = (TALL * 0.96) / 1000
  const sides = []
  for (let n = 0; n < triangles.length; n += 3) {
    const corners = triangles.slice(n, n + 3)
    const places = corners.map((corner) => seen(points, corner))
    const way = corners.map((corner) => seen(normals, corner))
    const [x, y, z] = [0, 1, 2].map((i) => way[0]![i]! + way[1]![i]! + way[2]![i]!) as [
      number,
      number,
      number,
    ]
    // What looks away is behind something else.
    if (z <= 0) continue
    const light = (-0.4 * x + 0.56 * y + 0.72 * z) / Math.hypot(x, y, z)
    const soft = Math.max(light * 0.5 + 0.5, 0)
    const grey = Math.round(255 * 0.75 * (0.16 + 0.8 * soft * soft))
    sides.push({ places, grey, far: places[0]![2] + places[1]![2] + places[2]![2] })
  }
  for (const { places, grey } of sides.sort((a, b) => a.far - b.far)) {
    to.fillStyle = to.strokeStyle = `rgb(${grey} ${grey} ${grey})`
    to.beginPath()
    for (const [x, y] of places) to.lineTo(WIDE / 2 + x * scale, TALL / 2 - (y - 500) * scale)
    to.closePath()
    to.fill()
    // Without it, the ground is seen between two of them.
    to.stroke()
  }
  return canvas.toDataURL()
}
