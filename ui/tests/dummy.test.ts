import { expect, test } from 'vitest'
import { dummy, modelOf } from '../features/dummy'
import { around, unpack } from '../features/model'
import type { Ring } from '../looks'

const rings = (wide: (i: number) => number) =>
  Array.from({ length: 18 }, (_, i): Ring => [wide(i), 60, -40])
/** How far to the side it goes at this height. */
const wideAt = ({ points }: ReturnType<typeof dummy>, from: number, to: number) =>
  Math.max(...points.filter((_, i) => i % 3 === 0 && points[i + 2]! > from && points[i + 2]! < to))

test('a dummy is as wide as its shape at each height', () => {
  const plain = dummy(rings(() => 100))
  expect(wideAt(plain, 480, 950)).toBeCloseTo(100)
  // Wider only below, as with wide hips.
  const wider = dummy(rings((i) => (i > 13 ? 130 : 100)))
  expect(Math.round(wideAt(wider, 475, 520) / 10)).toBe(13)
  expect(wideAt(wider, 700, 950)).toBeCloseTo(100)
})

test('the window that turns things around can read a dummy', () => {
  const one = dummy(rings(() => 100))
  const [shape] = modelOf(one).shapes
  const points = unpack.floats(shape!.points)
  const triangles = unpack.shorts(shape!.triangles)
  expect(points).toEqual(new Float32Array(one.points))
  expect(unpack.floats(shape!.normals)).toHaveLength(points.length)
  expect(Math.max(...triangles)).toBe(points.length / 3 - 1)
  expect(around([points]).middle[0]).toBeCloseTo(0)
  // The light needs to know where the outside is. In the middle of the trunk that is away from it.
  const at = one.points.findIndex((x, i) => i % 3 === 0 && x > 99 && one.points[i + 2]! < 700)
  expect(one.normals[at]! > 0).toBe(true)
  expect(one.normals.every(Number.isFinite)).toBe(true)
})
