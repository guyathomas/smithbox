<script lang="ts">
  import { Button, Checkbox, EmptyState, ErrorPanel, SearchField, Section, TextField, choose } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type { SelectionGroup } from '../../../bindings/ed-maptools/selection'
  import { askToClear } from '../../map/ui/actions'
  import { run, useMaps } from '../../map/ui/shared.svelte'
  import { c, g, lists, look, useGroup, edit } from './actions.svelte'

  const { api, view } = useMaps()
  const result = lists(api, () => view.view)
  const data = $derived(result.value)
  const settings = settingsOf(['MapEditor_MapContentGroup_AutoAdjustName', 'MapEditor_Selection_Group_Confirm_Delete'])
  let name = $state('')
  let current = $state('')
  let filter = $state('')
  let exact = $state(false)
  const shown = $derived(
    (data?.groups ?? []).filter(
      (row) =>
        !filter ||
        (exact
          ? row.name.toLowerCase() === filter.toLowerCase()
          : row.name.toLowerCase().includes(filter.toLowerCase())),
    ),
  )
  const group = $derived(shown.find((row) => row.guid === current) ?? shown[0])
  async function add() {
    if (!data?.selected.length) return
    const title = name.trim() || c('New')
    const v = view.view
    await edit(api, v, data.map, 'Create', '', title, data.selected)
    const answer = await api.call('map/selection/groups', { view: v })
    if (answer?.map === data?.map) {
      current = answer?.groups.at(-1)?.guid ?? ''
      name = ''
      filter = ''
    }
  }
  async function remove(group: SelectionGroup, what: 'objects' | 'group' | 'both') {
    if (!data) return
    const v = view.view
    const map = data.map
    const objects = group.objects
    if (settings.values.MapEditor_Selection_Group_Confirm_Delete !== false || what !== 'group') {
      const confirmed = await choose({
        title: g('Delete_Header'),
        text: c('Confirm', group.name),
        choices: [
          { id: 'delete', label: c('Delete') },
          { id: 'cancel', label: c('Keep') },
        ],
      })
      if (confirmed !== 'delete') return
    }
    if (what === 'group') return edit(api, v, map, 'Delete', group.guid, '')
    const clear = await askToClear(await api.call('map/object/broken-references', { objects, map: null }))
    if (clear === undefined) return
    if (what === 'objects') return api.call('map/object/delete', { objects, clearReferences: clear })
    return edit(api, v, map, 'DeleteWithObjects', group.guid, '', objects, clear)
  }
</script>

{#if result.error}
  <ErrorPanel error={result.error} onretry={result.refresh} />
{:else if data}
  <div class="tool">
    <Section title={data.name}>
      <p>{g('Hint')}</p>
      <Checkbox
        checked={!!settings.values.MapEditor_MapContentGroup_AutoAdjustName}
        tip={g('Auto_Adjust_Name_TT')}
        onchange={(v) => settings.set({ MapEditor_MapContentGroup_AutoAdjustName: v })}
      >
        {g('Auto_Adjust_Name')}
      </Checkbox>
      <div class="actions">
        <TextField label={c('Name')} value={name} placeholder={c('Name')} oncommit={(v) => (name = v)} />
        <Button primary disabled={!data.selected.length} onclick={() => run(add())}>{g('Create')}</Button>
      </div>
      <small>{c('SelectedMap', data.name)}</small>
    </Section>
    <Section title={g('Groups_Header')}>
      <div class="actions">
        <SearchField label={c('Filter')} value={filter} onfilter={(v) => (filter = v)} />
        <Checkbox checked={exact} onchange={(v) => (exact = v)}>{c('Exact')}</Checkbox>
      </div>
      <div class="list">
        {#each shown as row (row.guid)}
          <button
            aria-pressed={row.guid === group?.guid}
            onclick={() => {
              current = row.guid
              run(useGroup(api, view.view, data, row, 'Select'))
            }}
            ondblclick={() => run(useGroup(api, view.view, data, row, 'Frame'))}
          >
            {c('GroupTitle', row.name, row.objects.length)}
          </button>
        {:else}
          <p>{g('No_Groups')}</p>
        {/each}
      </div>
    </Section>
    {#if group}
      {#key group.guid}
        <Section title={g('Name_Header')}>
          <TextField
            value={group.name}
            label={g('Name_Header')}
            target={{ guid: group.guid, map: data.map, view: view.view }}
            oncommit={(name, target) => edit(api, target.view, target.map, 'Rename', target.guid, name)}
          />
        </Section>
        {#if group.missing.length}<details><summary>{c('Missing')}</summary>{group.missing.join(', ')}</details>{/if}
        <Section title={g('Selection_Header')}>
          <div class="actions">
            <Button
              disabled={!group.objects.length}
              onclick={() => run(useGroup(api, view.view, data, group, 'Frame'))}
            >
              {g('Select')}
            </Button>
            <Button disabled={!group.objects.length} onclick={() => run(useGroup(api, view.view, data, group, 'Add'))}>
              {g('Add_To_Selection')}
            </Button>
            <Button disabled={!group.objects.length} onclick={() => run(useGroup(api, view.view, data, group, 'Pull'))}>
              {g('Pull_To_Camera')}
            </Button>
            <Button
              disabled={!group.objects.length}
              onclick={() =>
                run(api.call('map/object/duplicate', { objects: group.objects, group: true, map: null, node: null }))}
            >
              {g('Duplicate')}
            </Button>
          </div>
        </Section>
        <Section title={g('Edit_Contents_Header')}>
          <div class="actions">
            <Button
              disabled={!data.selected.length}
              onclick={() => run(edit(api, view.view, data.map, 'Add', group.guid, '', data.selected))}
            >
              {g('Add_Selected')}
            </Button>
            <Button
              disabled={!data.selected.length}
              onclick={() => run(edit(api, view.view, data.map, 'Remove', group.guid, '', data.selected))}
            >
              {g('Remove_Selected')}
            </Button>
            <Button onclick={() => run(look(api, view.view, data.map, group.objects, 'Show'))}>{g('Show')}</Button>
            <Button onclick={() => run(look(api, view.view, data.map, group.objects, 'Hide'))}>{g('Hide')}</Button>
          </div>
        </Section>
        <Section title={g('Delete_Header')}>
          <div class="actions">
            <Button onclick={() => run(remove(group, 'group'))}>{g('Delete_Group')}</Button>
            <Button disabled={!group.objects.length} onclick={() => run(remove(group, 'objects'))}>
              {g('Delete_Objects')}
            </Button>
            <Button disabled={!group.objects.length} onclick={() => run(remove(group, 'both'))}>
              {g('Delete_Group_And_Objects')}
            </Button>
          </div>
        </Section>
      {/key}
    {/if}
  </div>
{:else}
  <EmptyState title={g('No_Map')} />
{/if}

<style>
  .tool {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.4rem;
  }
  .actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.3rem;
    margin-block: 0.3rem;
  }
  .list {
    max-height: 15rem;
    overflow: auto;
    border: 1px solid var(--kit-line);
  }
  button {
    display: block;
    cursor: pointer;
    padding: 0.4rem;
    color: inherit;
    background: none;
    text-align: left;
    overflow-wrap: anywhere;
    border: 0;
    width: 100%;
    font: inherit;
  }
  button:hover {
    background: var(--kit-faint);
  }
  button[aria-pressed='true'] {
    background: color-mix(in srgb, var(--kit-accent) 26%, transparent);
  }
  p,
  small {
    margin: 0.3rem 0;
    color: var(--kit-muted);
  }
</style>
