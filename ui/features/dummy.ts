import type { Ring } from '../looks'
import { FRONT, type Model } from './model'

/** Half of its width, its middle from back to front, half of its depth, and its height. */
type Row = [wide: number, middle: number, deep: number, up: number]
/** From where to where the program measures, in thousandths of the body: `TOP` and `BOTTOM` in `form.rs`. */
const [TOP, BOTTOM] = [960, 470]
const AROUND = 48
/** The rows between two rings, so that nobody sees the rings. */
const BETWEEN = 3

/** A curve through all of them. */
function between(rows: Row[]): Row[] {
  const at = (i: number) => rows[Math.max(0, Math.min(rows.length - 1, i))]!
  return rows.flatMap((row, i) =>
    i === rows.length - 1
      ? [row]
      : Array.from({ length: BETWEEN }, (_, n) => {
          const t = n / BETWEEN
          return row.map((b, k) => {
            const [a, c, d] = [at(i - 1)[k]!, at(i + 1)[k]!, at(i + 2)[k]!]
            const bend = 2 * a - 5 * b + 4 * c - d + (3 * b - a - 3 * c + d) * t
            return b + 0.5 * t * (c - a + t * bend)
          }) as Row
        }),
  )
}

/** A plain dummy with these measures on a small foot, as a tailor has it: no skin, no arms, no head. Each
 * point has three numbers, and people look along the second one. */
export function dummy(rings: Ring[]) {
  const step = (TOP - BOTTOM) / (rings.length - 1)
  const raw = rings.map(([wide, front, back], i): Row => [
    ...([wide, (front + back) / 2, (front - back) / 2] as const),
    TOP - i * step,
  ])
  // Smooth, as cloth would lie on it.
  const soft = raw.map((row, i) =>
    row.map((n, k) => (raw[Math.max(0, i - 1)]![k]! + 2 * n + (raw[i + 1] ?? row)[k]!) / 4),
  ) as Row[]
  const trunk = between(soft.map((row, i): Row => [row[0], row[1], row[2], raw[i]![3]]))
  const [top, bottom] = [trunk[0]!, trunk.at(-1)!]
  const round = (middle: number, up: number, wide: number): Row => [wide, middle, wide, up]
  const post = (middle: number, rows: [up: number, wide: number][]) =>
    rows.map(([up, wide]) => round(middle, up, wide))
  // Each has edges that are not smooth to the next one.
  const parts = [
    post(top[1], [
      [TOP + 34, 0],
      ...[31, 24, 14, 4, 0].map((up, i): [number, number] => [TOP + up, [8, 14, 17, 14, 9][i]!]),
    ]),
    [round(top[1], TOP, 0), top],
    trunk,
    [bottom, round(bottom[1], BOTTOM, 0)],
    post(bottom[1], [
      [BOTTOM, 14],
      [BOTTOM - 34, 14],
    ]),
    post(bottom[1], [
      [BOTTOM - 34, 0],
      [BOTTOM - 34, 92],
    ]),
    post(bottom[1], [
      [BOTTOM - 34, 92],
      [BOTTOM - 46, 92],
    ]),
    post(bottom[1], [
      [BOTTOM - 46, 92],
      [BOTTOM - 46, 0],
    ]),
  ]
  const points: number[] = []
  const triangles: number[] = []
  for (const rows of parts) {
    const start = points.length / 3
    rows.forEach(([wide, middle, deep, up], row) => {
      for (let i = 0; i < AROUND; i++) {
        const angle = (i / AROUND) * 2 * Math.PI
        points.push(wide * Math.cos(angle), middle + deep * Math.sin(angle), up)
        if (!row) continue
        const next = (i + 1) % AROUND
        const [a, b] = [start + (row - 1) * AROUND, start + row * AROUND]
        triangles.push(...[a + i, b + i, a + next, a + next, b + i, b + next])
      }
    })
  }
  return { points, triangles, normals: normalsOf(points, triangles) }
}
type Dummy = ReturnType<typeof dummy>

function normalsOf(points: number[], triangles: number[]) {
  const normals = points.map(() => 0)
  const at = (corner: number, i: number) => points[corner * 3 + i]!
  for (let n = 0; n < triangles.length; n += 3) {
    const [a, b, c] = [triangles[n]!, triangles[n + 1]!, triangles[n + 2]!]
    const [u, v] = [b, c].map((to) => [0, 1, 2].map((i) => at(to, i) - at(a, i))) as [
      number[],
      number[],
    ]
    for (let i = 0; i < 3; i++) {
      const [j, k] = [(i + 1) % 3, (i + 2) % 3]
      for (const corner of [a, b, c]) normals[corner * 3 + i]! += u[j]! * v[k]! - u[k]! * v[j]!
    }
  }
  return normals
}

const packed = (numbers: Float32Array | Uint16Array) => {
  let text = ''
  for (const byte of new Uint8Array(numbers.buffer)) text += String.fromCharCode(byte)
  return btoa(text)
}
/** The same for the window that turns it around. */
export const modelOf = ({ points, normals, triangles }: Dummy): Model => ({
  shapes: [
    {
      points: packed(new Float32Array(points)),
      normals: packed(new Float32Array(normals)),
      triangles: packed(new Uint16Array(triangles)),
      ...{ places: '', texture: null, hole: null },
    },
  ],
  textures: [],
})

/** For the largest tile on a sharp screen. It is narrow, so that two have room beside each other. */
const [WIDE, HIGH] = [160, 280]
/** The first picture of it, for `src` of an image, with the same light as in 3D. All have one scale, so a
 * wider one looks wider. Null if this computer cannot draw. */
export function still({ points, normals, triangles }: Dummy) {
  const canvas = document.createElement('canvas')
  const to = canvas.getContext('2d')
  if (!to) return null
  Object.assign(canvas, { width: WIDE, height: HIGH })
  const [sin, cos] = [Math.sin(FRONT.turn), Math.cos(FRONT.turn)]
  /** To the right, up and to the one who looks. */
  const seen = (all: number[], at: number) => {
    const [x, y, z] = [all[at * 3]!, all[at * 3 + 1]!, all[at * 3 + 2]!]
    return [y * sin - x * cos, z, x * sin + y * cos] as const
  }
  const [low, high] = [BOTTOM - 46, TOP + 34]
  const scale = (HIGH * 0.94) / (high - low)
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
    for (const [x, y] of places)
      to.lineTo(WIDE / 2 + x * scale, HIGH / 2 - (y - (low + high) / 2) * scale)
    to.closePath()
    to.fill()
    // Without it, the ground is seen between two of them.
    to.stroke()
  }
  return canvas.toDataURL()
}
