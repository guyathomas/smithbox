<!-- Picks a texture, model or animation that the binders have. -->
<script lang="ts">
  import type { DocId, ListRow } from '$lib/api'
  import { Dialog, EmptyState, SearchField, t, VirtualList } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { FxResourceValue } from '../../../bindings/ed-fx/ui_tree'
  import type { Effects } from '../ui/shared.svelte'

  interface Props {
    effects: Effects
    doc: DocId
    resource: FxResourceValue
    /** The number that it is now. */
    current: number
    onpick: (id: number) => Promise<unknown>
    onclose: () => void
  }
  let { effects, doc, resource, current, onpick, onclose }: Props = $props()

  let open = $state(true)
  let search = $state.raw({ text: '', exact: false })
  let count = $state(0)
  let list = $state<ReturnType<typeof VirtualList>>()
  $effect(() => {
    if (!open) onclose()
  })

  function take(row: ListRow) {
    const id = Number(row.cells[1])
    void (id === current ? Promise.resolve() : onpick(id)).then(() => (open = false)).catch(report)
  }
</script>

{#snippet file(row: ListRow)}
  {const [name = '', id, binders, own, pending] = $derived(row.cells)}
  <!-- One click takes it, as in a menu -->
  <button type="button" tabindex="-1" class={{ now: Number(id) === current }} onclick={() => take(row)}>
    {pending
      ? t('FX_Inspector_Resource_Browse_Row_Pending', name)
      : t('FX_Inspector_Resource_Browse_Row', name, binders ?? 0)}
    {#if own}<span>{t('FX_Inspector_Resource_Browse_Own')}</span>{/if}
  </button>
{/snippet}

<Dialog bind:open title={t('FX_Inspector_Resource_Browse')} width={32}>
  <div class="page">
    <SearchField
      value={search.text}
      exact={search.exact}
      onfilter={(text, exact) => (search = { text, exact })}
      onleave={() => list?.focus()}
      label={t('FX_Inspector_Resource_Browse_Filter')}
    />
    <p>{t('FX_Inspector_Resource_Browse_Count', count)}</p>
    <div class="list">
      <VirtualList
        bind:this={list}
        bind:count
        source="fx/resource/files"
        args={{ doc, kind: resource.kind, textureType: resource.textureType, ...search }}
        label={t('FX_Inspector_Resource_Browse')}
        row={file}
        selectable={false}
        onactivate={take}
        outdated={effects.outdated}
      >
        {#snippet empty()}<EmptyState title={t('FX_Inspector_Resource_Browse_Count', 0)} />{/snippet}
      </VirtualList>
    </div>
  </div>
</Dialog>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .list {
    display: flex;
    flex-direction: column;
    height: 22rem;
    border: 1px solid var(--kit-line);
  }

  button {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    white-space: nowrap;
    cursor: pointer;
  }

  .now {
    font-weight: 600;
  }

  p,
  button span {
    margin: 0;
    color: var(--kit-muted);
  }

  button span {
    margin-left: 0.75rem;
  }
</style>
