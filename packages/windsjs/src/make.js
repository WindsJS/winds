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

const APP = `<main>
  <h1>{user.greeting}</h1>
  <input bind={user.name} aria-label="Name" />
  <Counter step={2} />
</main>

<style>
  main {
    margin: 4rem auto;
    max-width: 32rem;
  }
</style>
`

const COUNTER = `prop step = 1
state count = 0
derived double = count * 2

<button onclick={count += step}>Clicked {count} {count === 1 ? 'time' : 'times'}</button>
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
    devDependencies: { vite: pkg.devDependencies.vite },
  }
  const files = {
    'package.json': JSON.stringify(manifest, null, 2) + '\n',
    'index.html': `<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>${name}</title>
  </head>
  <body>
    <div id="app"></div>
    <script type="module" src="/src/main.js"></script>
  </body>
</html>
`,
    'src/main.js': `import { mount } from 'windsjs'
import './app.css'
import App from './App.winds'

mount(App, document.getElementById('app'))
`,
    'src/app.css': 'body {\n  font-family: system-ui, sans-serif;\n}\n',
    'src/App.winds': APP,
    'src/components/Counter.winds': COUNTER,
    'src/stores/user.winds': USER,
    'AGENTS.md': AGENTS + docs(),
    '.gitignore': 'node_modules\ndist\n',
  }
  for (const [file, text] of Object.entries(files)) write(path.join(dir, file), text)
  return Object.keys(files)
}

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
}

/** Writes `src/components/<Name>.winds` or `src/stores/<name>.winds` under `root` and returns its path; never replaces a file. */
export function make(root, kind, name) {
  const k = kinds[kind]
  if (!k) throw new Error(`winds make adds a component or a store. Got "${kind ?? ''}".`)
  const [pattern, example] = k.name
  if (!pattern.test(name ?? '')) throw new Error(`A ${kind} name is ${example}. Got "${name ?? ''}".`)
  const file = path.join(root, k.folder, `${name}.winds`)
  const known = findImports(root)[name]
  if (known || existsSync(file)) throw new Error(`${name} already exists: ${known ?? norm(path.relative(process.cwd(), file))}.`)
  write(file, k.text(name))
  return file
}
