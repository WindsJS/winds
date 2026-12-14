import { expect, test } from 'bun:test'
import { existsSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { grade } from '../../../bench/ai-eval/run.js'
import { tasks } from '../../../bench/ai-eval/tasks.js'

const counter = tasks.find((t) => t.id === 'counter')!
const file = 'src/components/Counter.winds'

test('the AI eval grades an answer as written and after winds check --fix', () => {
  const dir = mkdtempSync(path.join(tmpdir(), 'winds-eval-'))
  try {
    const good = 'prop start = 0\nprop step = 1\nstate count = start\n\n<button disabled={count === 0} onclick={count -= step}>−</button>\n<span>{count}</span>\n<button onclick={count += step}>+</button>\n<button onclick={count = start}>Reset</button>\n'
    expect(grade(path.join(dir, 'good'), counter, { [file]: good })).toEqual({ first: [], fixed: [] })
    // React habits and loose formatting: --fix rewrites both.
    const habits = grade(path.join(dir, 'habits'), counter, { [`./${file}`]: 'state   count = 0\n\n<button className="add" onClick={() => count++}>+</button>' })
    expect(habits.first.length).toBeGreaterThan(1)
    expect(habits.fixed).toEqual([])
    // A type error stays after the fixes.
    const typed = grade(path.join(dir, 'typed'), counter, { [file]: 'state count = 0\n\n<p>{count.foo}</p>\n' })
    expect(typed.fixed).toEqual([expect.stringMatching(/^src\/components\/Counter\.winds:3:11 W0003 /)])
    // The answer is untrusted: nothing is written outside src/, and a file it leaves out fails it.
    const unsafe = grade(path.join(dir, 'unsafe'), counter, { '../evil.winds': '<p>Hi</p>\n' })
    expect(unsafe.fixed).toEqual([`missing ${file}`, 'unsafe path ../evil.winds'])
    expect(existsSync(path.join(dir, 'evil.winds'))).toBe(false)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})
