// Times the Winds entry against js-framework-benchmark's vanillajs entry the way jfb's Playwright runner does:
// a Chromium trace from the click to the first frame committed after the work, with jfb's steps, warmups and
// CPU throttling. jfb's CSS and vanillajs entry are downloaded from a pinned commit into .cache/jfb.
// Usage: node bench/jfb/run.js [runs per benchmark, default 10]. Needs `bun run e2e:install` once.
// To submit upstream, copy winds/ to frameworks/keyed/winds and pin windsjs to its published version.
import { spawnSync } from 'node:child_process'
import { appendFileSync, mkdirSync, readFileSync, writeFileSync, existsSync } from 'node:fs'
import { createServer } from 'node:http'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { chromium } from '@playwright/test'

const JFB = 'b1b9f732a174c03f5bc9ecc8b1aeec89ff04b144'
const runs = Number(process.argv[2] ?? 10)
const here = fileURLToPath(new URL('.', import.meta.url))
const root = path.join(here, '../..')
const cache = path.join(root, '.cache/jfb', JFB)

const upstream = [
  'css/currentStyle.css',
  'css/main.css',
  'css/bootstrap/dist/css/bootstrap.min.css',
  'css/bootstrap/dist/fonts/glyphicons-halflings-regular.woff2',
  'frameworks/keyed/vanillajs/index.html',
  'frameworks/keyed/vanillajs/src/Main.js',
]
for (const file of upstream) {
  const to = path.join(cache, file)
  if (existsSync(to)) continue
  const res = await fetch(`https://raw.githubusercontent.com/krausest/js-framework-benchmark/${JFB}/${file}`)
  if (!res.ok) throw new Error(`${file}: HTTP ${res.status}`)
  mkdirSync(path.dirname(to), { recursive: true })
  writeFileSync(to, Buffer.from(await res.arrayBuffer()))
}

const cli = path.join(root, 'packages/windsjs/src/cli.js')
if (spawnSync(process.execPath, [cli, 'build'], { cwd: path.join(here, 'winds'), stdio: ['ignore', 'ignore', 'inherit'] }).status) {
  throw new Error('winds build failed in bench/jfb/winds')
}

// The paths jfb's own server uses, so both entries load the same CSS the same way.
const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.woff2': 'font/woff2' }
const server = createServer((req, res) => {
  const url = new URL(req.url, 'http://localhost').pathname
  const winds = '/frameworks/keyed/winds/'
  const [base, rel] = url.startsWith(winds) ? [path.join(here, 'winds'), url.slice(winds.length)] : [cache, url]
  const file = path.join(base, rel)
  try {
    if (!file.startsWith(base)) throw new Error('outside')
    res.writeHead(200, { 'content-type': types[path.extname(file)] ?? 'application/octet-stream' })
    res.end(readFileSync(file))
  } catch {
    res.writeHead(404).end()
  }
})
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve))
const origin = `http://127.0.0.1:${server.address().port}`

// jfb's checks: poll from the test side, so the page runs no timers of its own during the trace.
const pause = (page, k) => page.waitForTimeout(k < 3 ? 10 : 1000)
async function poll(page, selector, ok, what) {
  for (let k = 0; k < 10; k++) {
    const el = await page.$(selector)
    if (await ok(el)) return
    await pause(page, k)
  }
  throw new Error(`${what} failed for ${selector}`)
}
const exists = (page, s) => poll(page, s, (el) => el, 'exists')
const gone = (page, s) => poll(page, s, (el) => !el, 'gone')
const text = (page, s, t) => poll(page, s, async (el) => el && (await el.innerText()).includes(t), `text ${t}`)
const hasClass = (page, s, c) => poll(page, s, async (el) => el && (await el.evaluate((e, c) => e.classList.contains(c), c)), `class ${c}`)
async function click(page, selector) {
  const el = await page.$(selector)
  if (!el) throw new Error(`no ${selector} to click`)
  await el.click()
}

const cell = (row, td = 1) => `tbody>tr:nth-of-type(${row})>td:nth-of-type(${td})`
const remove = (row) => `${cell(row, 3)}>a>span:nth-of-type(1)`
async function createAndClear(page, times) {
  await exists(page, '#run')
  for (let i = 0; i < times; i++) {
    await click(page, '#run')
    await text(page, cell(1), String(i * 1000 + 1))
    await click(page, '#clear')
    await gone(page, cell(1000))
  }
}

// jfb's CPU benchmarks 01–09 (webdriver-ts/src/benchmarksPlaywright.ts and benchmarksCommon.ts at JFB).
const benchmarks = [
  {
    id: '01_run1k',
    init: (p) => createAndClear(p, 5),
    run: async (p) => (await click(p, '#run'), await text(p, cell(1000), '6000')),
  },
  {
    id: '02_replace1k',
    async init(p) {
      await exists(p, '#run')
      for (let i = 0; i < 5; i++) await click(p, '#run'), await text(p, cell(1), String(i * 1000 + 1))
    },
    run: async (p) => (await click(p, '#run'), await text(p, cell(1), '5001')),
  },
  {
    id: '03_update10th1k_x16',
    throttle: 4,
    async init(p) {
      await click(p, '#run')
      await exists(p, cell(1000))
      for (let i = 0; i < 3; i++) await click(p, '#update'), await text(p, `${cell(991, 2)}>a`, ' !!!'.repeat(i + 1))
    },
    run: async (p) => (await click(p, '#update'), await text(p, `${cell(991, 2)}>a`, ' !!!'.repeat(4))),
  },
  {
    id: '04_select1k',
    throttle: 4,
    async init(p) {
      await click(p, '#run')
      await text(p, cell(1000), '1000')
      await click(p, `${cell(5, 2)}>a`)
      await hasClass(p, 'tbody>tr:nth-of-type(5)', 'danger')
    },
    run: async (p) => (await click(p, `${cell(2, 2)}>a`), await hasClass(p, 'tbody>tr:nth-of-type(2)', 'danger')),
  },
  {
    id: '05_swap1k',
    throttle: 4,
    async init(p) {
      await click(p, '#run')
      await exists(p, cell(1000))
      for (let i = 0; i <= 5; i++) await click(p, '#swaprows'), await text(p, cell(999), i % 2 ? '999' : '2')
    },
    run: async (p) => (await click(p, '#swaprows'), await text(p, cell(999), '2'), await text(p, cell(2), '999')),
  },
  {
    id: '06_remove-one-1k',
    throttle: 2,
    async init(p) {
      await click(p, '#run')
      await exists(p, cell(1000))
      for (let i = 0; i < 5; i++) {
        const row = 5 - i + 4
        await text(p, cell(row), String(row))
        await click(p, remove(row))
        await text(p, cell(row), '10')
      }
      await text(p, cell(5), '10')
      await text(p, cell(4), '4')
      await text(p, cell(6), '11')
      await click(p, remove(6))
      await text(p, cell(6), '12')
    },
    run: async (p) => (await click(p, remove(4)), await text(p, cell(4), '10')),
  },
  {
    id: '07_create10k',
    init: (p) => createAndClear(p, 5),
    run: async (p) => (await click(p, '#runlots'), await exists(p, `${cell(10000, 2)}>a`)),
  },
  {
    id: '08_create1k-after1k_x2',
    async init(p) {
      await createAndClear(p, 5)
      await click(p, '#run')
      await exists(p, cell(1000))
    },
    run: async (p) => (await click(p, '#add'), await exists(p, cell(2000))),
  },
  {
    id: '09_clear1k_x8',
    throttle: 4,
    async init(p) {
      await createAndClear(p, 5)
      await click(p, '#run')
      await text(p, cell(1), '5001')
    },
    run: async (p) => (await click(p, '#clear'), await gone(p, cell(1000))),
  },
]

// jfb's computeResultsCPU (webdriver-ts/src/timeline.ts): from the click to the end of the first commit after
// the last piece of work (the click, a frame callback, a timer, a layout or a function call).
function duration(trace) {
  const events = JSON.parse(trace).traceEvents
  const click = events.find((e) => e.name === 'EventDispatch' && e.args?.data?.type === 'click')
  if (!click) throw new Error('no click in the trace')
  const work = new Set(['FireAnimationFrame', 'TimerFire', 'Layout', 'FunctionCall'])
  const main = events.filter((e) => e.pid === click.pid && e.ts > click.ts + click.dur && e.ph === 'X')
  const end = (e) => e.ts + (e.dur ?? 0)
  const last = main.filter((e) => work.has(e.name)).reduce((a, e) => (end(e) > end(a) ? e : a), click)
  const commits = main.filter((e) => e.name === 'Commit').sort((a, b) => a.ts - b.ts)
  const commit = commits.find((e) => e.ts > end(last)) ?? commits.at(-1)
  if (!commit) throw new Error('no commit in the trace')
  return (end(commit) - click.ts) / 1000
}

const browser = await chromium.launch({ args: ['--js-flags=--expose-gc'] })
const results = {}
for (const b of benchmarks) {
  for (const name of ['vanillajs', 'winds']) {
    const times = []
    for (let i = 0; i < runs; i++) {
      const page = await browser.newPage()
      const cdp = await page.context().newCDPSession(page)
      await page.goto(`${origin}/frameworks/keyed/${name}/index.html`, { waitUntil: 'networkidle' })
      await b.init(page)
      await page.evaluate(() => window.gc({ type: 'major', execution: 'sync', flavor: 'last-resort' }))
      if (b.throttle) await cdp.send('Emulation.setCPUThrottlingRate', { rate: b.throttle })
      await browser.startTracing(page, { categories: ['blink.user_timing', 'devtools.timeline', 'disabled-by-default-devtools.timeline'] })
      await b.run(page)
      await page.waitForTimeout(40)
      times.push(duration((await browser.stopTracing()).toString()))
      await page.close()
    }
    times.sort((x, y) => x - y)
    ;(results[b.id] ??= {})[name] = times[times.length >> 1]
  }
  console.error(`${b.id} done`)
}
await browser.close()
server.close()

const rows = benchmarks.map(({ id }) => {
  const { vanillajs, winds } = results[id]
  return { id, vanillajs, winds, ratio: winds / vanillajs }
})
const mean = Math.exp(rows.reduce((sum, r) => sum + Math.log(r.ratio), 0) / rows.length)
const table = [
  `| Median of ${runs} runs, ms | vanillajs | Winds | Winds / vanillajs |`,
  '|---|---:|---:|---:|',
  ...rows.map((r) => `| ${r.id} | ${r.vanillajs.toFixed(1)} | ${r.winds.toFixed(1)} | ${r.ratio.toFixed(2)} |`),
  `| geometric mean | | | ${mean.toFixed(2)} |`,
].join('\n')
console.log(table)
if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${table}\n`)
