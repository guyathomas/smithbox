<!-- Picks a texture of the last scan for the path of a sampler or texture. -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { Dialog, EmptyState, SearchField, t, tooltip, VirtualList } from '$lib/kit'
  import { report } from '$lib/shell'
  import { useMaterials } from './shared.svelte'

  interface Props {
    /** The texture that it is now. */
    name: string
    onpick: (texture: string) => Promise<unknown>
    onclose: () => void
  }
  const { name, onpick, onclose }: Props = $props()

  const materials = useMaterials()
  const textures = materials.textureScan()
  let open = $state(true)
  let text = $state('')
  let count = $state(0)
  let list = $state<ReturnType<typeof VirtualList>>()
  $effect(() => {
    if (!open) onclose()
  })

  function take(row: ListRow) {
    const picked = row.cells[0]!
    void onpick(picked)
      .then(() => (open = false))
      .catch(report)
  }
</script>

{#snippet texture(row: ListRow)}
  <span class={['name', { now: row.cells[0] === name }]} {@attach tooltip(row.cells[1])}>{row.cells[0]}</span>
{/snippet}

<Dialog bind:open title={t('MAT_Texture_Picker_Title')} width={36}>
  <div class="page">
    <p>{t('MAT_Texture_Picker_Hint', textures.value?.names ?? 0)}</p>
    <SearchField
      value={text}
      onfilter={(next) => (text = next)}
      onleave={() => list?.focus()}
      label={t('MAT_Texture_Picker_Filter_TT')}
    />
    <p class="muted">{t('MAT_Texture_Picker_Count', count)}</p>
    <div class="list">
      <VirtualList
        bind:this={list}
        bind:count
        source="material/texture-names"
        args={{ text }}
        label={t('MAT_Texture_Picker_Title')}
        row={texture}
        selectable={false}
        onactivate={take}
        outdated={materials.outdated}
      >
        {#snippet empty()}<EmptyState title={t('MAT_List_No_Match')} />{/snippet}
      </VirtualList>
    </div>
    <p class="muted">{t('MAT_Texture_Picker_Double_Click')}</p>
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

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .now {
    font-weight: bold;
  }

  p {
    margin: 0;
  }

  .muted {
    color: var(--kit-muted);
  }
</style>
