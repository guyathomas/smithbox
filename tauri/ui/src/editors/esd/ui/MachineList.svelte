<!-- The machines of the ESD that this view shows: those that the game starts, then those that other machines run. -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { Alias, EmptyState, ErrorPanel, IconButton, Progress, t, tooltip, VirtualList, type MenuItem } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type { Named } from '../../../bindings/ed-esd/esd_core'
  import type { EsdMachineEdit } from '../../../bindings/ed-esd/ui'
  import AliasField from './AliasField.svelte'
  import Header from './Header.svelte'
  import { item, machineCog, settingKeys } from './menus'
  import { listOutdated, run, useEsd } from './shared.svelte'

  const esd = useEsd()
  const { api, view, answer } = esd
  const panel = $derived(esd.panel)
  const settings = settingsOf(settingKeys)
  let list = $state<ReturnType<typeof VirtualList>>()

  /** The row has the last 32 bits of the ID. */
  const active = $derived(panel?.machine == null ? undefined : Number(BigInt.asUintN(32, BigInt(panel.machine))))
  const jump = $derived(active === undefined ? undefined : () => run(list!.reveal(active)))
  const edit = (edit: EsdMachineEdit) => run(api.call('esd/machine/edit', { view: view.view, edit }))
  const create = (): MenuItem =>
    item('ESD_Edit_New_Machine', () => edit({ kind: 'New' }), {
      ...(panel?.isDes ? { tip: t('ESD_Edit_New_Machine_Des_TT') } : {}),
      disabled: !panel?.machine,
    })

  function info({ cells }: ListRow): string {
    const states = settings.values.EsdEditor_Machine_List_Display_State_Count
    const calls = settings.values.EsdEditor_Machine_List_Display_Call_Count && cells[8] !== '0'
    if (states)
      return calls ? t('ESD_MachineList_Info_Called', cells[2]!, cells[8]!) : t('ESD_MachineList_Info', cells[2]!)
    return calls ? t('ESD_MachineList_Info_Called_Only', cells[8]!) : ''
  }
  const isSub = ({ cells }: ListRow) => !!cells[0]?.startsWith('x')
  const about = (row: ListRow) =>
    [
      t(isSub(row) ? 'ESD_MachineList_Sub_TT' : 'ESD_MachineList_Entry_TT', row.cells[6]!, row.cells[7]!),
      row.cells[4] && t('ESD_Alias_Edd_Name', row.cells[4]),
    ]
      .filter(Boolean)
      .join('\n')

  let named = $state.raw<{ of: Named; value: string; given: string }>()
  function menu(row: ListRow | undefined): MenuItem[] {
    if (!row) return [create()]
    const [, , , alias = '', given = '', refusal, machine = ''] = row.cells
    if (panel?.file) named = { of: { kind: 'Machine', file: panel.file.file, machine }, value: alias, given }
    return [
      { label: t('ESD_Alias_Menu'), tip: t('ESD_Alias_Menu_Machine_TT'), items: [{ fields: aliasField }] },
      '-',
      create(),
      item('ESD_Edit_Duplicate_Machine', () => edit({ kind: 'Duplicate', machine })),
      {
        label: t('ESD_Edit_Delete_Machine'),
        tip: isSub(row) ? undefined : t('ESD_Edit_Delete_Entry_Machine_TT'),
        disabled: refusal || false,
        danger: true,
        onselect: () => edit({ kind: 'Delete', machine }),
      },
    ]
  }
</script>

{#snippet machine(row: ListRow)}
  <span class="id" {@attach tooltip(about(row))}>{row.cells[0]}</span>
  {#if settings.values.EsdEditor_Machine_List_Display_Aliases}
    <Alias text={row.cells[1] ?? ''} mode={settings.values.EsdEditor_Machine_List_Truncate_Aliases ? 'cut' : 'full'} />
  {/if}
  <span class="info">{info(row)}</span>
{/snippet}

{#snippet aliasField()}{#if named}<AliasField {api} {...named} />{/if}{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel && !panel.container}
  <EmptyState title={t('ESD_MachineList_No_File')} />
{:else if panel?.container && panel.container.problem !== null}
  <EmptyState title={t('ESD_File_Not_Loaded')} text={panel.container.problem} />
{:else if panel?.container && !panel.container.read}
  <Progress value={null} label={panel.container.name} />
{:else if panel && !panel.file}
  <EmptyState title={t('ESD_MachineList_Pick_Esd')} />
{:else if panel?.file && panel.file.problem !== null}
  <EmptyState title={t('ESD_MachineList_Not_Loaded')} text={panel.file.problem} />
{:else if panel}
  <div class="panel">
    <Header
      title={t('ESD_MachineList_Header')}
      cog={() => machineCog(settings, jump)}
      search={panel.machineSearch}
      onsearch={(text, exact) => esd.search('Machines', text, exact)}
      onleave={() => list?.focus()}
    >
      <IconButton icon="Crosshairs" label={t('ESD_MachineList_Jump_TT')} disabled={!jump} onclick={jump} />
    </Header>
    <VirtualList
      bind:this={list}
      source="esd/view-machines"
      args={{ view: view.view }}
      label={t('ESD_MachineList_Header')}
      row={machine}
      multiple={false}
      {active}
      outdated={listOutdated(api.id, () => view.view)}
      {menu}
    >
      {#snippet empty()}<EmptyState title={t('ESD_List_No_Match')} />{/snippet}
    </VirtualList>
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .id,
  .info {
    flex: none;
  }

  .info {
    color: var(--kit-muted);
  }
</style>
