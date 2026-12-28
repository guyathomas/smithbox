<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Combo, EmptyState, ErrorPanel, Section, t } from '$lib/kit'
  import { useMaps } from '../../map/ui/shared.svelte'
  import Options from './Options.svelte'

  const { api } = useMaps()
  const projects = resource(() => api.call('map/port/projects'), { outdated: () => false })
  const pairs = $derived(projects.value?.pairs ?? [])
  let selected = $state('')
  let guid = $state('')
  let busy = $state(false)
  let revision = $state(0)
  const pair = $derived(pairs.find((p) => p.id === selected) ?? pairs[0])
  const available = $derived(projects.value?.projects.filter((p) => p.pair === pair?.id) ?? [])
  const source = $derived(available.find((p) => p.guid === guid))
  const game = $derived(pair ? t('MAP_Port_Source_Game_' + pair.id) : '')
  function refresh() {
    if (busy) return
    revision++
    projects.refresh()
  }
</script>

{#if projects.error}
  <ErrorPanel error={projects.error} onretry={refresh} />
{:else if projects.value && pair}
  <p>{t('MAP_Port_Description' + pair.suffix, projects.value.name)}</p>
  <Section title={t('MAP_Port_Source_Header')} tip={t('MAP_Port_Source_Header_TT', game)}>
    {#if pairs.length > 1}
      <div class="pick">
        {t('MAP_Port_Source_Game')}
        <Combo
          label={t('MAP_Port_Source_Game')}
          tip={t('MAP_Port_Source_Game_TT')}
          disabled={busy || projects.loading}
          options={pairs.map((p) => ({ value: p.id, label: t('MAP_Port_Source_Game_' + p.id) }))}
          value={pair.id}
          onselect={(v) => {
            selected = v
            guid = ''
          }}
        />
      </div>
    {/if}
    {#if available.length}
      <div class="projects">
        {#each available as item (item.guid)}
          <Button
            disabled={busy || projects.loading}
            primary={item.guid === source?.guid}
            aria-pressed={item.guid === source?.guid}
            onclick={() => (guid = item.guid)}
            tip={t('PORT_Col_Game_Folder') + '\n' + item.data}
          >
            <span><strong>{item.name}</strong><small>{item.path}</small></span>
          </Button>
        {/each}
      </div>
      {#if source}<p class="data">{t('PORT_Col_Game_Folder')} · {source.data}</p>{/if}
    {:else}
      <EmptyState title={t('PORT_No_Projects_Of_Type', game)} />
    {/if}
    <Button disabled={busy || projects.loading} tip={t('PORT_Refresh_Projects_TT')} onclick={refresh}>
      {t('PORT_Refresh_Projects')}
    </Button>
  </Section>
  {#if source && !projects.loading}
    {#key source.guid + '/' + revision}
      <Options {pair} source={source.guid} path={projects.value.path} bind:busy />
    {/key}
  {/if}
{/if}

<style>
  p {
    margin: 0.35rem 0;
    overflow-wrap: anywhere;
  }
  .pick,
  .projects {
    display: grid;
    gap: 0.25rem;
  }
  .projects {
    margin: 0.5rem 0;
    overflow: auto;
    max-height: 15rem;
  }
  .projects span {
    display: grid;
    min-width: 0;
    text-align: start;
    width: 100%;
  }
  small {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .data {
    color: var(--kit-muted);
  }
</style>
