<!-- Stands in for the shell until core-shell-ui is done. It shows whether the page reaches Rust. -->
<script lang="ts">
  import { callApp } from '$lib/api'

  const answer = callApp('task/list')
</script>

<main>
  <h1>Smithbox</h1>
  {#await answer then}
    <p>The page and the program are connected. There is nothing else to see yet.</p>
  {:catch error}
    <p role="alert">The page can't reach the program: {error.message}</p>
  {/await}
</main>

<style>
  :global(body) {
    margin: 0;
    background: #1e1e1e;
    color: #ddd;
    font-family: system-ui, sans-serif;
  }

  main {
    padding: 2rem;
  }
</style>
