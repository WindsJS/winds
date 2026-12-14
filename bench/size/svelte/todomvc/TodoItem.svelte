<script>
  let { todo, onremove } = $props()
  let editing = $state(false)
  let draft = $state('')
  let field = $state()

  function edit() {
    draft = todo.title
    editing = true
  }

  function save() {
    if (!editing) return
    editing = false
    const text = draft.trim()
    if (text) todo.title = text
    else onremove()
  }

  $effect(() => {
    if (editing) field?.focus()
  })
</script>

<li class={{ completed: todo.done, editing }}>
  <div class="view">
    <input class="toggle" type="checkbox" bind:checked={todo.done} aria-label="Done" />
    <label ondblclick={edit}>{todo.title}</label>
    <button class="destroy" onclick={onremove} aria-label="Delete"></button>
  </div>
  {#if editing}
    <input
      class="edit"
      aria-label="Edit todo"
      bind:this={field}
      bind:value={draft}
      onkeydown={(e) => {
        if (e.key === 'Enter') save()
        else if (e.key === 'Escape') editing = false
      }}
      onblur={save}
    />
  {/if}
</li>
