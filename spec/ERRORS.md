# Winds diagnostics

Every diagnostic has a stable code, the place that caused it, and a `help` line. `winds explain <code>` prints the section below for one code. A code keeps its meaning forever: a retired code is never reused.

| Range | Area |
|---|---|
| `W00xx` | TypeScript errors and internal errors |
| `W01xx` | Logic |
| `W02xx` | Markup syntax |
| `W03xx` | Compiler checks |

## W0001: TypeScript error

The logic, or an expression in the markup, is not valid TypeScript, or it breaks a rule of the language such as declaring the same name twice. The message comes from the TypeScript parser and points at the place it stopped.

Fix the code at that place. Winds adds only `prop`, `state`, `derived` and `effect` to TypeScript.

## W0002: Internal compiler error

The compiler produced code that it cannot read back, or the formatter produced a file that would not compile to the same page. This is a bug in Winds, not in your file. `winds fmt` leaves such a file as it is.

Please report it with the file that caused it.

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

## W0306: `export default` in a component

The file itself is the component's default export. Named exports such as `export const x = 1` are allowed and stay at module level.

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
