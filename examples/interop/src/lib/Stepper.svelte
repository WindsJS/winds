<script>
  // A Svelte component: `bind:value` in Winds meets `$bindable` here.
  let { value = $bindable(0), step = 1, children } = $props()
</script>

<div class="svelte">
  <button onclick={() => (value += step)}>Svelte +{step}</button>
  <output>{value}</output>
  {@render children?.()}
</div>
