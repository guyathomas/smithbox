<!-- What dockview shows for a panel: its component, or why it isn't there. One that fails leaves the others alone. -->
<script lang="ts">
  import { setContext, untrack } from 'svelte'
  import { platform, provideProject } from '$lib/api'
  import { Button, ErrorPanel, look, t } from '$lib/kit'
  import { PANEL, panels } from './define'
  import type { EditorDock } from './dock.svelte'
  import { editorInfo } from './editors'
  import { crash, report } from './report'
  import { shell } from './state.svelte'
  import type { PanelView } from './view'

  let { dock, id, slot }: { dock: EditorDock; id: string; slot: number | undefined } = $props()

  const own = untrack(() => slot)
  const at = () => own ?? dock.slot
  const view = () => dock.views.find((view) => view.slot === at())

  setContext<PanelView>(PANEL, {
    editor: untrack(() => dock.editor),
    panel: untrack(() => id),
    get view() {
      return view()?.view ?? 0
    },
    get history() {
      return dock.historyOf(this.view)
    },
    get active() {
      return own === undefined || own === dock.slot
    },
    get current() {
      return this.active && shell.dock === dock
    },
    describe(text) {
      const mine = view()
      if (mine) mine.text = text
    },
    close: () => dock.close(id, at()),
  })
  const api = untrack(() => dock.api)
  if (api) provideProject(api.id)

  let round = $state(0)
  /** Undefined: it isn't known yet. */
  let crashLog = $state<string | null>()

  const title = $derived(t('EDITOR_Fault_Title', t(editorInfo(dock.editor)?.title ?? dock.editor)))
  const component = $derived.by(() => {
    void round
    return panels.get(id)!.load()
  })

  function crashed(error: unknown) {
    crashLog = undefined
    void crash(error, id).then((path) => (crashLog = path))
  }

  const folder = (path: string) => path.replace(/[\\/][^\\/]*$/, '')
</script>

{#snippet fault(error: unknown, retry: () => void)}
  <div class="fault">
    <ErrorPanel {error} {title} onretry={retry} />
    <p>{t('EDITOR_Fault_Body')}</p>
    {#if crashLog}
      <p class="kit-selectable">{t('EDITOR_Fault_Crash_Log', crashLog)}</p>
      <Button
        icon="FolderOpen"
        tip={t('EDITOR_Fault_Open_Folder_TT')}
        onclick={() => void platform.openFolder(folder(crashLog!)).catch(report)}
      >
        {t('EDITOR_Fault_Open_Folder')}
      </Button>
    {:else if crashLog === null}
      <p>{t('EDITOR_Fault_No_Crash_Log')}</p>
    {/if}
  </div>
{/snippet}

<div
  class="frame"
  data-focus={id}
  data-panel={own === undefined ? id : `${id}@${own}`}
  tabindex="-1"
  data-focus-home
  onfocusin={() => dock.entered(own === undefined ? id : `${id}@${own}`)}
  role="group"
  aria-label={t(panels.get(id)?.title ?? id)}
>
  {#if look.Interface_Display_Title_Headers}
    <h2 class="kit-cut">{t(panels.get(id)?.title ?? id)}</h2>
  {/if}
  <svelte:boundary onerror={crashed}>
    {#await component then { default: Content }}
      <Content />
    {:catch error}
      {@render fault(error, () => round++)}
    {/await}
    {#snippet failed(error, reset)}
      {@render fault(error, reset)}
    {/snippet}
  </svelte:boundary>
</div>

<style>
  .frame {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    overflow: auto;
    outline: none;
    background: var(--ImGui_ChildBg);
  }

  h2 {
    flex: none;
    font: inherit;
    padding: 0.15rem 0.45rem;
    margin: 0;
    border: 1px solid var(--kit-line);
  }

  .fault {
    padding: 0.8rem;
  }

  p {
    max-width: 50rem;
    margin: 0.7rem 0;
    overflow-wrap: anywhere;
  }
</style>
