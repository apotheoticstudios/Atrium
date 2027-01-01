import { expect, test, vi } from 'vitest'
import { dots, drawn, dummy, modelOf, still } from '../features/dummy'
import { around, unpack } from '../features/model'
import type { Form, Ring } from '../looks'

/** Not a body, only round posts, as a program of a tool would measure them. */
const post = (top: number, low: number, at: (up: number) => [x: number, wide: number]) =>
  Array.from({ length: (top - low) / 25 + 1 }, (_, i): Ring => {
    const [x, wide] = at(top - i * 25)
    return [top - i * 25, x, 0, ...Array<number>(16).fill(wide)]
  })
const form = (hips = 100): Form => [
  post(975, 525, (up) => [0, up < 700 ? hips : 100]),
  post(500, 25, () => [60, 40]),
  post(850, 600, (up) => [115 + (850 - up) / 2, 30]),
]
type Point = [x: number, y: number, up: number]
const rows = (numbers: number[]) =>
  Array.from({ length: numbers.length / 3 }, (_, i) => numbers.slice(i * 3, i * 3 + 3) as Point)
const between = (points: Point[], from: number, to: number) =>
  points.filter(([, , up]) => up > from && up < to)
const wide = (points: Point[]) => Math.max(...points.map(([x]) => x))

test('a dummy is as wide as its shape at each height', () => {
  const [plain, wider] = [form(), form(130)].map((one) => rows(dummy(one, 8).points))
  // Above the arms, at the hips and at a leg.
  for (const [from, to, one, other] of [
    [890, 940, 100, 100],
    [540, 580, 100, 130],
    [100, 400, 100, 100],
  ] as const) {
    expect(Math.abs(wide(between(plain!, from, to)) - one)).toBeLessThan(3)
    expect(Math.abs(wide(between(wider!, from, to)) - other)).toBeLessThan(3)
  }
  // The hips become wider between 700 and 675, and not all at once.
  const deep = Math.max(...between(wider!, 684, 691).map(([, y]) => y))
  expect(Math.abs(deep - 115)).toBeLessThan(8)
  // From the ground to the neck, with room between the legs.
  const ups = plain!.map(([, , up]) => up)
  expect([Math.min(...ups), Math.max(...ups)].map((up) => Math.round(up / 50))).toEqual([0, 20])
  expect(Math.min(...between(plain!, 100, 400).map(([x]) => Math.abs(x)))).toBeGreaterThan(15)
})

test('a dummy is one piece without a hole', () => {
  for (const cell of [8, 13]) {
    const { points, triangles } = dummy(form(130), cell)
    const sides = new Map<string, number>()
    const parts = Array.from({ length: points.length / 3 }, (_, i) => i)
    const partOf = (at: number): number =>
      parts[at] === at ? at : (parts[at] = partOf(parts[at]!))
    for (let n = 0; n < triangles.length; n += 3)
      for (const [i, j] of [
        [0, 1],
        [1, 2],
        [2, 0],
      ] as const) {
        const [a, b] = [triangles[n + i]!, triangles[n + j]!]
        // The triangle on the other side of an edge goes along it the other way.
        const [name, way] = a < b ? [`${a} ${b}`, 1] : [`${b} ${a}`, -1]
        sides.set(name, (sides.get(name) ?? 0) + way)
        parts[partOf(a)] = partOf(b)
      }
    expect([...sides.values()].filter((sum) => sum)).toEqual([])
    expect(new Set(parts.map((_, i) => partOf(i))).size).toBe(1)
  }
})

test('the window that turns things around can read a dummy', () => {
  const one = dummy(form(), 8)
  const [shape] = modelOf(form()).shapes
  const points = unpack.floats(shape!.points)
  const triangles = unpack.shorts(shape!.triangles)
  expect(points).toEqual(new Float32Array(one.points))
  expect(unpack.floats(shape!.normals)).toHaveLength(points.length)
  expect(Math.max(...triangles)).toBe(points.length / 3 - 1)
  expect(around([points]).middle[0]).toBeCloseTo(0)
  // The light needs to know where the outside is. On a leg, that is away from its middle.
  const normals = rows(one.normals)
  const out = rows(one.points).flatMap(([x, y, up], i) => {
    const middle = Math.sign(x) * 60
    return up > 100 && up < 400 ? (x - middle) * normals[i]![0] + y * normals[i]![1] : []
  })
  expect(out.length).toBeGreaterThan(100)
  expect(Math.min(...out)).toBeGreaterThan(0)
})

test('the picture of a dummy is as wide as the dummy, with soft edges and no hole', () => {
  const [plain, wider] = [form(), form(130)].map((one) => {
    const pixels = drawn(one)
    const row = (up: number) => {
      const y = Math.round(140 - (up - 500) * 0.2688)
      return Array.from({ length: 160 }, (_, x) => pixels[(y * 160 + x) * 4 + 3]!)
    }
    // Below the hands there is only the hip.
    const hip = row(560)
    const there = hip.flatMap((seen, x) => (seen ? [x] : []))
    const [first, last] = [there[0]!, there.at(-1)!]
    expect(hip.slice(first + 2, last - 1).every((seen) => seen === 255)).toBe(true)
    // Nothing beside it, and the two sides are as far from the middle.
    expect(Math.abs(first + last - 159)).toBeLessThan(3)
    expect(new Set(pixels.filter((_, i) => i % 4 === 3)).size).toBeGreaterThan(2)
    return last - first
  })
  expect(wider! - plain!).toBeGreaterThan(8)
})

test('a picture from the program has each dot in its place', () => {
  // 200 empty ones, two that are there, 3 empty ones, and one at the edge that is half there.
  const pixels = dots(btoa(String.fromCharCode(0, 200, 255, 90, 255, 100, 0, 3, 128, 70)))
  expect(pixels).toHaveLength(160 * 280 * 4)
  const there = [...pixels.entries()].filter(([i, n]) => i % 4 === 3 && n)
  expect(there.map(([i, n]) => [(i - 3) / 4, pixels[i - 1], n])).toEqual([
    [200, 90, 255],
    [201, 100, 255],
    [205, 70, 128],
  ])
})

test('a shape is drawn once, however often the window asks for it', async () => {
  let drawings = 0
  const to = {
    createImageData: (wide: number, tall: number) => ({ data: new Uint8Array(wide * tall * 4) }),
    putImageData: () => drawings++,
  }
  const canvas = { getContext: () => to, toDataURL: () => `picture ${drawings}` }
  vi.stubGlobal('document', { createElement: () => canvas })
  const all = [await still(form()), await still(form(130)), await still(form()), await still()]
  vi.unstubAllGlobals()
  expect(all).toEqual(['picture 1', 'picture 2', 'picture 1', null])
})
