<!-- The panels of one editor for one project. -->
<script lang="ts">
  import { onMount } from 'svelte'
  import { ErrorPanel, t } from '$lib/kit'
  import './dock.css'
  import type { EditorDock } from './dock.svelte'
  import { editorInfo } from './editors'

  let { dock, shown }: { dock: EditorDock; shown: boolean } = $props()

  let box: HTMLElement

  onMount(() => {
    void dock.start(box)
    return () => dock.dispose()
  })
</script>

<!-- Hidden it keeps its size, so nothing in it moves -->
<div class={['area', { shown }]} inert={!shown} data-editor={dock.editor} data-editor-shown={shown ? '' : undefined}>
  <div class="box" bind:this={box}></div>
  {#if dock.error !== undefined}
    <div class="error">
      <ErrorPanel
        error={dock.error}
        title={t('EDITOR_Fault_Title', t(editorInfo(dock.editor)?.title ?? dock.editor))}
        onretry={() => void dock.start(box)}
      />
    </div>
  {/if}
</div>

<style>
  .area {
    position: absolute;
    inset: 0;
    visibility: hidden;
    background: var(--ImGui_MainBg);
  }

  .shown {
    visibility: visible;
  }

  .box {
    height: 100%;
  }

  .error {
    position: absolute;
    inset: 0;
    padding: 0.8rem;
  }
</style>
