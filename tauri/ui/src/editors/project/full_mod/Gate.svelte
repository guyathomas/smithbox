<script lang="ts">
  import { ProjectScope } from '$lib/api'
  import { EmptyState, ErrorPanel, t } from '$lib/kit'
  import { shell } from '$lib/shell'
  import Merge from './Merge.svelte'

  const state = $derived(shell.stateOf('param'))
  const loading = $derived(shell.projects.find(({ configuration }) => configuration.guid === shell.loading))
</script>

{#if shell.selected === null && loading}
  <EmptyState title={t('PROJECT_Tab_Loading_Title', loading.configuration.name)} />
{:else if shell.selected === null}
  <EmptyState title={t('PROJECT_Tools_No_Selected_Project')} />
{:else if state?.kind === 'Loaded'}
  {#key shell.selected}
    <ProjectScope project={shell.selected}><Merge /></ProjectScope>
  {/key}
{:else if state?.kind === 'Failed'}
  <ErrorPanel error={state.error} title={t('PROJECT_Tab_No_Data_Title')} />
{:else if !shell.editorStates.has(shell.selected)}
  <EmptyState title={t('PROJECT_Tab_Loading_Title', shell.project?.name ?? '')} />
{:else if !state}
  <EmptyState title={t('PROJECT_Tools_Project_Merge_Requires_Param_Editor')} />
{:else}
  <EmptyState title={t('PROJECT_Tab_Loading_Title', shell.project?.name ?? '')} />
{/if}
