<!-- The button that says which fields the table of a type shows (`MsbEntryView.DisplayColumnPicker`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, IconButton, Popup, Rows, SearchField, t } from '$lib/kit'
  import type { MapDataInfo } from '../../../../bindings/ed-map/page'
  import { useMaps, useSettings } from '../shared.svelte'

  interface Props {
    of: { view: number; category: string; name: string | null }
    info: MapDataInfo | undefined
  }
  const { of, info }: Props = $props()

  const { api } = useMaps()
  const settings = useSettings()
  let button = $state<HTMLButtonElement>()
  let open = $state(false)
  let search = $state.raw({ text: '', exact: false })
  const shown = $derived(info?.columns.map(({ path }) => path) ?? [])

  const answer = resource(
    () => (open && info?.sample != null ? api.call('map/data/fields', { ...of, ...search }) : Promise.resolve([])),
    { outdated: (event) => event.kind === 'doc-changed' && event.project === api.id },
  )
  const fields = $derived(answer.value ?? [])

  function set(columns: string[] | undefined) {
    if (!info) return
    const all = { ...settings.values.MapDataEditor_EntryView_Columns }
    if (columns) all[info.typeName] = columns
    else delete all[info.typeName]
    settings.set({ MapDataEditor_EntryView_Columns: all })
  }
  function move(at: number, by: number) {
    const columns = [...shown]
    const [moved] = columns.splice(at, 1)
    columns.splice(at + by, 0, moved!)
    set(columns)
  }
</script>

<IconButton
  bind:element={button}
  icon="Columns"
  label={t('MAPDAT_Columns')}
  tip={t('MAPDAT_Columns_TT')}
  disabled={info?.sample == null}
  aria-expanded={open}
  onclick={() => (open = true)}
/>
<Popup bind:open anchor={button}>
  <div class="box" role="dialog" aria-label={t('MAPDAT_Columns')}>
    <p>{t('MAPDAT_Columns_Shown')}</p>
    {#if !shown.length}<p>{t('MAPDAT_Columns_None')}</p>{/if}
    <ul aria-label={t('MAPDAT_Columns_Shown')}>
      {#each shown as path, at (path)}
        <li>
          <IconButton
            icon="ArrowUp"
            label={t('MAPDAT_Column_Up', path)}
            disabled={at === 0}
            onclick={() => move(at, -1)}
          />
          <IconButton
            icon="ArrowDown"
            label={t('MAPDAT_Column_Down', path)}
            disabled={at === shown.length - 1}
            onclick={() => move(at, 1)}
          />
          <IconButton
            icon="Times"
            label={t('MAPDAT_Column_Hide', path)}
            onclick={() => set(shown.filter((other) => other !== path))}
          />
          <span class="kit-cut">{path}</span>
        </li>
      {/each}
    </ul>
    {#if info?.isCustom}
      <div>
        <Button tip={t('MAPDAT_Columns_Reset_TT')} onclick={() => set(undefined)}>{t('MAPDAT_Columns_Reset')}</Button>
      </div>
    {/if}
    <p class="fields">{t('MAPDAT_Columns_Fields', info?.sample ?? '')}</p>
    <SearchField
      value={search.text}
      exact={search.exact}
      onfilter={(text, exact) => (search = { text, exact })}
      label={t('MAPDAT_Columns_Search')}
    />
    {#if answer.error}<ErrorPanel error={answer.error} onretry={answer.refresh} compact />{/if}
    <div class="all">
      <Rows count={fields.length} key={(at) => fields[at]?.path ?? at} rowHeight={1.6}>
        {#snippet row(at)}
          {const field = $derived(fields[at])}
          {#if field}
            <Checkbox
              checked={shown.includes(field.path)}
              onchange={(on) => set(on ? [...shown, field.path] : shown.filter((other) => other !== field.path))}
            >
              <span class="kit-cut">
                {field.path}{field.name === null ? '' : ` (${field.name})`} = {field.value}
              </span>
            </Checkbox>
          {/if}
        {/snippet}
      </Rows>
    </div>
  </div>
</Popup>

<style>
  .box {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    width: 27rem;
    max-width: 90vw;
    padding: 0.5rem;
  }

  p {
    margin: 0;
    color: var(--kit-muted);
  }

  .fields {
    padding-top: 0.4rem;
    border-top: 1px solid var(--kit-line);
  }

  ul {
    max-height: 9rem;
    margin: 0;
    padding: 0;
    overflow: auto;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 0.3rem;
  }

  .all {
    display: flex;
    flex-direction: column;
    height: 16rem;
    border: 1px solid var(--kit-line);
    background: var(--ImGui_ChildBg);
  }
</style>
