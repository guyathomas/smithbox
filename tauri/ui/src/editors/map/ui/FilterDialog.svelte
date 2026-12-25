<!-- A filter for the map list, with regular expressions (`MapListFilterTool.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { useProject } from '$lib/api'
  import { Button, Dialog, IconButton, Select, t, TextField } from '$lib/kit'
  import type { MapListFilter } from '../../../bindings/ed-map/page'

  interface Props {
    /** Undefined: a new one. */
    filter: MapListFilter | undefined
    onsaved: (id: string) => void
    onclose: () => void
  }
  let { filter, onsaved, onclose }: Props = $props()

  const api = useProject()
  let open = $state(true)
  let name = $state(untrack(() => filter?.name ?? ''))
  let needsAll = $state(untrack(() => filter?.needsAll ?? false))
  let patterns = $state(untrack(() => (filter?.patterns.length ? [...filter.patterns] : [''])))
  $effect(() => {
    if (!open) onclose()
  })

  /** As JavaScript reads it, which is the same for what is written here. Rust has the last word. */
  function isGood(pattern: string) {
    try {
      new RegExp(pattern)
      return true
    } catch {
      return false
    }
  }

  async function apply() {
    const id = filter?.id ?? null
    onsaved(await api.call('map/list/save-filter', { id, name, needsAll, patterns: $state.snapshot(patterns) }))
  }
</script>

<Dialog
  bind:open
  title={t(filter ? 'MAP_List_Filter_Edit_Title' : 'MAP_List_Filter_Create_Title')}
  apply={t(filter ? 'MAP_List_Filter_Save' : 'MAP_Options_ListFilter_Action_Create')}
  width={30}
  blocked={!name.trim() && t('MAP_List_Filter_Needs_Name')}
  onapply={apply}
>
  <div class="fields">
    <span>{t('MAP_List_Filter_Name')}</span>
    <div oninput={(event) => (name = (event.target as HTMLInputElement).value)}>
      <TextField value={name} label={t('MAP_List_Filter_Name')} oncommit={(text) => void (name = text)} />
    </div>
    <span>{t('MAP_List_Filter_Match')}</span>
    <Select
      value={needsAll ? 'all' : 'any'}
      options={[
        { value: 'any', label: t('MAP_List_Filter_Match_Any') },
        { value: 'all', label: t('MAP_List_Filter_Match_All') },
      ]}
      label={t('MAP_List_Filter_Match')}
      onselect={(value) => (needsAll = value === 'all')}
    />
  </div>
  <p>{t('MAP_List_Filter_Hint')}</p>
  {#each patterns as pattern, at (at)}
    <div class="pattern">
      <TextField
        value={pattern}
        target={at}
        label={t('MAP_List_Filter_Pattern', at + 1)}
        error={isGood(pattern) ? undefined : t('MAP_List_Filter_Bad_Pattern')}
        oncommit={(text, at) => void (patterns[at] = text)}
      />
      <IconButton
        icon="Times"
        label={t('MAP_List_Filter_Remove', at + 1)}
        disabled={patterns.length < 2}
        onclick={() => (patterns = patterns.filter((_, other) => other !== at))}
      />
    </div>
  {/each}
  <Button icon="Plus" onclick={() => (patterns = [...patterns, ''])}>{t('MAP_List_Filter_Add')}</Button>
</Dialog>

<style>
  .fields {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 0.5rem 0.8rem;
    align-items: center;
  }

  p {
    margin: 0.8rem 0 0.4rem;
    color: var(--kit-muted);
  }

  .pattern {
    display: grid;
    grid-template-columns: 1fr max-content;
    gap: 0.3rem;
    margin-bottom: 0.4rem;
  }
</style>
