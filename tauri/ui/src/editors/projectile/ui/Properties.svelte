<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import {
    Button,
    ContextMenu,
    EmptyState,
    ErrorPanel,
    IconButton,
    SearchField,
    Tabs,
    tooltip,
    type MenuItem,
  } from '$lib/kit'
  import { PropertyGrid } from '$lib/props'
  import { navigate } from '$lib/shell'
  import type { Link, Row } from '../../../bindings/ed-projectile/ui'
  import { l, outdatedFor, run } from './shared.svelte'

  const api = useProject()
  const answer = resource(() => api.call('projectile/properties'), { outdated: outdatedFor(api.id) })
  const query = resource(() => api.call('projectile/search'), {
    outdated: (event) =>
      event.kind === 'view-changed' &&
      event.project === api.id &&
      event.editor === 'projectile' &&
      event.change === 'Filter',
  })
  const info = $derived(answer.value)
  const source = $derived(info?.source)
  const rows = $derived(source && info ? [source, ...info.attacks] : [])
  const tabs = $derived(
    rows.map(({ param }, index) => ({
      id: param,
      label: param,
      tip: index ? l(index === 1 ? 'Properties_Attack_Tab_Used_TT' : 'Properties_Attack_Tab_Other_TT') : undefined,
    })),
  )
  let chosen = $state.raw<{ uid: number; param: string }>()
  const row = $derived((chosen && chosen.uid === source?.uid && rows.find((r) => r.param === chosen?.param)) || source)
  const target = $derived(row && { source: 'projectile/fields', objects: [row.uid], view: 0 })
  const history = { editor: 'param', view: 0 }
  function open(selected: Row | Link) {
    run(navigate('param/select/-1/' + selected.param + '/' + selected.id, api.id))
  }
  function reveal(link: Link) {
    if (link.uid != null) run(api.call('projectile/select', { row: link.uid }))
  }
  const openItem = (selected: Row | Link): MenuItem => ({
    label: l('Open_In_Param_Editor'),
    tip: l('Open_In_Param_Editor_TT'),
    disabled: selected.uid == null,
    onselect: () => open(selected),
  })
</script>

{#if answer.error && !info}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if info && !source}
  <EmptyState title={l('Properties_None')} />
{:else if info && source && row && target}
  <div class="properties">
    <div class="header">
      <div class="search">
        <SearchField
          value={query.value?.text ?? ''}
          exact={query.value?.exact ?? false}
          onfilter={(text, exact) => api.call('projectile/search-fields', { text, exact })}
          placeholder={l('Properties_Filter_Hint')}
          label={l('Properties_Filter_Hint')}
        />
      </div>
      <IconButton
        icon="ExternalLink"
        label={l('Open_In_Param_Editor')}
        tip={l('Open_In_Param_Editor_TT')}
        onclick={() => open(row)}
      />
    </div>
    <div>
      <Tabs
        {tabs}
        selected={row.param}
        label={l('Window_Properties')}
        onselect={(param) => (chosen = { uid: source.uid, param })}
      />
    </div>
    <div class="label">
      <ContextMenu label={row.label} items={() => [openItem(row)]}>
        <span {@attach tooltip(l('Properties_Row_TT'))}>{row.label}</span>
      </ContextMenu>
      {#if row.uid === info.attacks[0]?.uid}<span class="note">{l('Properties_Attack_Used')}</span>{/if}
    </div>
    <div class="grid">
      <PropertyGrid
        {target}
        {history}
        label={l('Window_Properties')}
        onnavigate={(command) => run(navigate(command, api.id))}
        outdated={(event) =>
          (event.kind === 'view-changed' &&
            event.project === api.id &&
            event.editor === 'projectile' &&
            event.change === 'Filter') ||
          (event.kind === 'settings-changed' &&
            (!event.keys.length ||
              event.keys.some((k) => k === 'ProjectileEditor_Show_Community_Names' || k.startsWith('ParamEditor_'))))}
      />
    </div>
    {#if row.uid === source.uid}
      <div class="links">
        {#if info.attack !== null && info.attack <= 0}<span class="note">{l('Properties_No_Attack')}</span>
        {:else if info.attack !== null && !info.attacks.length}<span class="warn">
            {l('Properties_Missing_Attack', info.attack)}
          </span>{/if}
        {#if info.links.length}
          <strong>{l(info.attack === null ? 'Properties_Spell_Bullets' : 'Properties_Child_Bullets')}</strong>
          {#each info.links as link (link.field + '/' + link.id)}
            <ContextMenu
              label={link.label}
              items={() => [
                { label: l('Show_Bullet'), disabled: link.uid === null, onselect: () => reveal(link) },
                openItem(link),
              ]}
            >
              {#if link.uid === null}
                <span class="warn">{link.field}: {link.label} ({l('Properties_Missing_Row')})</span>
              {:else}
                <Button onclick={() => reveal(link)} tip={l('Show_Bullet')}>{link.field}: {link.label}</Button>
              {/if}
            </ContextMenu>
          {/each}
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .properties {
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
  }
  .header,
  .label {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.3rem;
    min-width: 0;
  }
  .label {
    flex-wrap: wrap;
    overflow-wrap: anywhere;
  }
  .search {
    flex: 1;
    min-width: 0;
  }
  .grid {
    flex: 1;
    min-height: 0;
  }
  .links {
    display: grid;
    gap: 0.25rem;
    padding: 0.45rem;
    max-height: 35%;
    overflow: auto;
  }
  .links:empty {
    display: none;
  }
  .note {
    color: var(--kit-muted);
  }
  .warn {
    color: var(--kit-warning);
  }
</style>
