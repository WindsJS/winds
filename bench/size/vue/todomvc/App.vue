<script setup vapor>
import { computed, ref, watchEffect } from 'vue'
import TodoItem from './TodoItem.vue'

const todos = ref(JSON.parse(localStorage.getItem('todos-vue') ?? '[]'))
const filter = ref('all')
const title = ref('')
const active = computed(() => todos.value.filter((t) => !t.done))
const shown = computed(() =>
  filter.value === 'active'
    ? active.value
    : filter.value === 'completed'
      ? todos.value.filter((t) => t.done)
      : todos.value,
)

function add() {
  const text = title.value.trim()
  if (text) todos.value.push({ id: crypto.randomUUID(), title: text, done: false })
  title.value = ''
}

function remove(todo) {
  todos.value = todos.value.filter((t) => t !== todo)
}

function toggleAll(e) {
  for (const t of todos.value) t.done = e.target.checked
}

function route() {
  filter.value = location.hash.slice(2) || 'all'
}

route()
window.addEventListener('hashchange', route)
watchEffect(() => localStorage.setItem('todos-vue', JSON.stringify(todos.value)))
</script>

<template>
  <section class="todoapp">
    <header>
      <h1>todos</h1>
      <input
        v-model="title"
        class="new-todo"
        placeholder="What needs to be done?"
        aria-label="New todo"
        autofocus
        @keydown.enter="add"
      />
    </header>
    <template v-if="todos.length">
      <main>
        <input
          id="toggle-all"
          class="toggle-all"
          type="checkbox"
          :checked="!active.length"
          @change="toggleAll"
        />
        <label for="toggle-all">Mark all as complete</label>
        <ul class="todo-list">
          <TodoItem v-for="todo in shown" :key="todo.id" :todo="todo" @remove="remove(todo)" />
        </ul>
      </main>
      <footer>
        <span class="todo-count">
          <strong>{{ active.length }}</strong> {{ active.length === 1 ? 'item' : 'items' }} left
        </span>
        <ul class="filters">
          <li><a href="#/" :class="{ selected: filter === 'all' }">All</a></li>
          <li><a href="#/active" :class="{ selected: filter === 'active' }">Active</a></li>
          <li><a href="#/completed" :class="{ selected: filter === 'completed' }">Completed</a></li>
        </ul>
        <button v-if="active.length < todos.length" class="clear-completed" @click="todos = active">
          Clear completed
        </button>
      </footer>
    </template>
  </section>
</template>
