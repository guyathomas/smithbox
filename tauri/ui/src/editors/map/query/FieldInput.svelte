<!-- The name of a field, which can be picked from those of the selected object (`MsbFieldPicker.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { ErrorPanel, IconButton, Popup, Rows, SearchField, t, TextField, tooltip } from '$lib/kit'
  import { isOf, useMaps } from '../ui/shared.svelte'

  interface Props {
    value: string
    placeholder?: string
    oncommit: (text: string) => void
  }
  const { value, placeholder, oncommit }: Props = $props()

  const { api, view } = useMaps()
  let button = $state<HTMLButtonElement>()
  let open = $state(false)
  let search = $state.raw({ text: '', exact: false })

  const answer = resource(() => (open ? api.call('map/query/fields', { view: view.view }) : Promise.resolve(null)), {
    outdated: (event) => isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id),
  })
  const shown = $derived.by(() => {
    const fields = answer.value?.fields ?? []
    const wanted = search.text.trim().toLowerCase()
    if (!wanted) return fields
    const isMatch = (text: string) =>
      search.exact ? text.toLowerCase() === wanted : text.toLowerCase().includes(wanted)
    return fields.filter(({ path, name }) => isMatch(path) || (!!name && isMatch(name)))
  })

  function pick(path: string) {
    open = false
    oncommit(path)
  }
</script>

<TextField
  {value}
  {oncommit}
  label={t('MAP_SearchTool_Field')}
  {placeholder}
  {@attach tooltip({ text: t('MAP_SearchTool_Field_TT'), wide: true })}
/>
<IconButton
  bind:element={button}
  icon="Bars"
  label={t('MAP_SearchTool_Field_Pick_TT')}
  aria-expanded={open}
  onclick={() => (open = true)}
/>
<Popup bind:open anchor={button}>
  <div class="box" role="dialog" aria-label={t('MAP_SearchTool_Field_Pick_TT')}>
    {#if answer.error}
      <ErrorPanel error={answer.error} compact />
    {:else if answer.value}
      <p>{t('MAP_SearchTool_Field_Pick_Hint', answer.value.object, answer.value.typeName)}</p>
      <SearchField
        value={search.text}
        exact={search.exact}
        onfilter={(text, exact) => (search = { text, exact })}
        label={t('MAP_MassEditTool_Step_Field_Filter_Hint')}
      />
      <div class="rows">
        <Rows count={shown.length} rowHeight={1.6} aria-label={t('MAP_SearchTool_Field_Pick_TT')}>
          {#snippet row(at: number)}
            {const field = $derived(shown[at])}
            {#if field}
              <button type="button" class="kit-cut kit-selectable" onclick={() => pick(field.path)}>
                {field.name ? `${field.path}  (${field.name})` : field.path} = {field.value}
              </button>
            {/if}
          {/snippet}
        </Rows>
      </div>
    {:else if !answer.loading}
      <p>{t('MAP_SearchTool_Field_Pick_No_Selection')}</p>
    {/if}
  </div>
</Popup>

<style>
  .box {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    width: min(26rem, 90vw);
    padding: 0.4rem;
  }

  p {
    margin: 0;
    color: var(--kit-muted);
  }

  .rows {
    display: flex;
    flex-direction: column;
    height: 16rem;
    border: 1px solid var(--kit-line);
  }

  button {
    width: 100%;
    height: 100%;
    padding: 0 0.3rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    white-space: pre;
  }
</style>
