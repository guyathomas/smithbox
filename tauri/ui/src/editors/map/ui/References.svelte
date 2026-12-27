<!-- The objects that the selected one names, and those that name it (`PropInfo_References`, `PropInfo_ReferencedBy`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { ErrorPanel, Section, t } from '$lib/kit'
  import type { EntityInfo } from '../../../bindings/ed-map/entities'
  import Links from './Links.svelte'
  import { run, useMaps } from './shared.svelte'

  const { object }: { object: number } = $props()
  const { api, view, shared } = useMaps()
  const answer = resource(() => api.call('map/entities/references', { object }), {
    outdated: (event) => event.kind === 'doc-changed' && event.project === api.id,
  })
  const linkTo = ({ id, typeName, shownName, alias }: EntityInfo) => ({
    id,
    text: `${typeName} ${shownName}`,
    alias,
    go: () => run(shared.select(api, view.view, id)),
  })
  // An object that names it in several fields is there once
  const unique = (objects: EntityInfo[]) => [...new Map(objects.map((one) => [one.id, one])).values()]
  const to = $derived(unique(answer.value?.to ?? []).map(linkTo))
  const from = $derived(unique((answer.value?.from ?? []).flatMap(({ objects }) => objects)).map(linkTo))
  let open = $state({ to: true, from: true })
</script>

{#snippet list(key: 'References' | 'Referenced_By', links: ReturnType<typeof linkTo>[], isOpen: boolean)}
  {const title = $derived(t(`MAP_Properties_${key}_Header`))}
  <Section
    title={`${title} (${links.length})`}
    tip={t(`MAP_Properties_${key}_Header_TT`)}
    bind:open={() => isOpen, (is) => (open[key === 'References' ? 'to' : 'from'] = is)}
  >
    {#if isOpen}<Links {links} label={title} />{/if}
  </Section>
{/snippet}

{#if answer.error}
  <ErrorPanel error={answer.error} onretry={answer.refresh} compact />
{/if}
{#if to.length}{@render list('References', to, open.to)}{/if}
{#if from.length}{@render list('Referenced_By', from, open.from)}{/if}
