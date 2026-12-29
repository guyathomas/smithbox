<!-- Comparing to the game reads its unmodified file only on demand. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, IconButton, Section, t } from '$lib/kit'
  import type { EntityInfo } from '../../../bindings/ed-map/entities'
  import { run, useMaps, type MapSettings } from './shared.svelte'
  import Related from './properties/Related.svelte'
  import { objectTitle } from './properties/reference'

  let { object, map, name, settings }: { object: number; map: number; name: string; settings: MapSettings } = $props()
  const { api, view, shared } = useMaps()
  const sections = shared.propertySections

  const compared = resource(async () => {
    if (!sections.vanilla) return null
    const selected = object
    await shared.readVanilla(api, map)
    return { object: selected, ...(await api.call('map/vanilla/compare', { object: selected })) }
  })
  const comparison = $derived(compared.value?.object === object ? compared.value : null)
  const references = resource(async () => {
    if (!settings.values.MapEditor_Properties_Display_Reference_Information) return null
    const selected = object
    return { object: selected, ...(await api.call('map/entities/references', { object: selected })) }
  })
  const links = $derived(references.value?.object === object ? references.value : null)
  const outgoing = $derived.by(() => {
    const unique = new Map<number, { entry: EntityInfo; names: Set<string> }>()
    for (const group of links?.from ?? []) {
      for (const entry of group.objects) {
        const link = unique.get(entry.id) ?? { entry, names: new Set<string>() }
        link.names.add(group.name)
        unique.set(entry.id, link)
      }
    }
    return [...unique.values()]
  })
  function label(info: EntityInfo) {
    return objectTitle(info, settings)
  }
  function revert(paths: string[] | null) {
    run(api.call('map/vanilla/revert', { objects: [object], paths }))
  }
</script>

<Section title={t('MAP_Vanilla_Compare_Header')} bind:open={sections.vanilla}>
  {#if sections.vanilla}
    {#if compared.error}
      <ErrorPanel error={compared.error} onretry={compared.refresh} />
    {:else if comparison}
      {#if comparison.status === 'Modified'}
        <div class="change">
          <span>{t('MAP_Vanilla_Compare_Modified', comparison.fields.length)}</span>
          <Button onclick={() => revert(null)}>{t('MAP_Vanilla_Compare_Revert_Object')}</Button>
        </div>
        {#each comparison.fields as field (field.path)}
          <div class="change">
            <span>{field.path}<br />{field.current} → {field.vanilla}</span>
            <Button disabled={!field.canRevert} onclick={() => revert([field.path])}>
              {t('MAP_Vanilla_Compare_Revert')}
            </Button>
          </div>
        {/each}
      {:else if comparison.status === 'NoVanilla'}
        <span>{t('MAP_Vanilla_Compare_No_Vanilla', name)}</span>
      {:else if comparison.status === 'Added' || comparison.status === 'Unchanged'}
        <span>{t('MAP_Vanilla_Compare_' + comparison.status)}</span>
      {/if}
    {/if}
  {/if}
</Section>

{#snippet objectLink(entry: EntityInfo)}
  <div class="reference">
    <IconButton
      icon="Binoculars"
      label={t('MAP_Properties_GearMenu_Frame') + ' ' + entry.name}
      tip={t('MAP_Properties_GearMenu_Frame_TT')}
      onclick={() => run(api.call('map/properties/frame', { view: view.view, object: entry.id }))}
    />
    <Button
      plain
      tip={entry.typeName + ' · ' + label(entry)}
      onclick={() => run(shared.select(api, view.view, entry.id))}
    >
      {label(entry)}
    </Button>
  </div>
{/snippet}

<Related {object} {name} {settings} />

{#if settings.values.MapEditor_Properties_Display_Reference_Information}
  {#if references.error}
    <ErrorPanel error={references.error} onretry={references.refresh} />
  {:else if links}
    {#if outgoing.length}
      <Section
        title={t('MAP_Properties_References_Header') + ' (' + outgoing.length + ')'}
        tip={t('MAP_Properties_References_Header_TT')}
        bind:open={sections.references}
      >
        {#if sections.references}
          {#each outgoing as link (link.entry.id)}
            <span class="name">{[...link.names].join(', ')}</span>
            {@render objectLink(link.entry)}
          {/each}
        {/if}
      </Section>
    {/if}
    {#if links.to.length}
      <Section
        title={t('MAP_Properties_Referenced_By_Header') + ' (' + links.to.length + ')'}
        tip={t('MAP_Properties_Referenced_By_Header_TT')}
        bind:open={sections.referencedBy}
      >
        {#if sections.referencedBy}
          {#each links.to as entry (entry.id)}
            {@render objectLink(entry)}
          {/each}
        {/if}
      </Section>
    {/if}
  {/if}
{/if}

<style>
  .reference {
    display: flex;
    align-items: center;
    gap: 0.3rem;
  }
  .name {
    color: var(--kit-muted);
    overflow-wrap: anywhere;
  }
  .change {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.4rem;
    overflow-wrap: anywhere;
  }
</style>
