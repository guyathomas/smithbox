<!-- The tab of a panel. With several views it says which one it belongs to. -->
<script lang="ts">
  import { ContextMenu, IconButton, t, type MenuItem } from '$lib/kit'
  import { panels } from './define'
  import type { EditorDock } from './dock.svelte'
  import { report } from './report'

  let { dock, id, slot }: { dock: EditorDock; id: string; slot: number | undefined } = $props()

  const panel = $derived(panels.get(id))
  const view = $derived(
    slot === undefined || dock.views.length < 2 ? undefined : dock.views.find((v) => v.slot === slot),
  )
  const closable = $derived(panel?.closable !== false)

  const items = (): MenuItem[] => [
    { label: t('SHELL_Close_Panel'), disabled: !closable, onselect: () => dock.close(id, slot) },
    ...(dock.canAddView
      ? [
          '-' as const,
          { label: t('EDITOR_Add_New_View'), onselect: () => void dock.addView().catch(report) },
          {
            label: t('EDITOR_Close_View'),
            disabled: dock.views.length < 2 || slot === undefined,
            onselect: () => void dock.closeView(slot).catch(report),
          },
        ]
      : []),
    '-',
    { label: t('SHELL_Reset_Layout'), onselect: () => dock.reset() },
  ]
</script>

<ContextMenu {items} label={t(panel?.title ?? id)}>
  <!-- The arrow keys of the tab bar are dockview's -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class={['tab', { other: view && view.slot !== dock.slot }]}
    onauxclick={(event) => event.button === 1 && closable && dock.close(id, slot)}
  >
    <span class={['kit-cut', { title: view }]}>{t(panel?.title ?? id)}</span>
    {#if view}<span class="kit-cut view">{view.text || view.slot + 1}</span>{/if}
    {#if closable}
      <!-- A press on it is no beginning of a drag -->
      <span class="close" onpointerdown={(event) => event.stopPropagation()}>
        <IconButton
          plain
          icon="Times"
          label={t('SHELL_Close_Panel')}
          tabindex={-1}
          onclick={() => dock.close(id, slot)}
        />
      </span>
    {/if}
  </div>
</ContextMenu>

<style>
  .tab {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    height: 100%;
    max-width: 16rem;
    padding: 0 0.3rem 0 0.6rem;
  }

  /* The other text gives way first */
  .title {
    flex: 0 1 auto;
    min-width: min-content;
  }

  .view {
    color: var(--kit-muted);
  }

  .other {
    opacity: 0.7;
  }

  .close {
    display: flex;
    visibility: hidden;
    font-size: 0.75rem;
  }

  .close :global(button) {
    width: 1.1rem;
    height: 1.1rem;
  }

  .tab:hover .close,
  :global(.dv-active-group .dv-active-tab) .close {
    visibility: visible;
  }
</style>
