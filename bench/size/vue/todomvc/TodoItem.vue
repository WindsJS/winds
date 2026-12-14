<script setup vapor>
import { ref, useTemplateRef, watchPostEffect } from 'vue'

const { todo } = defineProps(['todo'])
const emit = defineEmits(['remove'])
const editing = ref(false)
const draft = ref('')
const input = useTemplateRef('field')

function edit() {
  draft.value = todo.title
  editing.value = true
}

function save() {
  if (!editing.value) return
  editing.value = false
  const text = draft.value.trim()
  if (text) todo.title = text
  else emit('remove')
}

watchPostEffect(() => {
  if (editing.value) input.value?.focus()
})
</script>

<template>
  <li :class="{ completed: todo.done, editing }">
    <div class="view">
      <input v-model="todo.done" class="toggle" type="checkbox" aria-label="Done" />
      <label @dblclick="edit">{{ todo.title }}</label>
      <button class="destroy" aria-label="Delete" @click="emit('remove')"></button>
    </div>
    <input
      v-if="editing"
      ref="field"
      v-model="draft"
      class="edit"
      aria-label="Edit todo"
      @keydown.enter="save"
      @keydown.esc="editing = false"
      @blur="save"
    />
  </li>
</template>
