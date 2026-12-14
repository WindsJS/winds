// winds new and winds make: write a new project, or a new file into one.
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { docs } from './native.js'
import { findImports, norm } from './project.js'

const pkg = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8'))

const write = (file, text) => {
  mkdirSync(path.dirname(file), { recursive: true })
  writeFileSync(file, text)
}

const AGENTS = `# AGENTS.md

This project uses Winds. After you edit a \`.winds\` file, run \`npx winds check --fix\`. Done means \`npx winds check\` reports no problems. An agent that speaks MCP can run \`npx winds mcp\` for the same tools.

The Winds reference follows.

---

`

const LAYOUT = `<nav class="flex gap-4 text-sky-700">
  <a href="/">Home</a>
  <a href="/about">About</a>
</nav>
<main>
  <slot />
</main>

<style>
  nav,
  main {
    margin: 2rem auto;
    max-width: 32rem;
  }
</style>
`

const HOME = `<h1 class="text-3xl font-bold">{user.greeting}</h1>
<input bind={user.name} aria-label="Name" class="my-4 rounded border px-2 py-1" />
<Counter step={2} />
`

const ABOUT = `<h1 class="text-3xl font-bold">About</h1>
<p class="mt-4">{user.greeting} from another page: a store keeps its state from page to page.</p>
`

const COUNTER = `prop step = 1
state count = 0
derived double = count * 2

<button class="rounded bg-sky-600 px-3 py-1 text-white" onclick={count += step}>
  Clicked {count} {count === 1 ? 'time' : 'times'}
</button>
<p>Double: {double}</p>
`

const USER = `state name = 'Winds'
derived greeting = \`Hello \${name}\`
`

/** Writes a project into `dir`, which must be missing or empty. Returns the files written, relative to `dir`. */
export function project(dir) {
  if (existsSync(dir) && readdirSync(dir).length) throw new Error(`${dir} is not empty.`)
  const name = path.basename(path.resolve(dir)).toLowerCase().replace(/[^a-z0-9._~-]+/g, '-')
  const manifest = {
    name,
    private: true,
    type: 'module',
    scripts: { dev: 'winds dev', build: 'winds build', preview: 'winds preview', check: 'winds check' },
    dependencies: { windsjs: `^${pkg.version}` },
    devDependencies: Object.fromEntries(['@tailwindcss/vite', 'tailwindcss', 'typescript', 'vite'].map((d) => [d, pkg.devDependencies[d]])),
  }
  const files = {
    'package.json': JSON.stringify(manifest, null, 2) + '\n',
    'src/app.css': '@import "tailwindcss";\n',
    'src/pages/_layout.winds': LAYOUT,
    'src/pages/index.winds': HOME,
    'src/pages/about.winds': ABOUT,
    'src/components/Counter.winds': COUNTER,
    'src/stores/user.winds': USER,
    'AGENTS.md': AGENTS + docs(),
    '.gitignore': 'node_modules\ndist\n',
  }
  for (const [file, text] of Object.entries(files)) write(path.join(dir, file), text)
  return Object.keys(files)
}

/** A page titled after its path, with a prop for each of its parameters; or a layout or an error page. */
function page(route) {
  const segs = route.split('/')
  if (segs.at(-1) === '_layout') return '<main>\n  <slot />\n</main>\n'
  if (segs.at(-1) === '_error') return 'prop status: number\nprop message: string\n\n<h1>{status}</h1>\n<p>{message}</p>\n'
  const params = segs.flatMap((s) => /^\[(?:\.\.\.)?(\w+)\]$/.exec(s)?.[1] ?? [])
  const word = segs.filter((s) => s[0] !== '[' && s !== 'index').at(-1) ?? 'home'
  const title = word[0].toUpperCase() + word.slice(1).replaceAll('-', ' ')
  const props = params.map((p) => `prop ${p}: string\n`).join('')
  return `${props}${props && '\n'}<head>\n  <title>${title}</title>\n</head>\n\n<h1>${title}</h1>\n${params.map((p) => `<p>{${p}}</p>\n`).join('')}`
}

// A folder or file name, a parameter, or a rest parameter, a layout or an error page at the end.
const PAGE = /^(?:(?:[a-z0-9][a-z0-9-]*|\[\w+\])\/)*(?:[a-z0-9][a-z0-9-]*|\[\w+\]|\[\.\.\.\w+\]|_layout|_error)$/

const kinds = {
  component: {
    name: [/^[A-Z][A-Za-z0-9]*$/, 'PascalCase, such as TodoItem'],
    folder: 'src/components',
    text: (name) => `prop title = '${name}'\n\n<section>\n  <h2>{title}</h2>\n  <slot />\n</section>\n`,
  },
  store: {
    name: [/^[a-z][A-Za-z0-9]*$/, 'camelCase, such as cart'],
    folder: 'src/stores',
    text: () => 'state items: string[] = []\nderived count = items.length\n\nfunction add(item: string) {\n  items.push(item)\n}\n',
  },
  page: { name: [PAGE, 'a path such as about, users/[id], docs/[...path] or users/_layout'], folder: 'src/pages', text: page },
}

/** Writes `src/components/<Name>.winds`, `src/stores/<name>.winds` or `src/pages/<path>.winds` under `root` and returns its path; never replaces a file. */
export function make(root, kind, name) {
  const k = kinds[kind]
  if (!k) throw new Error(`winds make adds a component, a store or a page. Got "${kind ?? ''}".`)
  if (kind === 'page') name = name?.replace(/^\//, '') || 'index'
  const [pattern, example] = k.name
  if (!pattern.test(name ?? '')) throw new Error(`A ${kind} name is ${example}. Got "${name ?? ''}".`)
  const file = path.join(root, k.folder, `${name}.winds`)
  const known = kind !== 'page' && findImports(root)[name]
  if (known || existsSync(file)) throw new Error(`${name} already exists: ${known ?? norm(path.relative(process.cwd(), file))}.`)
  write(file, k.text(name))
  return file
}
