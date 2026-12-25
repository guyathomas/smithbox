<!-- The values in which two effects differ (`DisplayComparePopup`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Dialog, ErrorPanel, Table, t, TextField, tooltip, type TableColumn } from '$lib/kit'
  import type { AskedOf } from './dialogs'
  import type { Effects } from './shared.svelte'

  let { effects, asked, onclose }: { effects: Effects; asked: AskedOf<'compare'>; onclose: () => void } = $props()

  let open = $state(true)
  let filter = $state('')
  const side = ({ doc, isVanilla }: AskedOf<'compare'>['a']) => ({ doc, isVanilla })
  const found = resource(() => effects.api.call('fx/compare', { a: side(asked.a), b: side(asked.b) }))
  const shown = $derived((found.value ?? []).filter(({ key }) => key.toLowerCase().includes(filter.toLowerCase())))
  const columns = $derived<TableColumn[]>([
    { id: 'key', label: t('FX_EffectList_Compare_Where'), share: 2 },
    { id: 'a', label: asked.a.name },
    { id: 'b', label: asked.b.name },
  ])
  $effect(() => {
    if (!open) onclose()
  })
</script>

{#snippet cell(at: number, { id }: TableColumn)}
  {const text = $derived(shown[at]?.[id as 'key' | 'a' | 'b'])}
  {#if text === null}<span class="muted">{t('FX_EffectList_Compare_Absent')}</span>{:else}
    <span class="kit-cut" {@attach tooltip(text)}>{text}</span>
  {/if}
{/snippet}

<Dialog
  bind:open
  title={t('FX_EffectList_Compare_Title', asked.a.name, asked.b.name)}
  cancel={t('FX_EffectList_Close')}
  width={62}
>
  <div class="page">
    {#if found.error}
      <ErrorPanel error={found.error} onretry={found.refresh} />
    {:else if found.value === null}
      <p role="alert">{t('FX_List_Not_Comparable')}</p>
    {:else if found.value}
      <div class="top">
        <span>
          {found.value.length ? t('FX_EffectList_Compare_Count', found.value.length) : t('FX_EffectList_Compare_Same')}
        </span>
        <div class="filter" oninput={(event) => (filter = (event.target as HTMLInputElement).value)}>
          <TextField
            value={filter}
            label={t('FX_EffectList_Compare_Filter')}
            placeholder={t('FX_EffectList_Compare_Filter')}
            oncommit={(typed) => void (filter = typed)}
          />
        </div>
      </div>
      <p class="muted">{t('FX_EffectList_Compare_Note')}</p>
      <div class="table">
        <Table {columns} label={t('FX_EffectList_Compare')} count={shown.length} {cell} rowHeight={1.6} />
      </div>
    {/if}
  </div>
</Dialog>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .top {
    display: flex;
    align-items: center;
    gap: 1rem;
  }

  .filter {
    width: 16rem;
  }

  .table {
    display: grid;
    height: 28rem;
    overflow: hidden;
  }

  p {
    margin: 0;
  }

  .muted {
    color: var(--kit-muted);
  }
</style>
