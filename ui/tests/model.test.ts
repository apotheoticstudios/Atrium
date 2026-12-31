import { expect, test } from 'vitest'
import { around, FRONT, turned, unpack, zoomed } from '../features/model'

test('the numbers of a model come out as the program packed them', () => {
  const points = unpack.floats('AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAAAAAAIA/')
  expect([...points]).toEqual([0, 0, 0, 1, 0, 0, 0, 0, 1])
  expect([...unpack.shorts('AAABAAIA')]).toEqual([0, 1, 2])
  expect(unpack.floats('')).toHaveLength(0)
  expect(around([points])).toEqual({ middle: [0.5, 0, 0.5], far: Math.SQRT1_2 })
  // Two shapes have one middle, and a single point has some size too.
  expect(around([points, new Float32Array([0, 4, 0])]).middle).toEqual([0.5, 2, 0.5])
  expect(around([new Float32Array([1, 2, 3])])).toEqual({ middle: [1, 2, 3], far: 1 })
})

test('it turns all the way around, and never over the top', () => {
  expect(turned(FRONT, 700, 0).turn).toBeCloseTo(FRONT.turn + 7)
  expect(turned(FRONT, 0, 1000).tilt).toBe(1.4)
  expect(turned(FRONT, 0, -1000).tilt).toBe(-1.4)
})

test('what is below the pointer stays there, and far away all of it is in the middle again', () => {
  const near = zoomed(FRONT, 2, [0.5, -0.5])
  expect(near).toMatchObject({ zoom: 2, move: [-0.5, 0.5] })
  expect(zoomed(near, 0.1, [1, 1])).toEqual(FRONT)
  expect(zoomed(FRONT, 100).zoom).toBe(8)
  // It cannot leave the picture.
  expect(zoomed(zoomed(FRONT, 4, [1, 1]), 0.5, [-1, -1]).move).toEqual([-1, -1])
})
