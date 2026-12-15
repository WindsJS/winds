# Winds language spec (v0)

Winds is a compiled front-end framework. A `.winds` file holds one component (or one store). The Rust compiler turns it into plain JavaScript that clones DOM templates and updates them through fine-grained signals. There is no virtual DOM.

Design rules: one way per task, a spec small enough to paste into any AI agent, and tooling that turns habits from other frameworks into Winds.

## 1. File layout

A component file has up to three parts, always in this order:

1. **Logic**: TypeScript, no wrapper tag.
2. **Markup**: HTML with `{expressions}` and `@` blocks.
3. **Style**: one `<style>` block, scoped to the component.

```winds
prop name = 'world'
state count = 0

<button onclick={count++}>Hello {name}: {count}</button>

<style>
  button { font-weight: bold }
</style>
```

The logic ends at the first line, outside any bracket, string or comment, that starts with `<` followed by a letter, `<!--`, or one of `@if @for @switch @await @snippet @render`. Markup therefore cannot start with bare text: put text inside an element.

The file name is the component name: `TodoItem.winds` is `<TodoItem />`.

## 2. Logic

The logic is TypeScript plus four keywords. Everything else is plain TypeScript.

| Keyword | Meaning |
|---|---|
| `prop name: T` | Required prop. |
| `prop name = v` | Optional prop with a default value. `prop size: 'sm' \| 'lg' = 'sm'` also gives it a type. |
| `prop name?: T` | Optional prop without a default (`undefined`). |
| `prop ...rest` | All attributes not declared as props. |
| `state x = v` | Reactive state. Objects and arrays are deeply reactive: `list.push(x)` and `user.name = 'A'` update the page. |
| `derived x = expr` | Read-only value computed from state and props. It is lazy and cached. |
| `effect { … }` | Runs after the component is in the page, then again whenever state it read changes. `return () => …` inside it registers a cleanup that runs before the next run and on destroy. |

- Props are reactive. Assigning to a prop changes it locally, unless the parent bound it with `bind:name={x}`, in which case the parent's value changes.
- `prop` is only allowed at the top level. `state`, `derived` and `effect` also work inside functions, which makes reusable logic possible:
  ```ts
  function counter(start = 0) {
    state n = start
    return { get n() { return n }, inc() { n++ } }
  }
  ```
- `untrack(() => expr)` reads state without subscribing to it.
- `import` and `export` statements are module level. Any other code runs once per component instance.

## 3. Markup

### Text and expressions

- `{expr}` inserts any expression as text. `null`, `undefined` and `false` print nothing.
- Raw HTML is never inserted from text. Use the `innerHTML={html}` property when you trust the HTML.
- Whitespace at the start and end of an element, a block body or the file is removed, so `<p> Hi </p>` renders `Hi`; write `Hello <b>world</b>`, not `Hello<b> world</b>`. Whitespace between tags that contains a line break is removed. Other runs of whitespace collapse to one space. `<pre>` and `<textarea>` keep their whitespace.
- Comments use `<!-- -->` and are removed from the output.

### Attributes

| Form | Example |
|---|---|
| Static | `placeholder="What next?"` |
| Expression | `disabled={!text}` |
| Interpolated | `href="/users/{id}"` |
| Shorthand | `{title}` is `title={title}` |
| Spread | `{...rest}` |

- `false`, `null` and `undefined` remove the attribute. `true` sets an empty boolean attribute.
- `class` takes a string, an array or an object: `class={['btn', { active: on }]}`.
- `style` takes a string or an object: `style={{ color, fontSize: size + 'px' }}`.
- `ref={el}` assigns the DOM element to `el` (a `state` or a plain `let`).
- `innerHTML`, `textContent`, `value`, `checked`, `selected`, `indeterminate` and `muted` are set as DOM properties.

### Events

`on<event>={handler}`, with the event name in lowercase, as in HTML.

- A function name, a member like `cart.add`, or an arrow function is called with the event.
- Anything else is a statement that runs when the event fires, with `event` in scope: `onclick={count++}`, `onclick={select(item)}`.
- Modifiers chain after the name: `onsubmit.prevent={save}`, `onkeydown.enter={send}`.
  - `.prevent .stop .once .self .capture .passive`
  - Keys: `.enter .esc .space .tab .up .down .left .right`
- `<window onresize={…} />` and `<document onvisibilitychange={…} />` listen globally, and stop when the component is destroyed.

### Binding

- `bind={x}` binds the element's natural value, decided by the element:
  - text inputs, `<textarea>`, `<select>`: `value` (an array for `<select multiple>`);
  - `type="number"` and `type="range"`: a number;
  - `type="checkbox"`: `checked`, or a group when `x` is an array (the box's `value` is added or removed);
  - `type="radio"`: a group (`x` becomes the checked box's `value`);
  - `type="file"`: `files`.
- `bind:prop={x}` binds any other property, such as `<dialog bind:open={show}>` or `<details bind:open={more}>`.
- On a component, `bind:name={x}` makes the prop `name` two-way.

The target of a binding must be assignable: a `state`, a prop, or a member such as `todo.done`.

### Components

- A PascalCase tag is a component. Components in `src/components/**` are imported automatically; their names must be unique across that folder.
- A PascalCase variable (a prop, state or import) renders that component, and the page updates when it changes.
- Children inside a component tag are rendered where the child writes `<slot />`. The content of `<slot>Fallback</slot>` shows when there are no children.
- Snippets are named, reusable pieces of markup:
  ```winds
  <!-- parent -->
  <List items={users}>
    @snippet row(user) { <b>{user.name}</b> }
  </List>

  <!-- List.winds -->
  import type { Snippet } from 'windsjs'
  prop items: User[]
  prop row: Snippet<[User]>
  <ul>
    @for (item of items) { <li>@render row(item)</li> }
  </ul>
  ```
  A `@snippet` written at the top level of the markup is local to the file and can be rendered with `@render` anywhere in it.

### Components of other frameworks

A component imported from a `.jsx` or `.tsx` file is a React component, from a `.vue` file a Vue component, from a `.svelte` file a Svelte component, and from a `.tsrx` file a Ripple component. It is used like a Winds component:

```winds
import Chart from '~/lib/Chart.tsx'
import Toggle from '~/lib/Toggle.vue'

state on = false

<Chart points={data} onPick={select(point)}>
  <em>Shown inside the chart</em>
</Chart>
<Toggle bind:value={on} />
```

- It renders again when a prop it gets changes. Its props keep the names its framework uses, such as `className` and `onClick` on a React component.
- Children are passed as React's `children`, Vue's default slot, Svelte's `children` snippet and Ripple's `children`. Snippets are not passed.
- `bind:name` binds a Vue `v-model:name` and a Svelte `$bindable` prop.
- The project installs the framework and its Vite plugin (`@vitejs/plugin-react` and `react-dom`, `@vitejs/plugin-vue`, `@sveltejs/vite-plugin-svelte`, `@ripple-ts/vite-plugin`). Without a `vite.config`, `winds dev` and `winds build` add the plugins of those installed.
- The server sends an empty element in its place, and the browser renders the component into it.
- A component from an npm package, or from a file with another extension, goes through its framework's adapter: `const Button = react(MuiButton)` with `import { react } from 'windsjs/react'`. The adapters are `react` from `windsjs/react`, `vue` from `windsjs/vue`, `svelte` from `windsjs/svelte` and `ripple` from `windsjs/ripple`. A variable that holds one of these components holds its adapter's result too: `state View = react(Chart)`.
- `winds check` checks the props of a React component. Those of the others are not checked.

### `<head>`

- `<head>` in a component adds its children, such as `<title>` and `<meta>`, to the document's `<head>` while the component is on the screen. A page's come before its layout's, so the page's `<title>` wins.
- The server writes them into the HTML of the page. They get no scope class.

## 4. Blocks

```winds
@if (user) { … } @else if (guest) { … } @else { … }

@for (todo of todos; key todo.id; index i) { … } @empty { … }

@switch (status) {
  @case ('open') { … }
  @case ('done', 'closed') { … }
  @default { … }
}

@await (promise) { Loading… } @then (data) { … } @catch (err) { … }
```

- `@for` needs only `item of list`. `key` defaults to the item itself; give an id for lists of objects that get replaced. `index` names the position. `@empty` renders when the list is empty.
- `@switch` compares with `===`. A `@case` can list several values.
- `@await` shows its first part while the promise is pending. `@then` and `@catch` are optional.

## 5. Stores

A `.winds` file in `src/stores/` is a store: logic, with no markup and no `<style>` (W0317). Any file uses it under its file name, without importing it.

```winds
// src/stores/cart.winds  → cart.items, cart.total, cart.add(item)
state items: Item[] = []
derived total = items.reduce((sum, i) => sum + i.price * i.qty, 0)
function add(item: Item) { items.push(item) }
```

- Everything at a store's top level is public. Markup that reads a store's `state` or `derived` updates when it changes.
- Only a `state` can be set from outside: `cart.items = []`. Other names are read-only.
- A store has one instance, created when a file first uses it, so its state lasts from page to page. Its `effect`s run once its top level has run, and keep running.
- A store has no props (W0318). A named export, such as `export const LIMIT = 10`, is also a module export.
- On the server, each page rendered gets its own instance of each store, so data never leaks between requests. The server runs `load()` before that, so `load()` cannot use a store.

## 6. Pages and routing

A `.winds` file in `src/pages/` is a page, and its path is its URL:

```
src/pages/index.winds           → /
src/pages/about.winds           → /about
src/pages/users/[id].winds      → /users/:id   (prop id)
src/pages/docs/[...path].winds  → /docs/*      (prop path: the rest, such as a/b)
src/pages/_layout.winds         → wraps the pages of its folder and below; renders <slot />
src/pages/_error.winds          → errors and unknown URLs, for its folder and below
```

- A static name matches before a parameter, and a parameter before `[...rest]`. Two files for one URL get a warning, and the first by name is used.
- A page receives each parameter, decoded, as a prop of the same name.
- `export async function load({ params, url, fetch })` runs before the page shows. The object it returns is passed to the page as props, next to the parameters. It runs on the server for the first page a browser loads, and in the browser on later navigation. Its result reaches the browser as JSON, so it must survive `JSON.stringify`. On the server, `fetch` takes a URL relative to the page's.
- An error thrown in `load()` shows the nearest `_error.winds`, with the props `status` (the error's `status`, else 500) and `message`. Throw `{ status: 404, message: 'No such post' }` for a missing item. A URL with no page shows it with status 404. Without an `_error.winds`, a heading shows the status and the message.
- Layouts nest from the outermost folder in. A layout stays on the screen, with its state, while the pages inside it change. The page is created again on each navigation.
- A click on an `<a href>` to a page of the app shows that page without a reload. The browser handles links with `target`, `download` or `rel="external"`, links to other sites, and clicks with a modifier key. A link to a URL with no page loads it in full.
- Built-ins, used without an import: `navigate(url, { replace })` shows a page from code. `route.path`, `route.params` and `route.query` (a `URLSearchParams`) describe the URL on the screen, and markup that reads them updates on navigation.
- Back and forward show the page of the URL and restore its scroll position. A new page starts at the top, or at the element its `#hash` names.
- The dev server and the build write the HTML page and the entry script, which also loads `src/app.css`. A project with its own `index.html` uses that instead: `<script type="module" src="/@winds/entry.js"></script>` starts the router, and a project without pages mounts its root component with `mount(App, document.getElementById('app'))` from `windsjs`.
- The server renders each page to HTML, with its layouts and its `<head>` content, and the browser takes that HTML over instead of rendering it again (hydration). The dev server does the same.
- So the logic of a page and of its components also runs on the server, once: `effect`s do not run there, and nothing updates. Use `window`, `document` and `localStorage` in an `effect` or an event handler. When the server's HTML differs from what the browser renders, the browser renders the page again and warns in the console.
- `winds build` writes the browser's files to `dist/client`, and the server to `dist/server/index.js`. Its default export is `{ fetch(request) }`, which Bun, Deno and edge runtimes serve as it is; on Node, `serve(app, { dir: 'dist/client', port })` from `windsjs/node` serves it and the files. `winds preview` runs it. `dist/client` alone also works as a single-page app.
- `winds build --static` also writes the HTML of each page to `dist/client`, from `/` and each page without parameters through the links they contain, and a `404.html`. Any static host can serve that folder. A file served for another URL, such as `404.html` or a page with a query, shows the page for its own URL once its script runs.

## 7. Styles

- `<style>` is scoped: selectors only match elements of this component. `:global(.x)` matches anywhere.
- Global CSS lives in `src/app.css`. With pages, the generated entry loads it; a project with its own entry script imports it there. `winds new` sets up Tailwind CSS v4: `src/app.css` holds `@import "tailwindcss";`, and its classes work in every `.winds` file, beside scoped `<style>`. Without a `vite.config`, `winds dev`, `build` and `preview` add Tailwind's Vite plugin when the project has `@tailwindcss/vite`; a project with a `vite.config` adds it there.

## 8. Project layout

```
src/pages/        pages: the file path is the URL
src/components/   components, auto-imported by file name
src/stores/       stores, auto-imported by file name
src/lib/          plain TypeScript, imported as ~/lib/…
src/app.css       global CSS
public/           static files
AGENTS.md         instructions for AI agents
```

No config file is needed: without a `vite.config`, the `winds` CLI runs Vite with the Winds plugin. With `src/pages/`, no `index.html` is needed either.

## 9. Tooling

- `winds dev [root]`, `winds build [root]`, `winds preview [root]`: Vite 8 with the Winds plugin. They take Vite's `--port`, `--host`, `--open`, `--strictPort`, `--base`, `--mode`, `--outDir`, `--emptyOutDir` and `--sourcemap`. `winds build --static` also writes each page as HTML (section 6).
- `winds dev` updates an edited component in place, without a reload. Each mounted instance re-renders and keeps the values of its `state` by name; a renamed `state` starts from its new initial value. The components inside it are created again, so their state starts over. An edit to `<style>` alone swaps the CSS and leaves the DOM as it is. An edited store keeps the values of its `state`s by name, stops the effects of its old version, and re-renders the components that use it. A new or deleted page, component or store, or `src/app.css`, reloads the page.
- The compiled JS has a source map to the `.winds` file, so the browser's debugger and stack traces show the source. `winds build --sourcemap` writes the maps of a build.
- `winds check [paths]` checks every `.winds` file under the paths (default: the current folder): syntax, compiler checks, lint rules, formatting and types. It lists each problem as `file:line:column code message` with its help line, and exits with 1 when there are problems. `--json` prints an array of `{ file, line, column, code, message, help, fixable }` instead; lines and columns start at 1, and `fixable` is there only when it is true.
- `winds check --fix` first rewrites what it can, formats the file, and writes the files it changed; then it lists the problems left. A fix that would overlap another waits for the next round, and a file gets at most 10 rounds.
- `winds explain <code>` prints the documentation of a diagnostic code from `spec/ERRORS.md`.
- `winds fmt [paths]` formats every `.winds` file under the paths in place. `--check` changes nothing and exits with 1 when a file is not formatted. A file with syntax errors is left as it is and its errors are listed. `--json` prints `{ changed, problems }`.
- The format has no options: 2-space indent, 100 columns, single quotes and no semicolons in TypeScript. Logic, markup and `<style>` come in that order, a blank line apart. dprint formats the TypeScript and malva the CSS. In markup, the formatter changes only whitespace that renders the same, so a formatted file compiles to the same code; it keeps blank lines between nodes and breaks an element over lines when it is too long or the source broke it.
- The lint rules (`W04xx`) find habits from React, Vue, Svelte and Angular, such as `className`, `onClick`, `v-if`, `{#each}`, hooks, runes and JSX in markup, and rewrite them into Winds. They also find missing accessibility basics: `alt` on images, text in buttons and links, labels on form fields, and keyboard access for click handlers. A `<script>` or `<template>` wrapper is unwrapped, so a Vue or Svelte component becomes a Winds file.
- `winds new <folder>` writes a project: `package.json`, `src/app.css`, a layout and two pages, a component, a store, `.gitignore`, and an `AGENTS.md` that holds `llms.txt` for AI agents.
- `winds make component <Name>` adds `src/components/<Name>.winds`, `winds make store <name>` adds `src/stores/<name>.winds`, and `winds make page <path>` adds `src/pages/<path>.winds`, to the project around the current folder. A page path is like `about`, `users/[id]` (the page gets `prop id: string`), `docs/[...path]`, `users/_layout` or `users/_error`. None replaces a file or reuses a name.
- `winds mcp` serves the tools `docs`, `check`, `fmt`, `explain` and `make` to AI agents over MCP (stdio). They act only inside the folder it runs in.
- `winds lsp` is a language server for editors, over stdio. As a file is edited, it reports the problems `winds check` reports, except types; it formats the file, and offers the fix of each problem as a quick fix and every fix at once as `source.fixAll.winds`. `editors/vscode` is the VS Code extension that runs it.
- `winds help` lists the commands; `winds --version` prints the version.
- The types: `winds check` writes each `.winds` file under `src/` as TypeScript into `node_modules/.winds/types` and runs `tsc` from TypeScript 7 on it, with the project's `.ts` files and its `tsconfig.json` (`strict` when there is none). Each error is a `W0003` at its place in the `.winds` file. Handlers are checked against the element's event, `bind` against the value the element writes, and the props and snippets passed to a component against its `prop`s. TypeScript comes from the project, or else from Winds; without it, the types are skipped with a warning.
- Diagnostics have a stable code (`W0001`…), an exact span, a message, a `help` line and, where possible, fix edits.

## 10. Implementation notes (Phase 0 results)

- **npm name.** `winds` is taken on npm. The package is `windsjs`; its CLI binary is still `winds`.
- **Keyword desugar.** Keywords are replaced by text of the same length so TypeScript parsers see valid code at the original offsets: `state`→`let  `, `derived`→`let    `, `prop`→`let `, `effect`→six spaces (the block becomes a plain block; parsed with `allow_return_outside_function`). In a prop, `?` and `...` become spaces. A keyword only counts when it starts a statement and is followed on the same line by a name (or `{` for `effect`); `state in obj`, `prop as T` and similar stay plain identifiers.
- **Formatter.** The `oxc_formatter` crate is an empty 0.0.0 placeholder, so the formatter uses `dprint-plugin-typescript` for TypeScript and `malva` for CSS. oxc follows the version dprint uses, so the addon holds one copy of the parser. Before it writes, the formatter parses its output and checks that the tree, the text and every space that renders are the same; otherwise it reports W0002 and leaves the file alone.
- **CSS.** Scoping is a small selector rewriter in the compiler; it adds a `w-<hash>` class to every compound selector. Vite already minifies CSS, so lightningcss is not needed.
- **Signals.** The runtime wraps `alien-signals` 3 (1.9 KB gzip).
- **Native addon.** `winds_napi` (napi-rs 3) builds with MSVC on Windows and loads in Node 26 and Bun 1.4. `bun run build:native` copies it to `packages/windsjs/native/winds.<platform>-<arch>.node`.
