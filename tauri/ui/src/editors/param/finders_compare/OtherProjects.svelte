<!-- Param Comparison: the other projects of this game whose params are loaded, and those that can be. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, ErrorPanel, Progress, t, tooltip } from '$lib/kit'
  import { report } from '$lib/shell'
  import NameOptions from './NameOptions.svelte'
  import Section from './Section.svelte'
  import { keptOf, loadOther, othersOf } from './state.svelte'

  const api = useProject()
  const kept = keptOf(api)
  const others = othersOf(api)
  const projects = $derived(others.value)

  const unload = (name: string | null) => void api.call('param/compare/unload', { name }).catch(report)
</script>

{#if others.error && !projects}
  <ErrorPanel error={others.error} onretry={others.refresh} />
{:else if projects}
  <div class="page">
    <Section title={t('PARAM_Comparison_Header_Loaded_Projects')} tip={t('PARAM_Comparison_Header_Loaded_Projects_TT')}>
      <ul aria-label={t('PARAM_Comparison_Header_Loaded_Projects')}>
        {#each projects.loaded as project (project.name)}
          <li>
            <span class="name">
              <span class="kit-cut">{project.name}</span>
              <span class="kit-cut about">
                {project.version === null ? '' : t('PARAM_Compare_Version', project.version)}
              </span>
            </span>
            <Button onclick={() => unload(project.name)} tip={t('PARAM_Compare_Unload_TT')}>
              {t('PARAM_Comparison_Project_Context_Unload')}
            </Button>
          </li>
        {:else}
          <li class="none">{t('PARAM_Compare_None_Loaded')}</li>
        {/each}
      </ul>
    </Section>
    <Section
      title={t('PARAM_Comparison_Header_Available_Projects')}
      tip={t('PARAM_Comparison_Header_Available_Projects_TT')}
    >
      <ul aria-label={t('PARAM_Comparison_Header_Available_Projects')}>
        {#each projects.available as project (project.guid)}
          <li>
            <span class="name" {@attach tooltip(project.path)}>
              <span class="kit-cut">{project.name}</span>
              <span class="kit-cut about">{project.path}</span>
            </span>
            <Button
              disabled={kept.loading.get(project.guid)?.running}
              onclick={() => void loadOther(api, project.guid)}
              tip={t(project.loaded ? 'PARAM_Compare_Load_Again_TT' : 'PARAM_Compare_Load_TT')}
            >
              {t(project.loaded ? 'PARAM_Compare_Load_Again' : 'PARAM_Compare_Load')}
            </Button>
          </li>
        {:else}
          <li class="none">{t('PARAM_Compare_None_Available')}</li>
        {/each}
      </ul>
      {#each kept.loading as [guid, job] (guid)}
        {#if job.running}
          <Progress
            value={job.info?.progress ?? null}
            label={job.info?.title || t('KIT_Loading')}
            message={job.info?.message}
            oncancel={() => job.cancel()}
          />
        {/if}
        {#if job.error}<ErrorPanel error={job.error} compact />{/if}
      {/each}
    </Section>
    <Section title={t('PARAM_Comparison_Header_Options')}><NameOptions /></Section>
    <Section title={t('PARAM_Comparison_Header_Actions')}>
      <Button
        disabled={!projects.loaded.length}
        onclick={() => unload(null)}
        tip={t('PARAM_Comparison_Action_Clear_All_TT')}
      >
        {t('PARAM_Comparison_Action_Clear_All')}
      </Button>
    </Section>
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.2rem 0;
  }

  .name {
    display: grid;
    flex: 1;
    min-width: 0;
  }

  .about,
  .none {
    color: var(--kit-muted);
  }

  .about {
    font-size: var(--kit-small);
  }
</style>
