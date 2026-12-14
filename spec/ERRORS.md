# Winds diagnostics

Every diagnostic has a stable code, the place that caused it, and a `help` line. `winds explain <code>` prints the section below for one code. A code keeps its meaning forever: a retired code is never reused.

| Range | Area |
|---|---|
| `W00xx` | TypeScript errors and internal errors |
| `W01xx` | Logic |
| `W02xx` | Markup syntax |
| `W03xx` | Compiler checks |
| `W04xx` | Lint rules and formatting |

`winds check --fix` rewrites every finding marked as fixable, then formats the file.

## W0001: TypeScript error

The logic, or an expression in the markup, is not valid TypeScript, or it breaks a rule of the language such as declaring the same name twice. The message comes from the TypeScript parser and points at the place it stopped.

Fix the code at that place. Winds adds only `prop`, `state`, `derived` and `effect` to TypeScript.

## W0002: Internal compiler error

The compiler produced code that it cannot read back, or the formatter produced a file that would not compile to the same page. This is a bug in Winds, not in your file. `winds fmt` leaves such a file as it is.

Please report it with the file that caused it.

## W0003: Type error

TypeScript found a type error in the file: a value of the wrong type, a property that does not exist, or a handler, `bind` or prop that does not fit where it is used. The message comes from `tsc`, with its own code at the end, and points at the place in the `.winds` file.

`winds check` runs TypeScript on each `.winds` file under `src/` with the project's `.ts` files, following the project's `tsconfig.json` when there is one. It checks:

- event handlers against the element's event, so `onclick={(e) => e.key}` is an error because a click has no `key`;
- `bind` against the value the element writes, so a `number` state bound to a text input is an error;
- the props and snippets passed to a component against the `prop`s it declares.

Fix the type at that place, or declare the value with the type it really has.

## W0101: `prop` inside a function or block

Props belong to the component, so `prop` is only allowed at the top level of the logic. `state`, `derived` and `effect` also work inside functions.

```winds
function setup() {
  prop size = 1   // W0101
}
```

Move the `prop` line to the top level: `prop size = 1`.

## W0102: Unclosed bracket in the logic

A `(`, `[` or `{` in the logic is never closed, so the compiler cannot tell where the markup starts.

Close every bracket before the first line of markup.

## W0201: Element is not closed

An element such as `<div>` has no closing `</div>`. Elements like `<input>` and `<br>` need none, and any element can close itself: `<div />`.

Add the closing tag.

## W0203: Unexpected closing tag

A closing tag such as `</div>` has no matching opening tag.

Remove it, or add the opening tag.

## W0204: Unexpected `}`

A `}` in markup text closes nothing.

Write `{'}'}` to print a literal brace.

## W0205: Unclosed `{`

An expression in the markup starts with `{` and never ends.

Close the expression with `}`.

## W0206: Block continuation in the wrong place

`@else`, `@empty`, `@then` and `@catch` continue a block and must come right after its closing `}`. `@case` and `@default` go inside `@switch { … }`.

```winds
@if (user) { <p>{user.name}</p> } @else { <p>Guest</p> }
@for (todo of todos) { <li>{todo.title}</li> } @empty { <p>Nothing yet</p> }
@await (load()) { <p>Loading…</p> } @then (data) { <p>{data}</p> } @catch (err) { <p>{err.message}</p> }
```

## W0207: Missing or unclosed `(`

`@if`, `@for`, `@switch`, `@await` and `@case` take their expression in parentheses, and the parentheses must close.

```winds
@if (count > 0) { <p>{count}</p> }
```

## W0208: Missing `{` for a block body

Every block body is in braces.

```winds
@if (ok) { <p>Yes</p> }
```

## W0209: Block is not closed

A block body opened with `{` has no closing `}`.

Add the `}` after the block's last node.

## W0210: `@for` needs `item of list`

`@for` reads `item of list`, then optional `key` and `index` parts. `in` is not supported.

```winds
@for (todo of todos; key todo.id; index i) { <li>{i + 1}. {todo.title}</li> }
```

## W0211: `track` instead of `key`

Winds names the identity of a `@for` item with `key`.

```winds
@for (item of items; key item.id) { <li>{item.name}</li> }
```

## W0212: Unknown `@for` option

After `item of list`, the options are `key expr` and `index name`, separated by `;`.

```winds
@for (item of items; key item.id; index i) { <li>{i}: {item.name}</li> }
```

## W0213: Content inside `@switch`

A `@switch` body holds only `@case` and `@default` blocks.

```winds
@switch (status) {
  @case ('open') { <b>Open</b> }
  @default { <span>Closed</span> }
}
```

## W0214: `@render` needs a call

`@render` renders a snippet by calling it, with or without arguments.

```winds
@render row(item)
@render header()
```

## W0215: Tag is missing its `>`

A tag such as `<div class="a"` never ends with `>` or `/>`.

Close the tag.

## W0216: More than one `<style>`

A component has at most one `<style>` block.

Merge the style blocks into one.

## W0217: `<script>` tag

Winds has no `<script>` wrapper. The logic is plain TypeScript at the top of the file, before the markup.

```winds
state count = 0

<button onclick={count++}>{count}</button>
```

## W0218: Unexpected character in a tag

A tag holds its name, attributes, and `>` or `/>`. Something else is in it.

Remove the character, or put the value in an attribute: `title="…"` or `title={…}`.

## W0219: Unclosed attribute quote

An attribute value starts with a quote and never ends, as in `class="btn`.

Add the closing quote.

## W0220: `@snippet` needs a name

```winds
@snippet row(item) { <li>{item.name}</li> }
```

## W0302: `derived` needs a value

A derived value is computed from its expression, so it needs one.

```winds
derived total = price * qty
```

To declare a value you assign later, use `state`.

## W0303: Destructuring in `@for`, `@then` or `@catch`

The item of `@for` and the value of `@then` and `@catch` are plain names. Read the fields inside the block.

```winds
@for (user of users) { <li>{user.name}</li> }
```

## W0304: Assigning a derived value

A `derived` value is recomputed from its expression whenever what it reads changes, so it cannot be assigned.

```winds
state qty = 1
derived total = price * qty
function reset() { qty = 0 }   // not `total = 0`
```

Assign to the state it is derived from, or declare it with `state`.

## W0305: Reactive declaration with destructuring

`state`, `derived` and `prop` take one plain name. Destructuring would copy the values once, and they would stop updating.

```winds
state user = { name: 'Ada', age: 36 }

<p>{user.name}</p>
```

## W0306: `export default` in a `.winds` file

The file itself is the default export: the component, or the store. Named exports such as `export const x = 1` are allowed and stay at module level.

Remove the `export default`.

## W0307: `$` is reserved

The compiled component imports the Winds runtime as `$`.

Rename your `$` to another name.

## W0310: Event handler needs an expression

An event attribute takes its handler in braces. A string is not run.

```winds
<button onclick={save}>Save</button>
<button onclick={count++}>Add</button>
```

## W0311: Unknown event modifier

The modifiers are `.prevent .stop .once .self .capture .passive`, and for keys `.enter .esc .space .tab .up .down .left .right`.

```winds
<form onsubmit.prevent={save}>…</form>
<input onkeydown.enter={send()} />
```

## W0312: `bind` or `ref` needs something to assign to

`bind` and `ref` write to their target, so it must be a variable or a property, not a call or a literal.

```winds
<input bind={text} />
<input bind={user.name} />
<canvas ref={canvas} />
<Dialog bind:open={show} />
```

## W0313: Snippet parameters must be plain names

Read the fields inside the snippet instead of destructuring them.

```winds
@snippet row(item) { <li>{item.name}</li> }
```

## W0314: `bind` on a component needs a prop name

On a component, `bind` names the prop it makes two-way.

```winds
<Counter bind:value={count} />
```

## W0315: `<window>` and `<document>` take only event handlers

```winds
<window onresize={measure()} />
<document onvisibilitychange={pause()} />
```

## W0316: Unknown component

A PascalCase tag is a component, and no component with this name exists. Components in `src/components/**` are found by file name; any other component needs an import, or a variable that holds it.

Check the name, put the file in `src/components/`, or import it.

## W0317: A store has no markup

A file in `src/stores/` is a store: logic only, with no markup and no `<style>`. Components show the store's data.

Move the markup into a component in `src/components/`, which reads the store by its name: `{cart.total}`.

## W0318: A store has no props

A store is created once, not by a parent, so nothing passes it props.

Keep its data in `state`, and change it in functions: `function load(id: string) { … }`.

## W0401: File is not formatted

`winds fmt` would change this file. The finding points at the first line that changes.

Run `winds fmt`, or `winds check --fix`.

## W0402: `className` or `htmlFor`

Winds uses the HTML attribute names. `--fix` renames them.

```winds
<label class="field" for="email">Email</label>
```

## W0403: Event handler from another framework

`onClick`, `@click`, `v-on:click`, `on:click` and `(click)` are written `onclick` in Winds: `on` plus the lowercase event name, with modifiers after a dot. `--fix` rewrites them, and Svelte's `|preventDefault` becomes `.prevent`.

```winds
<form onsubmit.prevent={save}>
  <input onkeydown.enter={send()} />
</form>
```

## W0404: Attribute binding from another framework

Winds attributes take `{expression}` or `"text"`, with no prefix on the name. `--fix` rewrites Vue's `:title` and `v-bind`, Angular's `[title]`, `v-show` (`hidden`), `v-html` (`innerHTML`), `v-text` (`textContent`), `bind:this` (`ref`), and merges `:class`, `[ngClass]`, `[class.x]` and `class:x` into one `class`.

```winds
<h1 title={title} class={['head', { big: count > 3 }]} hidden={!visible}>{title}</h1>
```

Other prefixes, like `#slot`, `v-slot` or `style:color`, have no single rewrite: write the attribute by hand.

## W0405: Two-way binding from another framework

`v-model` and `[(ngModel)]` are `bind` in Winds; `v-model:open` and `[(open)]` are `bind:open`. `bind` picks value, checked or number from the element. `--fix` rewrites them when they have no modifiers.

```winds
<input bind={name} />
<Dialog bind:open={show} />
```

## W0406: `v-if` or `*ngIf`

Conditions are `@if` blocks around the markup. `--fix` turns a `v-if`, `v-else-if`, `v-else` chain of siblings into one block.

```winds
@if (count > 3) {
  <p>Big</p>
} @else {
  <p>Small</p>
}
```

## W0407: `v-for` or `*ngFor`

Lists are `@for` blocks, with an optional `key` and `index`. `--fix` moves `:key` into the block.

```winds
@for (item of items; key item.id; index i) {
  <li>{i}: {item.name}</li>
}
```

## W0408: JSX in markup

Markup goes straight in the file, not inside `{}`. `--fix` turns `{a && <X />}` and ternaries into `@if`, `{items.map(…)}` into `@for`, and removes fragments `<>…</>`.

```winds
@if (open) {
  <Menu />
}
@for (item of items; key item.id) {
  <li>{item.name}</li>
}
```

## W0409: Svelte block tag

Blocks start with `@`. `--fix` rewrites `{#if}`, `{#each}`, `{#await}` and `{#snippet}` with their `{:else}` branches, `{@render x()}`, and `{@html x}` when it is the only content of an element.

```winds
@for (item of items; key item.id) {
  <li>{item.name}</li>
} @empty {
  <li>None</li>
}
<p innerHTML={html}></p>
```

`{#key}`, `{@const}` and `{@debug}` have no Winds form: compute values in the logic with `derived`.

## W0410: Double braces

Expressions take one pair of braces. `--fix` removes the extra pair.

```winds
<p>{count}</p>
```

## W0411: React hook

Winds has no hooks. `--fix` rewrites them:

- `const [count, setCount] = useState(0)` becomes `state count = 0`, and `setCount(x)` becomes `count = x`;
- `useMemo` becomes `derived`, and `useCallback` the plain function;
- `useRef` becomes a `let` that `ref={…}` fills, without `.current`;
- `useEffect` becomes `effect`; with `[]` deps, the body runs inside `untrack`.

```winds
state count = 0
derived double = count * 2

effect {
  document.title = `${count}`
}
```

## W0412: Vue reactivity API

Winds tracks plain variables. `--fix` turns `ref` and `reactive` into `state`, `computed` into `derived`, `watchEffect` into `effect`, `defineProps` into `prop` lines, and drops `.value` and `props.`. `watch` has no rewrite: use an `effect` that reads the value.

```winds
prop title: string
state count = 0
derived double = count * 2
```

## W0413: Svelte runes or Svelte 4 reactivity

Winds needs no runes. `--fix` turns `$state` into `state`, `$derived` into `derived`, `$effect` into `effect`, `$props()` and `export let` into `prop` lines, `$: x = …` into `derived`, and other `$:` statements into `effect`. In a Svelte 4 file, a top-level `let` becomes `state`.

```winds
prop title: string
state count = 0
derived double = count * 2
```

## W0414: `<img>` without `alt`

Screen readers read `alt` in place of the image.

```winds
<img src="/logo.png" alt="Winds" />
<img src="/divider.png" alt="" />
```

Write `alt=""` when the image is decoration.

## W0415: Click handler without keyboard access

A keyboard cannot reach or press an element like `<div>` with only `onclick`.

```winds
<button onclick={open()}>Open</button>
```

If it must stay a `<div>`, add `role="button"`, `tabindex="0"` and an `onkeydown` handler. When the keyboard has another way to do the same, as Esc closes a modal, mark the element `role="presentation"`:

```winds
<window onkeydown.esc={open = false} />
<div class="backdrop" role="presentation" onclick.self={open = false}>…</div>
```

## W0416: Button or link without text

A screen reader has nothing to say for an empty `<button>` or `<a href>`, as for one that holds only an icon.

```winds
<button aria-label="Close"><svg>…</svg></button>
```

## W0417: Form field without a label

A screen reader names an `<input>`, `<select>` or `<textarea>` by its label.

```winds
<label>Name <input bind={name} /></label>
<label for="email">Email</label>
<input id="email" bind={email} />
<input bind={query} aria-label="Search" />
```

A `placeholder` names the field too, but it disappears once the user types, so a label is better.

## W0418: `<template>` wrapper

A `.winds` file holds its markup at the top level, after the logic. `--fix` removes the wrapper.

```winds
state count = 0

<button onclick={count++}>{count}</button>
```
