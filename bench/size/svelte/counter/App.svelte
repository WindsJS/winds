<script>
  let count = $state(0)
  const double = $derived(count * 2)
</script>

<button onclick={() => count++}>Clicked {count} {count === 1 ? 'time' : 'times'}</button>
<p>Double: {double}</p>
