// The AI eval: a model answers each task with spec/llms.txt as its only guide, then `winds check`
// grades the answer as written (first try) and after `winds check --fix`.
// Run: bun run eval [task-id…]. It writes each answer's project and report.json to bench/ai-eval/out/.
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { check } from '../../packages/windsjs/src/check.js'
import { norm } from '../../packages/windsjs/src/project.js'
import { tasks } from './tasks.js'

const here = path.dirname(fileURLToPath(import.meta.url))
const MODEL = 'claude-opus-5-5'
// The share of tasks that must pass after --fix.
const TARGET = 0.9

/** The user message for a task: the files the project has, what to build and the files to write. */
export function prompt(task) {
  const given = Object.entries(task.given ?? {}).map(([file, text]) => `The project has \`${file}\`:\n\n\`\`\`ts\n${text}\`\`\`\n\n`)
  const files = new Intl.ListFormat('en').format(task.files.map((f) => `\`${f}\``))
  return `${given.join('')}${task.ask}\n\nWrite ${files}. Answer with the full content of every file you write, and its path from the project root.`
}

/**
 * Writes an answer into a new project at `dir` and checks it as written, then after the fixes.
 * Returns the problems of each check as lines; none means the answer passes.
 */
export function grade(dir, task, files) {
  fs.rmSync(dir, { recursive: true, force: true })
  fs.mkdirSync(dir, { recursive: true })
  fs.writeFileSync(path.join(dir, 'package.json'), '{}\n')
  const answer = Object.fromEntries(Object.entries(files).map(([file, text]) => [file.replace(/^\.?\//, ''), text]))
  const wrong = task.files.filter((f) => !(f in answer)).map((f) => `missing ${f}`)
  for (const [file, text] of Object.entries({ ...task.given, ...answer })) {
    // The answer is untrusted: write only below src/.
    if (!/^src\/[\w.[\]/-]+$/.test(file) || file.split('/').some((s) => s === '' || s === '.' || s === '..')) {
      wrong.push(`unsafe path ${file}`)
      continue
    }
    fs.mkdirSync(path.dirname(path.join(dir, file)), { recursive: true })
    fs.writeFileSync(path.join(dir, file), text)
  }
  const lines = (problems) => [...wrong, ...problems.map((p) => `${norm(path.relative(dir, p.file))}:${p.line}:${p.column} ${p.code} ${p.message}`)]
  const first = lines(check([dir]).problems)
  return { first, fixed: first.length ? lines(check([dir], { fix: true }).problems) : first }
}

if (import.meta.main) {
  const { default: Anthropic } = await import('@anthropic-ai/sdk')
  const client = new Anthropic()
  const llms = fs.readFileSync(path.join(here, '../../spec/llms.txt'), 'utf8')
  const picked = process.argv.length > 2 ? tasks.filter((t) => process.argv.includes(t.id)) : tasks
  const out = path.join(here, 'out')
  const tokens = { input: 0, cached: 0, output: 0 }
  const schema = {
    type: 'object',
    properties: {
      files: {
        type: 'array',
        items: {
          type: 'object',
          properties: { path: { type: 'string' }, content: { type: 'string' } },
          required: ['path', 'content'],
          additionalProperties: false,
        },
      },
    },
    required: ['files'],
    additionalProperties: false,
  }

  /** The model's files for a task, or why there are none. Any other error, such as no credentials, stops the run. */
  async function ask(task) {
    const message = await client.beta.messages
      .stream({
        model: MODEL,
        max_tokens: 64000,
        betas: ['server-side-fallback-2026-07-01'],
        fallbacks: 'default',
        thinking: { type: 'adaptive' },
        output_config: { effort: 'high', format: { type: 'json_schema', schema } },
        system: [{ type: 'text', text: llms, cache_control: { type: 'ephemeral' } }],
        messages: [{ role: 'user', content: prompt(task) }],
      })
      .finalMessage()
    tokens.input += message.usage.input_tokens + (message.usage.cache_creation_input_tokens ?? 0)
    tokens.cached += message.usage.cache_read_input_tokens ?? 0
    tokens.output += message.usage.output_tokens
    if (message.stop_reason !== 'end_turn') return { model: message.model, error: `stopped: ${message.stop_reason}` }
    const text = message.content.find((b) => b.type === 'text')?.text ?? ''
    try {
      return { model: message.model, files: Object.fromEntries(JSON.parse(text).files.map((f) => [f.path, f.content])) }
    } catch {
      return { model: message.model, error: 'the answer is not the JSON asked for' }
    }
  }

  // Four requests at a time; grading runs after, one project at a time, since tsc blocks.
  const answers = new Map()
  const queue = [...picked]
  await Promise.all(
    Array.from({ length: 4 }, async () => {
      for (let task; (task = queue.shift()); ) {
        answers.set(task.id, await ask(task))
        console.log(`answered ${task.id}`)
      }
    }),
  )

  const results = picked.map((task) => {
    const answer = answers.get(task.id)
    const graded = answer.files ? grade(path.join(out, task.id), task, answer.files) : { first: [answer.error], fixed: [answer.error] }
    const mark = (problems) => (problems.length ? `${problems.length} problem${problems.length > 1 ? 's' : ''}` : 'pass').padEnd(12)
    console.log(`${task.id.padEnd(16)} ${mark(graded.first)} ${mark(graded.fixed)}`)
    for (const line of graded.fixed) console.log(`  ${line}`)
    return { id: task.id, ...answer, ...graded }
  })
  const passed = (k) => results.filter((r) => !r[k].length).length
  const share = (n) => `${n}/${results.length} (${Math.round((n / results.length) * 100)}%)`
  console.log(`\nFirst try: ${share(passed('first'))}. After --fix: ${share(passed('fixed'))}.`)
  console.log(`Tokens: ${tokens.input} in, ${tokens.cached} read from cache, ${tokens.output} out.`)
  fs.mkdirSync(out, { recursive: true })
  fs.writeFileSync(path.join(out, 'report.json'), JSON.stringify({ model: MODEL, date: new Date().toISOString(), tokens, results }, null, 2))
  process.exitCode = passed('fixed') >= TARGET * results.length ? 0 : 1
}
