<!-- Selections that are kept with a map, to select or change them again (`SelectionGroupsTool.cs`). -->
<script lang="ts">
  import { resource, type Event, type ListRow } from '$lib/api'
  import {
    afterSelecting,
    Button,
    Checkbox,
    EmptyState,
    ErrorPanel,
    SearchField,
    Section,
    t,
    TextField,
    VirtualList,
    type MenuItem,
  } from '$lib/kit'
  import { defineShortcuts, keyText, settingsOf } from '$lib/shell'
  import { askToClear, deleteObjects } from '../ui/actions'
  import { edit as editGroup } from '../../maptools/selection/actions.svelte'
  import { item } from '../ui/menus'
  import { isOf, run, useMaps } from '../ui/shared.svelte'
  import { choicesOf } from './state.svelte'

  const { api, view, shared } = useMaps()
  const settings = settingsOf(['MapEditor_MapContentGroup_AutoAdjustName'])
  const choices = $derived(choicesOf(api.id, view.view))
  const title = $derived(t('MAP_SelectionGroups_Groups_Header'))

  // An undo or redo of a group edit can change the map without changing the view.
  const outdated = (event: Event) =>
    isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id)
  const answer = resource(() => api.call('map/groups/state', { view: view.view }), { outdated })
  const state = $derived(answer.value)
  const group = $derived(state?.group)
  const noSelection = $derived(!state?.hasSelection && t('MAP_Actions_Nothing_Selected'))
  const args = $derived({ view: view.view, ...choices.groups })

  /** The group that is picked by then, as a key can follow a click at once. */
  const withPicked = (act: (of: { view: number; group: string }) => Promise<unknown>) =>
    run(
      afterSelecting(async () => {
        const now = await api.call('map/groups/state', { view: view.view })
        if (now?.group) await act({ view: view.view, group: now.group.id })
      }),
    )
  const create = () => run(api.call('map/groups/create', { view: view.view }))
  const deselect = () => run(afterSelecting(() => api.call('map/groups/deselect', { view: view.view })))
  const select = (add: boolean) =>
    withPicked(async (of) => {
      await api.call('map/groups/select', { ...of, add })
      if (!add) shared.wanted[view.view] = { object: null }
    })
  const duplicate = () =>
    withPicked(async (of) => {
      const objects = await api.call('map/groups/select', { ...of, add: false })
      if (objects.length) await api.call('map/object/duplicate', { objects, map: null, node: null, group: true })
    })
  const change = (add: boolean) => withPicked((of) => api.call('map/groups/change-objects', { ...of, add }))
  const show = (visible: boolean) => withPicked((of) => api.call('map/groups/show', { ...of, visible }))
  const remove = () => withPicked((of) => api.call('map/groups/delete', of))
  const removeObjects = (andGroup: boolean) =>
    withPicked(async (of) => {
      if (!andGroup) {
        const objects = await api.call('map/groups/select', { ...of, add: false })
        return deleteObjects(api, objects)
      }
      // Keep the exact membership the user reviewed. The edit checks it again after the dialog,
      // then changes the group and its objects in one undo step.
      const list = await api.call('map/selection/groups', { view: of.view })
      const group = list?.groups.find((entry) => entry.guid === of.group)
      if (!list || !group) return
      const { objects } = group
      const clear = objects.length
        ? await askToClear(await api.call('map/object/broken-references', { objects, map: null }))
        : false
      if (clear !== undefined)
        await editGroup(api, of.view, list.map, 'DeleteWithObjects', of.group, '', objects, clear)
    })

  // More specific than those of Map Contents: they are about the group, not the selected objects
  defineShortcuts([
    { id: 'Duplicate', context: 'map/groups', run: duplicate },
    { id: 'Delete', context: 'map/groups', run: remove },
    { id: 'MapEditor_Deselect_All', context: 'map/groups', run: deselect },
  ])

  const act = (name: string, onselect: () => unknown, more: Parameters<typeof item>[2] = {}) =>
    item(`MAP_SelectionGroups_${name}`, onselect, { tip: t(`MAP_SelectionGroups_${name}_TT`), ...more })
  const selecting = $derived([act('Select', () => select(false)), act('Add_To_Selection', () => select(true))])
  const deleting = $derived([
    act('Delete_Group', remove, { danger: true }),
    act('Delete_Group_And_Objects', () => removeObjects(true), { danger: true }),
    act('Delete_Objects', () => removeObjects(false), { danger: true }),
  ])
  const sections = $derived([
    { name: 'Selection', actions: selecting },
    { name: 'Objects', actions: [act('Duplicate', duplicate)] },
    {
      name: 'Edit_Contents',
      actions: [
        act('Add_Selected', () => change(true), { disabled: noSelection }),
        act('Remove_Selected', () => change(false), { disabled: noSelection }),
      ],
    },
    { name: 'Visibility', actions: [act('Show', () => show(true)), act('Hide', () => show(false))] },
    { name: 'Delete', actions: deleting },
  ])
  const menu = (row: ListRow | undefined): MenuItem[] =>
    row ? [...selecting, act('Duplicate', duplicate, { shortcut: 'Duplicate' }), '-', ...deleting] : []

  /** Shift adds what is in the group to the selection. */
  function click(event: MouseEvent) {
    if (event.shiftKey && (event.target as Element).closest('[role="option"]')) select(true)
  }
</script>

<div class="tool">
  <p>{t('MAP_SelectionGroups_Hint')}</p>
  {#if answer.error && !state}
    <ErrorPanel error={answer.error} onretry={answer.refresh} />
  {:else if state === null}
    <p>{t('MAP_SelectionGroups_No_Map')}</p>
  {:else if state}
    <Section title={t('MAP_SelectionGroups_Options_Header')} tip={t('MAP_SelectionGroups_Options_Header_TT')}>
      <Checkbox
        checked={settings.values.MapEditor_MapContentGroup_AutoAdjustName ?? false}
        tip={t('MAP_SelectionGroups_Auto_Adjust_Name_TT')}
        onchange={(on) => settings.set({ MapEditor_MapContentGroup_AutoAdjustName: on })}
      >
        {t('MAP_SelectionGroups_Auto_Adjust_Name')}
      </Checkbox>
    </Section>
    <Section title={t('MAP_SelectionGroups_Actions_Header')} tip={t('MAP_SelectionGroups_Actions_Header_TT')}>
      <Button
        disabled={noSelection}
        tip={t('MAP_SelectionGroups_Create_TT', keyText('MapEditor_Create_Map_Group_Entry') ?? '-')}
        onclick={create}
      >
        {t('MAP_SelectionGroups_Create')}
      </Button>
    </Section>
    <div class="columns">
      <div class="groups">
        <Section {title} tip={t('MAP_SelectionGroups_Groups_Header_TT')} fill>
          <SearchField
            value={choices.groups.search}
            exact={choices.groups.exact}
            onfilter={(search, exact) => (choices.groups = { search, exact })}
          />
          <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
          <div class="list" data-focus="map/groups" onclick={click}>
            <VirtualList
              source="map/groups"
              {args}
              label={title}
              {menu}
              outdated={(event) => (outdated(event) ? 'list' : undefined)}
              onactivate={() => select(false)}
            >
              {#snippet row(row)}
                <span class="kit-cut">{row.cells[0]}</span>
                <span class="count">{row.cells[1]}</span>
              {/snippet}
              {#snippet empty()}
                {#if !state.count}<EmptyState title={t('MAP_SelectionGroups_No_Groups')} />{/if}
              {/snippet}
            </VirtualList>
          </div>
        </Section>
      </div>
      <div class="actions">
        {#if group}
          <Section title={t('MAP_SelectionGroups_Name_Header')} tip={t('MAP_SelectionGroups_Name_Header_TT')}>
            <TextField
              value={group.name}
              target={group.id}
              label={t('MAP_SelectionGroups_Name_Header')}
              oncommit={async (name, id) => {
                await api.call('map/groups/rename', { view: view.view, group: id, name })
              }}
            />
          </Section>
          {#each sections as { name, actions } (name)}
            <Section title={t(`MAP_SelectionGroups_${name}_Header`)} tip={t(`MAP_SelectionGroups_${name}_Header_TT`)}>
              <div class="buttons">
                {#each actions as { label, tip, disabled, onselect } (label)}
                  <Button {tip} disabled={disabled ?? false} onclick={() => onselect?.()}>{label}</Button>
                {/each}
              </div>
            </Section>
          {/each}
          <Section
            title={t('MAP_SelectionGroups_Contents_Header', group.objects.length)}
            tip={t('MAP_SelectionGroups_Contents_Header_TT')}
          >
            {#if group.objects.length}
              <ul class="kit-selectable" aria-label={t('MAP_SelectionGroups_Contents_Header', group.objects.length)}>
                {#each group.objects as name (name)}<li>{name}</li>{/each}
              </ul>
            {:else}
              <p>{t('MAP_SelectionGroups_Contents_Empty')}</p>
            {/if}
          </Section>
        {:else}
          <p>{t('MAP_SelectionGroups_No_Group_Selected')}</p>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .tool {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
    container-type: inline-size;
  }

  p {
    margin: 0;
  }

  .columns {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
  }

  .groups {
    display: flex;
    flex-direction: column;
    height: 16rem;
    min-width: 0;
  }

  .list {
    flex: 1;
    min-height: 0;
  }

  .actions {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    min-width: 0;
  }

  .buttons {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(11rem, 1fr));
    gap: 0.3rem;
  }

  .count {
    margin-left: auto;
    color: var(--kit-muted);
  }

  ul {
    max-height: 16rem;
    margin: 0;
    padding: 0;
    overflow: auto;
    list-style: none;
  }

  @container (width >= 34rem) {
    .columns {
      flex-direction: row;
    }

    .groups {
      flex: 0.45;
      height: auto;
      min-height: 16rem;
    }

    .actions {
      flex: 0.55;
    }
  }
</style>
