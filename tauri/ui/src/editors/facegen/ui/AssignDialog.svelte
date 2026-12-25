<!-- Gives a face to characters (`FaceAssignDialog.cs`). They are ticked first, and only Apply writes. -->
<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity'
  import { resource, useProject, type ListRow } from '$lib/api'
  import { Button, Checkbox, Dialog, EmptyState, SearchField, Select, t, VirtualList } from '$lib/kit'

  interface Props {
    /** The ID of the face. Without one the dialog is closed. */
    face: number | undefined
    onclose: () => void
  }

  let { face, onclose }: Props = $props()

  const api = useProject()
  const open = $derived(face !== undefined)
  const params = resource(() => (open ? api.call('facegen/params') : Promise.resolve(undefined)), {
    outdated: () => false,
  })
  const characters = $derived(params.value?.characters ?? [])
  let chosen = $state<number>()
  const param = $derived(characters.some(({ doc }) => doc === chosen) ? chosen : characters[0]?.doc)

  let text = $state('')
  let onlyWithFace = $state(true)
  let count = $state(0)
  const ticked = new SvelteSet<number>()
  const args = $derived(param === undefined ? undefined : { param, text, onlyWithFace })

  $effect.pre(() => {
    if (open) return
    ticked.clear()
    text = ''
  })

  async function tickShown() {
    if (!args) return
    for (const row of await api.call('facegen/characters/shown', args)) ticked.add(row)
  }

  const apply = async () => {
    if (face === undefined) return
    await api.call('facegen/assign', { face, rows: [...ticked] })
  }
</script>

{#snippet line(row: ListRow)}
  <span class="line">
    <span class="kit-cut">
      <Checkbox checked={ticked.has(row.id)} onchange={(on) => void (on ? ticked.add(row.id) : ticked.delete(row.id))}>
        {row.cells[0]}
        {row.cells[1]}
      </Checkbox>
    </span>
    <span class="face">
      {#if row.cells[2]}
        {Number(row.cells[2]) === face ? t('FACEGEN_Assign_Wears_This') : t('FACEGEN_Assign_Wears', row.cells[2])}
      {/if}
    </span>
  </span>
{/snippet}

<Dialog
  bind:open={() => open, (open) => !open && onclose()}
  title={t('FACEGEN_Assign_Title', face ?? '')}
  apply={t('FACEGEN_Assign_Apply', ticked.size)}
  cancel={t('FACEGEN_Assign_Cancel')}
  onapply={params.value && param === undefined ? undefined : apply}
  blocked={!ticked.size && t('FACEGEN_Assign_None_Ticked')}
  width={34}
>
  {#if params.value && param === undefined}
    <p>{t('FACEGEN_Assign_No_Params')}</p>
  {:else}
    <div class="page">
      <p>{t('FACEGEN_Assign_Hint', face ?? '')}</p>
      {#if characters.length > 1}
        <Select
          value={String(param)}
          options={characters.map(({ doc, name }) => ({ value: String(doc), label: name }))}
          label={t('FACEGEN_Shown_Param')}
          onselect={(doc) => {
            chosen = Number(doc)
            ticked.clear()
          }}
        />
      {/if}
      <SearchField
        value={text}
        onfilter={(filter) => void (text = filter)}
        placeholder={t('FACEGEN_List_Filter_Hint')}
        label={t('FACEGEN_List_Filter_Hint')}
        tip={t('FACEGEN_List_Filter_Hint')}
      />
      <div>
        <Checkbox
          checked={onlyWithFace}
          tip={t('FACEGEN_Assign_Only_With_Face_TT')}
          onchange={(on) => void (onlyWithFace = on)}
        >
          {t('FACEGEN_Assign_Only_With_Face')}
        </Checkbox>
      </div>
      <div class="buttons">
        <Button onclick={tickShown}>{t('FACEGEN_Assign_Tick_Shown', count)}</Button>
        <Button onclick={() => ticked.clear()}>{t('FACEGEN_Assign_Untick_All')}</Button>
      </div>
      <div class="list">
        {#if args}
          <VirtualList
            bind:count
            source="facegen/characters"
            {args}
            label={t('FACEGEN_Characters')}
            row={line}
            selectable={false}
          >
            {#snippet empty()}<EmptyState title={t('FACEGEN_Characters_None_Found')} />{/snippet}
          </VirtualList>
        {/if}
      </div>
    </div>
  {/if}
</Dialog>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  p {
    margin: 0;
  }

  .buttons {
    display: flex;
    gap: 0.3rem;
  }

  .list {
    display: flex;
    flex-direction: column;
    height: min(22rem, 45vh);
    border: 1px solid var(--kit-line);
  }

  .line {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    min-width: 0;
  }

  .face {
    flex: none;
    color: var(--kit-muted);
  }
</style>
