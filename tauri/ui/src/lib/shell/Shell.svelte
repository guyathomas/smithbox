<!-- The whole window. `startShell()` comes before it. -->
<script lang="ts">
  import EditorHost from './EditorHost.svelte'
  import LogDrawer from './LogDrawer.svelte'
  import Messages from './Messages.svelte'
  import Rail from './Rail.svelte'
  import { shell } from './shell.svelte'
  import TopBar from './TopBar.svelte'
  import UnsavedPrompt from './UnsavedPrompt.svelte'
</script>

<div class="shell">
  <TopBar />
  <div class="body">
    <Rail />
    <main>
      <EditorHost />
      {#if shell.logOpen}<LogDrawer />{/if}
    </main>
  </div>
</div>
<UnsavedPrompt />
<Messages />

<style>
  .shell {
    display: flex;
    flex-direction: column;
    height: 100vh;
    overflow: hidden;
  }

  .body,
  main {
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }

  main {
    flex-direction: column;
  }
</style>
