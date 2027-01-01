import { expect, test } from 'vitest'
import { best, calledAs, fits } from '../features/Tags'
import type { TagNames } from '../people'

/** As the program calls them. */
const NAMES: TagNames = {
  work: [
    ['jarl', 'Jarls'],
    ['smith', 'Smiths'],
    ['guard', 'Guards'],
    ['forsworn', 'Forsworn'],
  ],
  role: [['follower', 'Followers']],
  being: [['ghost', 'Ghosts and souls']],
  standing: [
    ['ruler', 'Rulers'],
    ['rich', 'Rich people'],
  ],
  place: [
    ['whiterun', 'Whiterun'],
    ['cold', 'In the snow'],
  ],
  origin: [
    ['nord', 'Nords'],
    ['dark-elf', 'Dark Elves'],
    ['reach', 'People of the Reach'],
  ],
  fights: [['peaceful', 'Do not fight']],
  age: [['old', 'Old people']],
}

test.each([
  ['smith', 'Smiths'],
  ['cold', 'In the snow'],
  ['whiterun guard nord', 'Nord guards in Whiterun'],
  ['nord whiterun', 'Nords in Whiterun'],
  ['dark-elf rich', 'Rich Dark Elves'],
  ['rich whiterun', 'Rich people in Whiterun'],
  ['ruler nord', 'Nord rulers'],
  ['reach forsworn', 'Forsworn from the Reach'],
  ['reach old', 'Old people from the Reach'],
  ['cold peaceful', 'People in the snow who do not fight'],
  ['smith follower', 'Smiths who are followers too'],
  ['ghost nord old', 'Old Nord ghosts and souls'],
  ['jarl whiterun', 'Jarls in Whiterun'],
])('those with the tags %s have a name', (tags, name) => {
  expect(calledAs(tags.split(' '), NAMES)).toBe(name)
})

test('one tag of each kind is enough, and there must be one of each', () => {
  const tags = ['guard', 'smith', 'nord']
  expect(fits({ tags: ['guard', 'nord'] }, tags, NAMES)).toBe(true)
  expect(fits({ tags: ['guard', 'smith'] }, tags, NAMES)).toBe(false)
  expect(fits({}, tags, NAMES)).toBe(false)
  expect(fits({}, [], NAMES)).toBe(true)
})

test('a card has five tags, and the cold is the first to go', () => {
  const all = ['guard', 'follower', 'whiterun', 'cold', 'nord', 'heavy']
  expect(best(all)).toEqual(['guard', 'follower', 'whiterun', 'nord', 'heavy'])
  expect(best(['cold', 'nord'])).toEqual(['nord', 'cold'])
})
