<!-- The groups of the file that this view shows, or the fields of its group. A click shows what is in one. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource, type ListRow } from '$lib/api'
  import { readKeys, partTip } from '../viewport/rendered'
  import {
    afterSelecting,
    Checkbox,
    Dialog,
    EmptyState,
    ErrorPanel,
    IconButton,
    isDialogOpen,
    Progress,
    t,
    tooltip,
    VanillaMark,
    VirtualList,
  } from '$lib/kit'
  import { defineMenus, defineShortcuts, keyText } from '$lib/shell'
  import type { MissingFromGparam } from '../../../bindings/ed-gparam/ui'
  import { targetMenu } from '../search_massedit/targets'
  import { transferMenu, transferShortcuts, useTransfer } from '../transfer/actions.svelte'
  import Buttons from '../transfer/Buttons.svelte'
  import Header from './Header.svelte'
  import { partCog, partMenu, partMenubar, settingKeys, type PartActions, type PartKind } from './menus'
  import { run, settingsOf, useGparam } from './shared.svelte'

  let { kind }: { kind: PartKind } = $props()

  const names = $derived(
    kind === 'Group'
      ? ({
          list: 'groups',
          search: 'Groups',
          title: 'GPARAM_Editor_Group_List',
          add: 'GPARAM_GroupList_Groups_To_Add',
        } as const)
      : ({
          list: 'fields',
          search: 'Fields',
          title: 'GPARAM_Editor_Field_List',
          add: 'GPARAM_FieldList_Fields_To_Add',
        } as const),
  )

  const gparam = useGparam()
  const { api, view, answer } = gparam
  const panel = $derived(gparam.panel)
  const settings = settingsOf(settingKeys)
  const lighting = resource(() => api.call('gparam/viewport/fields'), { outdated: () => false })
  const read = $derived(readKeys(lighting.value ?? [], kind === 'Group' ? undefined : (panel?.group?.key ?? '')))
  const note = $derived(
    t(kind === 'Group' ? 'GPARAM_GroupList_Shown_In_Viewport' : 'GPARAM_FieldList_Shown_In_Viewport'),
  )
  const transfer = useTransfer(
    api,
    view,
    untrack(() => kind),
    () => panel,
  )
  let list = $state<ReturnType<typeof VirtualList>>()

  const shown = $derived(kind === 'Group' ? panel?.group : panel?.field)
  const has = $derived({ add: kind === 'Group' ? panel?.doc != null : !!panel?.group, remove: !!shown })
  const describes = $derived(settings.values[`GparamEditor_${kind}_List_Display_Descriptions`] ?? false)

  // What is missing when the dialog opens, and which of it is ticked
  let missing = $state.raw<MissingFromGparam[]>([])
  let ticked = $state<Record<string, boolean>>({})
  let adding = $state(false)
  const chosen = $derived(missing.filter(({ id }) => ticked[id]).map(({ id }) => id))

  async function ask() {
    if (!has.add) return
    missing = await api.call(`gparam/${names.list}/missing`, { view: view.view })
    ticked = {}
    adding = true
  }

  function tickAll() {
    const all = chosen.length < missing.length
    ticked = Object.fromEntries(missing.map(({ id }) => [id, all]))
  }

  const add = (ids: string[] | null) => api.call(`gparam/${names.list}/add`, { view: view.view, ids })
  const actions: PartActions = {
    add: () => run(ask()),
    addAll: () => run(add(null)),
    remove: () => run(afterSelecting(() => api.call(`gparam/${names.list}/delete`, { view: view.view }))),
  }

  // Which of the two it is doesn't change
  const context = untrack(() => `gparam/${names.list}`)
  defineShortcuts([
    { id: 'Add', context, run: () => (has.add && !isDialogOpen() ? actions.add() : false) },
    { id: 'Delete', context, run: () => (has.remove ? actions.remove() : false) },
    ...transferShortcuts(context, transfer),
  ])
  defineMenus({ editor: 'gparam', edit: () => [partMenubar(kind, has, actions)] })
</script>

{#snippet part(row: ListRow)}
  {const rendered = $derived(settings.values.GparamEditor_Highlight_Viewport_Fields && read.has(row.cells[1] ?? ''))}
  <span class="kit-cut" {@attach tooltip(partTip(describes ? row.cells[2] : undefined, rendered ? note : undefined))}>
    <VanillaMark status={row.vanilla}>{row.cells[0]}</VanillaMark>
  </span>
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel?.error && kind === 'Group'}
  <EmptyState title={t('GPARAM_File_Open_Failed', panel.file?.name ?? '')} text={panel.error} />
{:else if panel && !has.add}
  {#if panel.file && panel.doc === null && !panel.error}
    <Progress value={null} label={t('GPARAM_File_Opening', panel.file.name)} />
  {:else}
    <EmptyState title={t(kind === 'Group' ? 'GPARAM_Groups_Choose_File' : 'GPARAM_Fields_Choose_Group')} />
  {/if}
{:else if panel}
  <div class="panel">
    <Header
      title={t(names.title)}
      cog={() => partCog(kind, settings.values, settings.set, has, actions)}
      search={kind === 'Group' ? panel.searches.groups : panel.searches.fields}
      onsearch={(text, exact) => gparam.search(names.search, text, exact)}
      onleave={() => list?.focus()}
    >
      <IconButton icon="Plus" label={t(`${names.add}_Header`)} shortcut={keyText('Add')} onclick={actions.add} />
      <IconButton
        icon="Trash"
        label={t(kind === 'Group' ? 'GPARAM_Groups_Delete' : 'GPARAM_Fields_Delete')}
        shortcut={keyText('Delete')}
        disabled={!has.remove}
        onclick={actions.remove}
      />
      <Buttons {kind} act={transfer} />
    </Header>
    <div class="list">
      <VirtualList
        bind:this={list}
        source={context}
        args={{ view: view.view }}
        label={t(names.title)}
        row={part}
        multiple={false}
        active={shown?.id}
        outdated={gparam.outdated}
        menu={(row) => [
          ...partMenu(kind, row, has.add, actions),
          ...transferMenu(kind, !!row, transfer),
          ...targetMenu(kind, api.id, view.view, row, panel),
        ]}
      >
        {#snippet empty()}
          <EmptyState
            title={t('GPARAM_List_No_Match')}
            text={t(kind === 'Group' ? 'GPARAM_GroupList_Empty_Selectable_TT' : 'GPARAM_FieldList_Empty_Selectable_TT')}
          />
        {/snippet}
      </VirtualList>
    </div>
  </div>
{/if}

<Dialog
  bind:open={adding}
  title={t(`${names.add}_Header`)}
  apply={t(`GPARAM_${kind}List_Context_Add_Header`)}
  blocked={chosen.length ? false : t('GPARAM_Add_Nothing_Chosen')}
  onapply={() => add(chosen)}
>
  {#if missing.length}
    <Checkbox
      checked={chosen.length === missing.length}
      mixed={chosen.length > 0 && chosen.length < missing.length}
      onchange={tickAll}
    >
      {t(`${names.add}_Toggle_All`)}
    </Checkbox>
    <div class="missing">
      {#each missing as { id, name } (id)}
        <Checkbox checked={ticked[id] ?? false} onchange={(on) => void (ticked[id] = on)}>{name}</Checkbox>
      {/each}
    </div>
  {:else}
    <p>{t(kind === 'Group' ? 'GPARAM_Groups_None_Missing' : 'GPARAM_Fields_None_Missing')}</p>
  {/if}
</Dialog>

<style>
  .panel,
  .list {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .panel {
    height: 100%;
  }

  .list {
    flex: 1;
  }

  .missing {
    display: flex;
    flex-direction: column;
    max-height: 50vh;
    margin-top: 0.4rem;
    padding-top: 0.4rem;
    border-top: 1px solid var(--kit-line);
    overflow: auto;
  }
</style>
