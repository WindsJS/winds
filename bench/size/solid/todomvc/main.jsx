import { createEffect, createMemo, createSignal, createStore, For, Show } from 'solid-js'
import { render } from '@solidjs/web'

function TodoItem(props) {
  const [editing, setEditing] = createSignal(false)
  const [draft, setDraft] = createSignal('')
  let field

  function edit() {
    setDraft(props.todo.title)
    setEditing(true)
  }

  function save() {
    if (!editing()) return
    setEditing(false)
    const text = draft().trim()
    if (text) props.update((t) => (t.title = text))
    else props.onRemove()
  }

  createEffect(editing, (on) => {
    if (on) field?.focus()
  })

  return (
    <li class={{ completed: props.todo.done, editing: editing() }}>
      <div class="view">
        <input
          class="toggle"
          type="checkbox"
          aria-label="Done"
          checked={props.todo.done}
          onChange={(e) => props.update((t) => (t.done = e.currentTarget.checked))}
        />
        <label onDblClick={edit}>{props.todo.title}</label>
        <button class="destroy" aria-label="Delete" onClick={() => props.onRemove()} />
      </div>
      <Show when={editing()}>
        <input
          class="edit"
          aria-label="Edit todo"
          ref={(el) => (field = el)}
          value={draft()}
          onInput={(e) => setDraft(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') save()
            else if (e.key === 'Escape') setEditing(false)
          }}
          onBlur={save}
        />
      </Show>
    </li>
  )
}

function App() {
  const [todos, setTodos] = createStore(JSON.parse(localStorage.getItem('todos-solid') ?? '[]'))
  const [filter, setFilter] = createSignal('all')
  const [title, setTitle] = createSignal('')
  const active = createMemo(() => todos.filter((t) => !t.done))
  const shown = createMemo(() =>
    filter() === 'active' ? active() : filter() === 'completed' ? todos.filter((t) => t.done) : todos,
  )

  function add() {
    const text = title().trim()
    if (text) setTodos((s) => void s.push({ id: crypto.randomUUID(), title: text, done: false }))
    setTitle('')
  }

  const update = (todo, fn) => setTodos((s) => void fn(s.find((t) => t.id === todo.id)))
  const remove = (todo) => setTodos((s) => s.filter((t) => t.id !== todo.id))

  function toggleAll(e) {
    const done = e.currentTarget.checked
    setTodos((s) => {
      for (const t of s) t.done = done
    })
  }

  const route = () => setFilter(location.hash.slice(2) || 'all')
  route()
  window.addEventListener('hashchange', route)
  createEffect(
    () => JSON.stringify(todos),
    (json) => localStorage.setItem('todos-solid', json),
  )

  return (
    <section class="todoapp">
      <header>
        <h1>todos</h1>
        <input
          class="new-todo"
          placeholder="What needs to be done?"
          aria-label="New todo"
          autofocus
          value={title()}
          onInput={(e) => setTitle(e.currentTarget.value)}
          onKeyDown={(e) => e.key === 'Enter' && add()}
        />
      </header>
      <Show when={todos.length}>
        <main>
          <input
            id="toggle-all"
            class="toggle-all"
            type="checkbox"
            checked={!active().length}
            onChange={toggleAll}
          />
          <label for="toggle-all">Mark all as complete</label>
          <ul class="todo-list">
            <For each={shown()}>
              {(todo) => (
                <TodoItem todo={todo} update={(fn) => update(todo, fn)} onRemove={() => remove(todo)} />
              )}
            </For>
          </ul>
        </main>
        <footer>
          <span class="todo-count">
            <strong>{active().length}</strong> {active().length === 1 ? 'item' : 'items'} left
          </span>
          <ul class="filters">
            <li><a href="#/" class={{ selected: filter() === 'all' }}>All</a></li>
            <li><a href="#/active" class={{ selected: filter() === 'active' }}>Active</a></li>
            <li><a href="#/completed" class={{ selected: filter() === 'completed' }}>Completed</a></li>
          </ul>
          <Show when={active().length < todos.length}>
            <button class="clear-completed" onClick={() => setTodos((s) => s.filter((t) => !t.done))}>
              Clear completed
            </button>
          </Show>
        </footer>
      </Show>
    </section>
  )
}

render(() => <App />, document.getElementById('app'))
