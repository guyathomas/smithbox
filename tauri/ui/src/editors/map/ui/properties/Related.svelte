<!-- Only the selected object's behavior is read here. A loaded ER target
     may acquire collision meshes without changing either map document. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, IconButton, Section, t } from '$lib/kit'
  import { navigate } from '$lib/shell'
  import type { Base, Stamp } from '../../../../bindings/ed-map/properties'
  import { isOf, run, useMaps, type MapSettings } from '../shared.svelte'
  import Collision from './Collision.svelte'
  import Connection from './Connection.svelte'
  import Destination from './Destination.svelte'
  import { l } from './connection'

  let { object, name, settings }: { object: number; name: string; settings: MapSettings } = $props()
  const { api, view, shared } = useMaps()
  const sections = shared.propertySections
  const behavior = $derived(settings.values.MapEditor_Properties_Display_Behavior_Information)
  const references = $derived(settings.values.MapEditor_Properties_Display_Reference_Information)
  const answer = resource(
    async () => {
      if (!behavior && !references) return null
      return api.call('map/properties/related', { view: view.view, object })
    },
    {
      outdated: (event) =>
        isOf(event, api.id) ||
        event.kind === 'locale-changed' ||
        ((event.kind === 'doc-changed' || event.kind === 'files-changed') && event.project === api.id),
    },
  )
  const details = $derived(
    answer.value?.stamp.object === object && answer.value.stamp.view === view.view ? answer.value : null,
  )
  const jump = $derived(details?.jump)
  const watching = $derived(
    !!(behavior && sections.connection && details?.connection?.reciprocal && details.connection.collision),
  )
  $effect(() => {
    if (!watching) return
    const timer = setInterval(() => {
      if (!answer.loading && document.visibilityState === 'visible') answer.refresh()
    }, 1000)
    return () => clearInterval(timer)
  })

  async function preview(stamp: Stamp, row: Base) {
    await api.call('map/properties/base', { stamp, base: row.base, variation: row.variation, reset: row.placed })
    answer.refresh()
  }
</script>

{#if answer.error && (behavior || references)}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if details}
  {#if behavior}
    {#if details.destination}
      <Section title={l('Target_Header')} bind:open={sections.destination}>
        {#if sections.destination}
          <Destination destination={details.destination} stamp={details.stamp} />
        {/if}
      </Section>
    {/if}
    {#if details.collision}
      <Section
        title={l('Collision_Header', details.collision.connections.length)}
        tip={l('Collision_Header_TT')}
        bind:open={sections.collision}
      >
        {#if sections.collision}
          {#key object}
            <Collision stamp={details.stamp} info={details.collision} />
          {/key}
        {/if}
      </Section>
    {/if}
    {#if details.connection}
      <Section title={l('Header')} tip={l('Header_TT')} bind:open={sections.connection}>
        {#if sections.connection}
          {#key object}
            <Connection stamp={details.stamp} info={details.connection} map={name} />
          {/key}
        {/if}
      </Section>
    {/if}
    {#if details.bases.length}
      <Section
        title={t('MAP_SmallBase_Header') + (sections.bases ? '' : ' (' + details.bases.length + ')')}
        tip={t('MAP_SmallBase_Header_TT')}
        bind:open={sections.bases}
      >
        {#if sections.bases}
          {#each details.bases as row (row.base + '/' + row.variation)}
            {const action = $derived(row.placed ? 'MAP_SmallBase_Reset' : 'MAP_SmallBase_Preview')}
            <div class="line">
              <span>
                {t('MAP_SmallBase_Entry', row.base, row.alias ? ' ' + row.alias : '', row.variation, row.patterns)}
              </span>
              <Button
                tip={t(action + '_TT', row.variation)}
                onclick={() => details && run(preview(details.stamp, row))}
              >
                {t(action)}
              </Button>
            </div>
          {/each}
        {/if}
      </Section>
    {/if}
  {/if}
  {#if references && jump}
    <Section
      title={t('MAP_Properties_Params_Header')}
      tip={t('MAP_Properties_Params_Header_TT')}
      bind:open={sections.params}
    >
      {#if sections.params}
        <div class="line">
          <IconButton
            icon="Binoculars"
            label={t('MAP_Properties_GearMenu_Frame')}
            tip={t('MAP_Properties_GearMenu_Frame_TT')}
            onclick={() => run(api.call('map/properties/frame', { view: view.view, object }))}
          />
          <Button plain onclick={() => jump && run(navigate('param/select/-1/' + jump.param + '/' + jump.row, api.id))}>
            {jump.param} · {jump.name}{jump.alias ? ' · ' + jump.alias : ''}
          </Button>
        </div>
      {/if}
    </Section>
  {/if}
{/if}

<style>
  .line {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }
  .line span {
    min-width: 0;
    flex: 1;
    overflow-wrap: anywhere;
  }
</style>
