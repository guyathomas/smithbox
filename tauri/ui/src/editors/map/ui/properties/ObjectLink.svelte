<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, IconButton, t } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import { run, sharedOf, useSettings } from '../shared.svelte'
  import { objectTitle, type ObjectLink } from './reference'

  let { data }: PartProps = $props()
  const api = useProject()
  const settings = useSettings()
  const shared = sharedOf(api.id)
  const link = $derived(data as ObjectLink)
  const title = $derived(link.label ?? objectTitle(link.info, settings))
</script>

<div>
  {#if !link.label}
    <IconButton
      icon="Binoculars"
      label={t('MAP_Properties_GearMenu_Frame') + ' ' + link.info.name}
      tip={t('MAP_Properties_GearMenu_Frame_TT')}
      onclick={() => run(api.call('map/properties/frame', { view: link.view, object: link.info.id }))}
    />
  {/if}
  <Button
    plain
    tip={link.info.typeName + ' · ' + title}
    onclick={() => run(shared.select(api, link.view, link.info.id))}
  >
    {title}
  </Button>
</div>

<style>
  div {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    min-width: 0;
    max-width: 100%;
  }
</style>
