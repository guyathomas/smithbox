<!-- The whole window. `startShell()` comes before it. -->
<script lang="ts">
  import { overlays } from './define'
  import EditorHost from './EditorHost.svelte'
  import LogDrawer from './LogDrawer.svelte'
  import Messages from './Messages.svelte'
  import Overlay from './Overlay.svelte'
  import Rail from './Rail.svelte'
  import { shell } from './state.svelte'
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
<div class="overlays">
  {#key shell.selected}
    {#if shell.selected !== null}
      {#each overlays.keys() as id (id)}<Overlay {id} project={shell.selected} />{/each}
    {/if}
  {/key}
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

  /* Over the panels, whose highest is 20, and under dialogs and menus, which are in the top layer */
  .overlays {
    position: fixed;
    inset: 0;
    z-index: 30;
    pointer-events: none;
  }

  .overlays > :global(*) {
    pointer-events: auto;
  }
</style>
