<!-- Which worker runs the AI of each enemy of a mission of Armored Core VI (`AiThreadInfoTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import {
    Button,
    EmptyState,
    ErrorPanel,
    IconButton,
    NumberField,
    Section,
    t,
    Table,
    TextField,
    tooltip,
  } from '$lib/kit'
  import type { MapAiThreadsEdit, MapAiThreadsSlots } from '../../../bindings/ed-maptools/list_files'
  import { run, useMaps } from '../ui/shared.svelte'
  import FileActions from './FileActions.svelte'
  import FileList from './FileList.svelte'
  import { ofFiles, openFiles, whole } from './files.svelte'
  import FileTable from './FileTable.svelte'
  import ObjectLink from './ObjectLink.svelte'

  const { api, view } = useMaps()

  const answer = ofFiles(
    api,
    () => view.view,
    async () => {
      await openFiles(api, 'AiThreads')
      return api.call('map/ai-threads/state', { view: view.view })
    },
  )
  const threads = $derived(answer.value)
  const missing = $derived(threads?.maps.filter(({ enemies }) => !enemies).map(({ map }) => map) ?? [])

  const mapColumns = $derived([
    { id: 'map', label: t('MAPLST_Column_Map'), share: 0.35 },
    { id: 'block', label: t('MAPLST_Column_Block'), tip: t('MAPLST_Block_TT'), share: 0.16 },
    { id: 'rows', label: t('MAPLST_Column_Rows'), share: 0.14 },
    { id: 'enemies', label: t('MAPLST_Column_Enemies'), share: 0.4 },
    { id: 'remove', label: '', share: 0.13 },
  ])
  const slots = [
    { of: 'Five', count: 5 },
    { of: 'Six', count: 6 },
    { of: 'Twelve', count: 12 },
  ] as const satisfies { of: MapAiThreadsSlots; count: number }[]
  const columns = $derived([
    { id: 'map', label: t('MAPLST_Column_Map'), share: 0.25 },
    { id: 'index', label: t('MAPLST_Column_Index'), share: 0.15 },
    ...slots.map(({ of, count }) => ({
      id: of,
      label: t('MAPLST_Column_Slot', count),
      tip: t('MAPLST_Slot_TT', count, count - 1),
      share: 0.13,
    })),
    { id: 'enemy', label: t('MAPLST_Column_Enemy'), share: 0.29 },
  ])

  let mission = $state('')
  let map = $state('')
  /** Asked only for a map that no file has. */
  let block = $state('0')
  const known = resource(() =>
    map.trim() ? api.call('map/ai-threads/block', { map }) : Promise.resolve<number | null>(null),
  )
  const hex = (block: number) => `0x${block.toString(16).toUpperCase().padStart(2, '0')}`

  async function add() {
    await api.call('map/ai-threads/add', { view: view.view, mission })
    mission = ''
  }
  const edit = (path: string, edit: MapAiThreadsEdit) =>
    api.call('map/ai-threads/edit', { view: view.view, path, edit })
  async function addMap(path: string) {
    await edit(path, { kind: 'AddMap', map, block: known.value ?? whole(block, 255) })
    map = ''
  }
</script>

<div class="tool">
  <p>{t('MAPLST_Threads_About')}</p>
  <p>{t('MAPLST_Threads_Index')}</p>
  {#if answer.error && !threads}
    <ErrorPanel error={answer.error} onretry={answer.refresh} />
  {:else if threads === null}
    <p>{t('MAPLST_No_Files')}</p>
  {:else if threads}
    {const path = $derived(threads.path)}
    <Section title={t('MAPLST_Missions')}>
      <FileActions kind="AiThreads" unsaved={threads.unsaved} />
      <FileList
        source="map/ai-threads/missions"
        kind="AiThreads"
        label={t('MAPLST_Missions')}
        placeholder={t('MAPLST_Search_Mission')}
        about={([, name = '', mark = '', problem = '']) => ({
          more: name,
          mark,
          ...(problem ? { problem: t('MAPLST_Unreadable_Short') } : {}),
        })}
      />
      <div class="line">
        <TextField
          value={mission}
          label={t('MAPLST_New_Mission')}
          placeholder={t('MAPLST_Mission_Example')}
          oncommit={(text) => void (mission = text)}
        />
        <Button tip={t('MAPLST_Add_File_TT')} onclick={() => run(add())}>{t('MAPLST_Add_File')}</Button>
      </div>
    </Section>
    {#if threads.error}
      <p role="alert">{t('MAPLST_Unreadable', threads.error)}</p>
    {:else}
      <Section title={t('MAPLST_Maps')}>
        {#if threads.maps.length}
          <Table columns={mapColumns} label={t('MAPLST_Maps')} count={threads.maps.length}>
            {#snippet cell(at, { id })}
              {const of = $derived(threads.maps[at])}
              {#if of}
                {#if id === 'map'}
                  <span class="kit-cut name" {@attach tooltip([of.map, of.alias].filter(Boolean).join(' '))}>
                    {of.map} <span class="muted">{of.alias}</span>
                  </span>
                {:else if id === 'block'}
                  {hex(of.block)}
                {:else if id === 'rows'}
                  {of.rows}
                {:else if id === 'enemies'}
                  {#if !of.enemies}
                    <span class="muted">{t('MAPLST_Is_Not_Loaded')}</span>
                  {:else}
                    <span class={{ warning: of.enemies.missing || of.enemies.past }}>
                      {t('MAPLST_Enemies', of.enemies.count, of.enemies.missing, of.enemies.past)}
                    </span>
                  {/if}
                {:else}
                  <IconButton
                    icon="Trash"
                    label={`${t('MAPLST_Remove_Map')}: ${of.map}`}
                    tip={t('MAPLST_Remove_Map_TT')}
                    onclick={() => run(edit(path, { kind: 'RemoveMap', map: of.map }))}
                  />
                {/if}
              {/if}
            {/snippet}
          </Table>
          {#if missing.length}<p>{t('MAPLST_Load_To_Generate', missing.join(', '))}</p>{/if}
          <div>
            <Button
              disabled={!!missing.length && t('MAPLST_Load_To_Generate', missing.join(', '))}
              tip={t('MAPLST_Generate_TT')}
              onclick={() => run(edit(path, { kind: 'Generate' }))}
            >
              {t('MAPLST_Generate')}
            </Button>
          </div>
        {:else}
          <p>{t('MAPLST_No_Maps')}</p>
        {/if}
      </Section>
      <Section title={t('MAPLST_Add_Map')} tip={t('MAPLST_Add_Map_About')}>
        <div class="line">
          <TextField
            value={map}
            label={t('MAPLST_Column_Map')}
            placeholder="m01_01_10_00"
            oncommit={(text) => void (map = text)}
          />
          {#if known.value != null}
            <span class="known">{t('MAPLST_Known_Block', hex(known.value))}</span>
          {:else if map.trim()}
            <div class="block" {@attach tooltip(t('MAPLST_Unknown_Block_TT'))}>
              <NumberField
                value={block}
                label={t('MAPLST_Column_Block')}
                oncommit={async (text) => void (block = String(whole(text, 255)))}
              />
            </div>
          {/if}
          <Button tip={t('MAPLST_Add_Map_TT')} onclick={() => run(addMap(path))}>{t('MAPLST_Add_Map')}</Button>
        </div>
      </Section>
      <Section title={t('MAPLST_Entries_Count', threads.rows)} fill>
        <FileTable
          source="map/ai-threads/entries"
          args={{ view: view.view, path }}
          label={t('MAPLST_Entries')}
          {columns}
          menu={() => []}
        >
          {#snippet cells({
            id: row,
            cells: [map = '', index = '', five = '', six = '', twelve = '', enemy, object = ''],
          })}
            <span class="cell"><span class="kit-cut">{map}</span></span>
            <span class="cell">
              <NumberField
                value={index}
                target={{ path, row }}
                label={`${t('MAPLST_Column_Index')}: ${row}`}
                oncommit={async (text, { path, row }) =>
                  edit(path, { kind: 'Index', row, index: whole(text, 0xfffff) })}
              />
            </span>
            {#each slots as { of, count }, at (of)}
              <span class="cell">
                <NumberField
                  value={[five, six, twelve][at] ?? ''}
                  target={{ path, row }}
                  label={`${t('MAPLST_Column_Slot', count)}: ${row}`}
                  oncommit={async (text, { path, row }) =>
                    edit(path, { kind: 'Slot', row, of, slot: whole(text, count - 1) })}
                />
              </span>
            {/each}
            <span class="cell">
              {#if enemy === undefined}
                <span class="muted" {@attach tooltip(t('MAPLST_Load_For_Enemy'))}>-</span>
              {:else if !object}
                <span class="kit-cut invalid" {@attach tooltip(t('MAPLST_Past_TT'))}>{t('MAPLST_No_Enemy')}</span>
              {:else}
                <ObjectLink name={enemy} object={Number(object)} tip={t('MAPLST_Select_Enemy')} />
              {/if}
            </span>
          {/snippet}
          {#snippet empty()}<EmptyState title={t('MAPLST_No_Entries')} />{/snippet}
        </FileTable>
        <div>
          <Button
            disabled={!threads.rows}
            tip={t('MAPLST_Share_Out_TT')}
            onclick={() => run(edit(path, { kind: 'ShareOut' }))}
          >
            {t('MAPLST_Share_Out')}
          </Button>
        </div>
      </Section>
    {/if}
  {/if}
</div>

<style>
  .tool {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  p {
    margin: 0;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
  }

  .name {
    display: block;
    max-width: 100%;
  }

  .block {
    width: 5rem;
  }

  .muted,
  .known {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
