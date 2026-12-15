# Winds

Winds is a compiled front-end framework: `.winds` files become DOM code that updates through signals. These are the words the spec, the code and the diagnostics use.

## Files

**Component**:
A `.winds` file with markup. Its file name is its tag: `TodoItem.winds` is `<TodoItem />`.
_Avoid_: view, widget, template

**Store**:
A `.winds` file in `src/stores/`: logic with no markup. Its top-level names are shared by the whole app under the file's name.
_Avoid_: service, global state, context

**Page**:
A component under `src/pages/` whose file path is a URL route.
_Avoid_: route component, screen

**Layout**:
A `_layout.winds` file that wraps the pages of its folder and of the folders below it.

**Error page**:
A `_error.winds` file, shown when a page of its folder fails to load or a URL has no page.

**Parameter**:
A part of a page's path in brackets, such as `[id]`, that matches any URL segment and reaches the page as a prop.

**Load function**:
`export async function load` in a page. It runs before the page shows, and what it returns becomes the page's props.
_Avoid_: loader, data function

**Auto-import**:
Using a component or store by its name, without an import statement.

**Foreign component**:
A component written for React, Vue, Svelte or Ripple, in that framework's own file, used as a tag in Winds markup.
_Avoid_: external component, micro-frontend

**Adapter**:
The function that makes a foreign component a Winds component: `react`, `vue`, `svelte` or `ripple`, from `windsjs/react` and its siblings.

## Inside a file

**Logic**:
The TypeScript at the top of a file, before the markup.
_Avoid_: script, setup

**Markup**:
The HTML part of a component, with `{expressions}` and blocks.
_Avoid_: template, JSX, view

**Keyword**:
One of `prop`, `state`, `derived` and `effect`, the four words Winds adds to TypeScript.
_Avoid_: rune, hook, macro

**Prop**:
A value that a component receives from its parent's tag.
_Avoid_: attribute, input, argument

**State**:
A variable declared with `state`. Changing it, or anything inside it, updates the page.
_Avoid_: signal, ref, observable

**Derived**:
A read-only value declared with `derived` and recomputed from the state it reads.
_Avoid_: computed, memo

**Effect**:
A block declared with `effect`. It runs after mount, then again whenever something it reads changes.
_Avoid_: watcher, side effect

**Cleanup**:
The function an effect returns. It runs before the effect runs again and when the component is removed.

**Block**:
An `@` construct in markup: `@if`, `@for`, `@switch` or `@await`.
_Avoid_: directive, control flow tag

**Key**:
The expression in `@for (…; key …)` that identifies an item across updates.
_Avoid_: track, id

**Children**:
The markup a parent writes between a component's opening and closing tags.
_Avoid_: content, body

**Slot**:
The place, written `<slot />`, where a component shows its children.
_Avoid_: outlet, yield

**Snippet**:
A named piece of markup with parameters, declared with `@snippet` and shown with `@render`.
_Avoid_: named slot, render prop, partial

**Binding**:
A two-way link between state and an element or a prop, written `bind={x}` or `bind:name={x}`.
_Avoid_: model, v-model

**Ref**:
A variable that receives a DOM element through `ref={x}`.

**Modifier**:
A suffix on an event attribute that changes when or how its handler runs, such as `.enter` or `.prevent`.

**Special element**:
`<window>`, `<document>` or `<head>`: markup that acts on something outside the component.

**Scope class**:
The `w-<hash>` class that limits a component's `<style>` to the component's own elements.
_Avoid_: CSS module, shadow DOM

## Compiler

**Desugar**:
Rewriting the keywords into plain TypeScript of the same length, so that every position still matches the source.

**Diagnostic**:
A problem the compiler or a lint rule reports, with a stable code such as `W0304`, the source span and a help line.
_Avoid_: error message

**Template**:
The static HTML of a piece of markup, compiled once and cloned for each instance.
_Avoid_: markup

**Anchor**:
A placeholder comment that marks where a block, component or slot puts its nodes.
_Avoid_: marker, placeholder

**Habit**:
A form from another framework, such as `className`, `v-if` or `useState`, that Winds writes another way. A lint rule reports it, and its fix rewrites it.
_Avoid_: anti-pattern, legacy syntax

**Fix**:
The edits that rewrite the source of one diagnostic. `winds check --fix` applies every fix that does not overlap another.
_Avoid_: autofix, quick fix

## Runtime

**Signal**:
The runtime value behind state and derived. An effect that reads a signal subscribes to it.

**Owner**:
What a rendered component or block belongs to. Disposing an owner stops every effect and listener it created.
_Avoid_: context, root

**Range**:
The run of sibling nodes that one block branch or one list item occupies.

**Delegation**:
Handling an event type with one listener on the document, which calls the handler stored on each node from the target up.

**Mount**:
Rendering a component into an element. It returns a function that removes the component again.

**Server render**:
Rendering a page to HTML on the server, for the first page a browser loads.
_Avoid_: prerender

**Hydration**:
Taking over the HTML of a server render in the browser: the components run again and attach to the nodes that are there instead of making new ones.
_Avoid_: rehydration, resume

**Marker**:
A comment the server writes around each block (`<!--[-->` … `<!--]-->`) and before each list item (`<!---->`), so hydration finds where each part starts and ends.

**Static export**:
`winds build --static`: each page written as an HTML file, for a host that serves only files.
_Avoid_: SSG
