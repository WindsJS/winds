# Winds

The front-end framework for AI: small enough to learn from one page, strict enough that AI-written code works the first time.

A `.winds` file is one component: TypeScript logic, HTML markup and scoped CSS, in that order. A Rust compiler built on [oxc](https://oxc.rs) turns it into plain DOM code driven by fine-grained signals. There is no virtual DOM.

```winds
state count = 0
derived double = count * 2

<button onclick={count++}>Clicked {count} times</button>
<p>Double: {double}</p>

<style>
  button { font: inherit }
</style>
```

> **Status: early development.** Nothing is on npm yet. The compiler's DOM output with source maps, the runtime, the Vite plugin with hot updates, and the CLI work: `winds dev | build | preview | check [--fix] | fmt | explain | new | make | mcp`. See the [roadmap](#roadmap).

## Why Winds

- **Write less.** TypeScript plus four keywords (`prop`, `state`, `derived`, `effect`), `@if`/`@for`/`@switch`/`@await` blocks, and HTML-style events and bindings. Components in `src/components/` need no import.
- **One way per task.** The whole language fits in [`spec/llms.txt`](spec/llms.txt), about 2,000 tokens, small enough for an AI agent to keep in context. [`spec/SPEC.md`](spec/SPEC.md) is the full spec.
- **Bring your components.** A component written for React, Vue, Svelte or Ripple is a tag in Winds markup: import it from its `.tsx`, `.vue`, `.svelte` or `.tsrx` file and pass it state, callbacks and children.
- **Errors that say what to do.** Every diagnostic has a stable code (`W0304`), an exact location and a help line.
- **Small output.** Static HTML is cloned from templates, and only the nodes that read state update. A hello world with state ships 2.79 KB of JavaScript (gzip), TodoMVC 5.90 KB (Vite 8 production build, December 2026): under a third of the same apps in Svelte, Solid or Vue Vapor ([benchmarks](#benchmarks)). `bun run size` fails when they pass 3 KB and 7 KB.
- **Fast builds.** The Rust compiler turns a component into DOM code and a source map in about 0.2 ms on one thread (`cargo bench -p winds_compiler`, December 2026).

Winds takes compile-away reactivity and scoped CSS from Svelte, `bind` and event modifiers from Vue, `{expressions}` and keys from React, TypeScript-first blocks from Ripple, built-in control flow from Angular, and conventions with auto-imports from Laravel.

## Try it

You need Rust, Bun 1.4+ and Node 22+.

```sh
bun install
bun run build:native   # builds the compiler addon
cd examples/todomvc
bun run dev
```

## Repository

| Path | Contents |
|---|---|
| `crates/winds_syntax` | Parser for `.winds` files |
| `crates/winds_compiler` | Compiler: DOM code and scoped CSS |
| `crates/winds_fmt` | Formatter |
| `crates/winds_lint` | Lint rules and their fixes, behind `winds check` |
| `crates/winds_napi` | Node addon that exposes the compiler |
| `packages/windsjs` | Runtime, Vite plugin and the `winds` CLI (npm name `windsjs`) |
| `editors/vscode` | The VS Code extension: highlighting, plus the problems, formatting and fixes of `winds lsp` |
| `examples/` | `counter`, `todomvc`, `blog`, and `interop`, a page with React, Vue, Svelte and Ripple components |
| `bench/size` | The counter and TodoMVC in Svelte, Solid and Vue Vapor, to compare sizes |
| `bench/jfb` | A [js-framework-benchmark](https://github.com/krausest/js-framework-benchmark) keyed entry, a script that times it against vanilla JS, and the benchmark itself as a submodule |
| `bench/ai-eval` | The AI eval: 20 tasks a model answers with `llms.txt` as its only guide, graded by `winds check` |
| `e2e/` | Browser tests: Playwright on headless Chromium and on [obscura](https://github.com/h4ckf0r0day/obscura) |
| `spec/SPEC.md` | The language |
| `spec/llms.txt` | The language in about 2,000 tokens, for AI agents |

Run every check with `bun run verify`, after installing the test browsers once with `bun run e2e:install`. Working with an AI agent? See [AGENTS.md](AGENTS.md). The terms are in [GLOSSARY.md](GLOSSARY.md).

## Benchmarks

### Size

The same counter and TodoMVC in each framework, built for production with Vite 8, December 2026. The table counts JavaScript only, gzipped: each framework puts its CSS in a separate file.

| JS, gzip | Winds | Svelte 5.61.0 | Solid 2.0.5 | Vue Vapor 3.6.0-rc.19 |
|---|---:|---:|---:|---:|
| counter | 2.79 kB | 11.81 kB | 11.80 kB | 17.74 kB |
| todomvc | 5.90 kB | 18.86 kB | 23.34 kB | 25.52 kB |

Run it with `bun install && node run.js` in `bench/size`. CI writes the table to the summary of each run.

### Speed

The js-framework-benchmark keyed entry in `bench/jfb/winds`, timed against the benchmark's vanilla JS entry the way the benchmark's own runner times it: a Chromium trace from the click to the next frame, with its warmups and CPU throttling. Median of 10 runs on headless Chromium, December 2026; lower is better. The numbers come from `bench/jfb/run.js`, not from the benchmark's official results.

| ms | vanilla JS | Winds | Winds / vanilla JS |
|---|---:|---:|---:|
| create rows | 36.0 | 40.5 | 1.13 |
| replace all rows | 38.7 | 42.8 | 1.11 |
| partial update | 22.8 | 24.7 | 1.08 |
| select row | 9.1 | 10.3 | 1.13 |
| swap rows | 26.5 | 28.1 | 1.06 |
| remove row | 21.9 | 23.1 | 1.05 |
| create many rows | 391.9 | 420.0 | 1.07 |
| append rows to large table | 41.4 | 45.8 | 1.11 |
| clear rows | 17.0 | 19.6 | 1.16 |
| geometric mean | | | 1.10 |

The goal is to be within 10% of vanilla JS. Run it with `node bench/jfb/run.js`, after `bun run e2e:install`.

### AI eval

A model does the 20 tasks in `bench/ai-eval/tasks.js` with `spec/llms.txt` as its only guide, and `winds check` grades each answer as written, then after `winds check --fix`. December 2026:

| Model | First try | After `--fix` |
|---|---:|---:|
| gpt-6.3-astra, medium effort, through the Codex CLI | 10/20 | 20/20 |

Every answer that failed on the first try failed only on formatting (W0401), which `--fix` rewrites. The goal is 90% after `--fix`. Run it with `bun run eval`, which uses the Claude API, or `bun run eval --codex <model> --effort <level>`.

## Roadmap

- [x] Language spec, `llms.txt` and parser
- [x] Compiler (DOM output, scoped CSS), runtime, Vite plugin, `winds dev | build | preview`
- [x] `winds check --json`, with types checked by TypeScript 7, and `winds explain <code>`
- [x] `winds fmt`, with no options
- [x] `winds check --fix`, which rewrites React, Vue, Svelte and Angular habits into Winds
- [x] Source maps to `.winds` files, and hot updates that keep component state
- [x] Stores, shared by the whole app
- [x] File-based routing: pages, layouts, error pages and `load()`
- [x] `<head>`, server-side rendering with hydration (Node, Bun and any `fetch` runtime) and static export
- [x] `winds new` (with Tailwind CSS v4), `winds make component | store | page` and `winds mcp`, an MCP server for AI agents
- [x] An AI evaluation suite: `bun run eval`
- [x] Size and compile-time benchmarks
- [x] A js-framework-benchmark entry
- [x] A VS Code extension, and `winds lsp`, a language server for any editor
- [x] Components of React, Vue, Svelte and Ripple in Winds markup
- [ ] The first release, on npm and GitHub: on hold

Next, most needed first in each area:

- **App:**
  - [ ] Server-only `load`, server routes (`GET` and `POST` exports) and form actions
  - [ ] `redirect`, layout guards, a request hook, and environment variables split into public and private
  - [ ] Data refresh after a change, signed-cookie sessions and CSRF protection
  - [ ] Link prefetch, streaming server-side rendering, and per-page static or server rendering
- **Runtime:**
  - [ ] `@try` and `@catch` around markup that can throw
  - [ ] `context<T>()`, for values passed down the component tree
  - [ ] Enter and leave transitions
  - [ ] Reactive `Map`, `Set` and `Date`
- **Tooling:**
  - [ ] Prebuilt compiler binaries for each platform, a WebAssembly fallback, and a release pipeline on GitHub-hosted runners
  - [ ] Editor completions from TypeScript 7, and the extension on the VS Code Marketplace and Open VSX
  - [ ] A docs site with a tutorial
  - [ ] Component tests: `render()` from `windsjs/testing`, for Vitest and Bun
  - [ ] `npm create winds`
  - [ ] Contributing guide, code of conduct, security policy and issue templates
- **Speed:**
  - [ ] Compile a component in about 0.1 ms on one thread: parse the module once, not twice

## License

[MIT](LICENSE): use Winds and what you build with it in any project, commercial or not, as with React, Vue and Svelte.
