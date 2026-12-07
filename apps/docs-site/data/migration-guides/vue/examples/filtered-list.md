# Render a filtered list

Follow the Vue list-rendering guide. Pass in tasks, derive the completed subset and keep stable row keys.

## Vue {#upstream}

```vue CompletedTasks.vue
<script setup lang="ts">
import { computed } from "vue";

type Task = [id: number, label: string, done: boolean];
const props = defineProps<{ tasks: Task[] }>();
const completed = computed(() => props.tasks.filter(([, , done]) => done));
</script>

<template>
  <ul>
    <li v-for="[id, label] in completed" :key="id">{{ label }}</li>
  </ul>
</template>
```

## FFCrate {#ffcrate}

Compute the subset as you build the tree from the current input. For an expensive derivation, use `use_memo` with the list's revision as a dependency.

{{example tutorial:filtered-rows}}

## Verification {#verify}

- Mark a task done and render again. Insert another task with the same label and confirm the two rows still have distinct keys.

[Vue · Displaying Filtered/Sorted Results](https://vuejs.org/guide/essentials/list.html#displaying-filtered-sorted-results)
