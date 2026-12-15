<script setup>
// A Vue component: `bind:value` in Winds is `v-model:value` here.
const value = defineModel('value')
</script>

<template>
  <label class="vue">
    <input type="checkbox" :checked="value" @change="value = $event.target.checked" />
    Vue switch
    <slot />
  </label>
</template>
