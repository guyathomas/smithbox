<!-- A tool with something in it that only the page knows. -->
<script lang="ts">
  let text = $state('')
</script>

<input aria-label="Draft" bind:value={text} />
