<!-- The IDs of `PartsTokenParam` that the enemies of each map have (`PartsTokenIdListTool.cs`). -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { Button, EmptyState, ErrorPanel, NumberField, Section, t, TextField, tooltip, type MenuItem } from '$lib/kit'
  import type { MapPartTokensEdit } from '../../../bindings/ed-maptools/list_files'
  import { item } from '../ui/menus'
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
      await openFiles(api, 'PartTokens')
      return api.call('map/part-tokens/state', { view: view.view })
    },
  )
  const tokens = $derived(answer.value)

  const columns = $derived([
    { id: 'index', label: t('MAPLST_Column_Index'), share: 0.14 },
    { id: 'id', label: t('MAPLST_Column_Id'), share: 0.25 },
    { id: 'name', label: t('MAPLST_Column_Row_Name'), share: 0.33 },
    { id: 'enemy', label: t('MAPLST_Column_Enemy'), share: 0.33 },
  ])

  let map = $state('')
  let told = $state('')

  async function add() {
    told = ''
    told = await api.call('map/part-tokens/add', { view: view.view, map })
    map = ''
  }

  const edit = (map: string, edit: MapPartTokensEdit) =>
    api.call('map/part-tokens/edit', { view: view.view, map, edit })

  const menu =
    (map: string) =>
    ({ id: entry }: ListRow): MenuItem[] => {
      const act = (change: MapPartTokensEdit) => () => run(edit(map, change))
      return [
        item('MAPLST_Insert_Above', act({ kind: 'Insert', at: entry })),
        item('MAPLST_Insert_Below', act({ kind: 'Insert', at: entry + 1 })),
        item('MAPLST_Duplicate', act({ kind: 'Duplicate', entry })),
        item('MAPLST_Move_Up', act({ kind: 'Move', entry, down: false })),
        item('MAPLST_Move_Down', act({ kind: 'Move', entry, down: true })),
        '-',
        item('MAPLST_Delete', act({ kind: 'Delete', entry }), { danger: true }),
      ]
    }
</script>

<p>{t('MAPLST_Tokens_About')}</p>
<p>{t('MAPLST_Tokens_Order')}</p>
{#if answer.error && !tokens}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if tokens === null}
  <p>{t('MAPLST_No_Files')}</p>
{:else if tokens?.error}
  <p role="alert">{t('MAPLST_Unreadable', tokens.error)}</p>
{:else if tokens}
  {const list = $derived(tokens.list)}
  <Section title={t('MAPLST_Lists')}>
    <FileActions kind="PartTokens" unsaved={tokens.unsaved} />
    <FileList
      source="map/part-tokens/lists"
      kind="PartTokens"
      label={t('MAPLST_Lists')}
      placeholder={t('MAPLST_Search_Map')}
      about={([, alias = '', mark = '', state = '']) => ({
        more: alias,
        mark,
        ...(state ? { problem: t(state === 'none' ? 'MAPLST_No_Such_Map' : 'MAPLST_Differs') } : {}),
      })}
    />
    <div class="line">
      <TextField
        value={map}
        label={t('MAPLST_Add_List')}
        placeholder="m01_03_70_00"
        oncommit={(text) => void (map = text)}
      />
      <Button tip={t('MAPLST_Add_List_TT')} onclick={() => run(add())}>{t('MAPLST_Add_List')}</Button>
      <Button
        disabled={!list}
        tip={t('MAPLST_Remove_List_TT')}
        onclick={() => run(list ? edit(list.map, { kind: 'Remove' }) : Promise.resolve())}
      >
        {t('MAPLST_Remove_List')}
      </Button>
    </div>
    {#if told}<p role="status">{told}</p>{/if}
  </Section>
  {#if list}
    <Section title={t('MAPLST_Of_Map', list.map, list.alias)}>
      {#if !list.hasMap}<p class="warning">{t('MAPLST_No_Such_Map')}</p>{/if}
      {#if !list.enemies}
        <p>{t('MAPLST_Load_To_Compare')}</p>
      {:else if list.enemies.same}
        <p>{t('MAPLST_Tokens_Same', list.enemies.count)}</p>
      {:else}
        <p class="warning">{t('MAPLST_Tokens_Differ', list.enemies.count)}</p>
      {/if}
      <div>
        <Button
          disabled={!list.enemies && t('MAPLST_Not_Loaded', list.map)}
          tip={t('MAPLST_From_Map_TT')}
          onclick={() => run(edit(list.map, { kind: 'FromMap' }))}
        >
          {t('MAPLST_From_Map')}
        </Button>
      </div>
    </Section>
    <Section title={t('MAPLST_Entries_Count', list.count)} fill>
      <FileTable
        source="map/part-tokens/entries"
        args={{ view: view.view, map: list.map }}
        label={t('MAPLST_Entries')}
        {columns}
        menu={menu(list.map)}
      >
        {#snippet cells({
          id: entry,
          cells: [index = '', id = '', name = '', problem = '', enemy, wants = '', object = ''],
        })}
          <span class="cell muted">{index}</span>
          <span class="cell">
            <NumberField
              value={id}
              target={{ map: list.map, entry }}
              label={`${t('MAPLST_Column_Id')}: ${index}`}
              oncommit={async (text, { map, entry }) => edit(map, { kind: 'Set', entry, id: whole(text) })}
            />
          </span>
          <span class="cell">
            {#if problem}
              <span
                class="kit-cut invalid"
                {@attach tooltip(t(problem === 'none' ? 'MAPLST_No_Row_TT' : 'MAPLST_No_Param_TT'))}
              >
                {t('MAPLST_No_Row')}
              </span>
            {:else}
              <span class="kit-cut">{name}</span>
            {/if}
          </span>
          <span class="cell">
            {#if enemy === undefined}
              <span class="muted" {@attach tooltip(t('MAPLST_Load_For_Enemy'))}>-</span>
            {:else if !object}
              <span class="kit-cut invalid" {@attach tooltip(t('MAPLST_No_Enemy_TT'))}>{t('MAPLST_No_Enemy')}</span>
            {:else}
              <ObjectLink
                name={enemy}
                object={Number(object)}
                tip={wants === id ? t('MAPLST_Select_Enemy') : t('MAPLST_Other_Token_TT', wants)}
                invalid={wants !== id}
              />
            {/if}
          </span>
        {/snippet}
        {#snippet empty()}<EmptyState title={t('MAPLST_No_Entries')} />{/snippet}
      </FileTable>
      <div>
        <Button tip={t('MAPLST_Add_Token_TT')} onclick={() => run(edit(list.map, { kind: 'Insert', at: null }))}>
          {t('MAPLST_Add_Entry')}
        </Button>
      </div>
    </Section>
  {/if}
{/if}

<style>
  .line {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
