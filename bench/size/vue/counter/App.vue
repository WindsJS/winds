<script setup vapor>
import { computed, ref } from 'vue'

const count = ref(0)
const double = computed(() => count.value * 2)
</script>

<template>
  <button @click="count++">Clicked {{ count }} {{ count === 1 ? 'time' : 'times' }}</button>
  <p>Double: {{ double }}</p>
</template>
