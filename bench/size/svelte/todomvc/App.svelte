<script>
  import TodoItem from './TodoItem.svelte'

  let todos = $state(JSON.parse(localStorage.getItem('todos-svelte') ?? '[]'))
  let filter = $state('all')
  let title = $state('')
  const active = $derived(todos.filter((t) => !t.done))
  const shown = $derived(
    filter === 'active' ? active : filter === 'completed' ? todos.filter((t) => t.done) : todos,
  )

  function add() {
    const text = title.trim()
    if (text) todos.push({ id: crypto.randomUUID(), title: text, done: false })
    title = ''
  }

  function remove(todo) {
    todos = todos.filter((t) => t !== todo)
  }

  function toggleAll(e) {
    for (const t of todos) t.done = e.target.checked
  }

  function route() {
    filter = location.hash.slice(2) || 'all'
  }

  route()
  $effect(() => {
    localStorage.setItem('todos-svelte', JSON.stringify(todos))
  })
</script>

<svelte:window onhashchange={route} />
<section class="todoapp">
  <header>
    <h1>todos</h1>
    <input
      class="new-todo"
      placeholder="What needs to be done?"
      aria-label="New todo"
      autofocus
      bind:value={title}
      onkeydown={(e) => e.key === 'Enter' && add()}
    />
  </header>
  {#if todos.length}
    <main>
      <input
        id="toggle-all"
        class="toggle-all"
        type="checkbox"
        checked={!active.length}
        onchange={toggleAll}
      />
      <label for="toggle-all">Mark all as complete</label>
      <ul class="todo-list">
        {#each shown as todo (todo.id)}
          <TodoItem {todo} onremove={() => remove(todo)} />
        {/each}
      </ul>
    </main>
    <footer>
      <span class="todo-count">
        <strong>{active.length}</strong> {active.length === 1 ? 'item' : 'items'} left
      </span>
      <ul class="filters">
        <li><a href="#/" class={{ selected: filter === 'all' }}>All</a></li>
        <li><a href="#/active" class={{ selected: filter === 'active' }}>Active</a></li>
        <li><a href="#/completed" class={{ selected: filter === 'completed' }}>Completed</a></li>
      </ul>
      {#if active.length < todos.length}
        <button class="clear-completed" onclick={() => (todos = active)}>Clear completed</button>
      {/if}
    </footer>
  {/if}
</section>
