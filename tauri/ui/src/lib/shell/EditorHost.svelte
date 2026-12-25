<!-- The shown editor of the shown project. The others stay as they are behind it, so that going back finds everything in its
     place. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { projectApi } from '$lib/api'
  import { EmptyState, ErrorPanel, t } from '$lib/kit'
  import DockArea from './DockArea.svelte'
  import { editorInfo } from './editors'
  import { report } from './report'
  import { shell } from './state.svelte'
  import { reloadProject } from './unsaved.svelte'

  const editor = $derived(shell.editor)
  const state = $derived(shell.stateOf(editor))
  /** Not before its data is there. */
  const ready = $derived(!editorInfo(editor)?.category || state?.kind === 'Loaded')
  const name = $derived(t(editorInfo(editor)?.title ?? editor))

  $effect(() => {
    if (!ready) return
    const [shown, project] = [editor, shell.selected]
    untrack(() => {
      const dock = shell.needDock(shown, project)
      if (dock?.api) void shell.askTools(shown, dock.api.id)
      // The keyboard goes on in the editor that is shown now
      if (dock?.ready) requestAnimationFrame(() => shell.dock === dock && dock.focus())
    })
  })

  // Rust saves by itself what was shown last
  const view = $derived(shell.dock?.view)
  $effect(() => {
    if (!ready || !editorInfo(editor)?.category || shell.selected === null) return
    projectApi(shell.selected)
      .call('project/editor-shown', { editor, ...(view === undefined ? {} : { view }) })
      .catch(report)
  })

  const failure = $derived(state?.kind === 'Failed' ? state.error : undefined)
</script>

<div class="host">
  {#each shell.docks as [key, dock] (key)}
    <DockArea {dock} shown={ready && dock === shell.dock} />
  {/each}
  {#if !ready}
    <div class="wait">
      {#if failure}
        <ErrorPanel
          error={failure}
          title={t('EDITOR_Fault_Title', name)}
          onretry={() => shell.project && void reloadProject(shell.project).catch(report)}
        />
      {:else}
        <EmptyState title={name} text={t('EDITOR_Editor_Is_Loading')} />
      {/if}
    </div>
  {/if}
</div>

<style>
  .host {
    position: relative;
    flex: 1;
    min-width: 0;
    min-height: 0;
    /* Not hidden: that can still be scrolled, by what brings an element into view, and the docks go on below the box */
    overflow: clip;
  }

  .wait {
    position: absolute;
    inset: 0;
    padding: 0.8rem;
    overflow: auto;
    background: var(--ImGui_ChildBg);
  }
</style>
