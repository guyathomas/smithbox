<!-- The page of the project that the editors show, or why there is none yet. -->
<script lang="ts">
  import { ProjectScope } from '$lib/api'
  import { Button, EmptyState, ErrorPanel, t } from '$lib/kit'
  import { openPanel, shell } from '$lib/shell'
  import type { Page } from '../../../bindings/ed-project/metadata_ui'
  import MetadataPage from './MetadataPage.svelte'
  import { keys } from './texts'

  let { page }: { page: Page } = $props()

  /** The one that is being opened, or read again. It is selected at the end of that. */
  const loading = $derived(shell.projects.find(({ configuration }) => configuration.guid === shell.loading))
  const own = $derived(shell.stateOf('project'))
  // The enums come with the params. Null: the project's Param Editor is off
  const state = $derived(page === 'Enums' && own?.kind === 'Loaded' ? shell.stateOf('param') : own)
</script>

{#if shell.selected === null && loading}
  <EmptyState title={t('PROJECT_Tab_Loading_Title', loading.configuration.name)} />
{:else if shell.selected === null}
  <EmptyState title={t('PROJECT_Tab_Not_Loaded_Title')} text={t('PROJECT_Tab_Not_Loaded_Body', t(keys[page].need))} />
{:else if state?.kind === 'Loaded'}
  {#key shell.selected}
    <ProjectScope project={shell.selected}><MetadataPage {page} /></ProjectScope>
  {/key}
{:else if state?.kind === 'Failed'}
  <ErrorPanel error={state.error} title={t('PROJECT_Tab_No_Data_Title')} />
{:else if own?.kind === 'Loaded' && !state}
  <EmptyState title={t('PROJECT_Tab_Enums_No_Params_Title')} text={t('PROJECT_Tab_Enums_No_Params_Body')}>
    <Button
      tip={t('PROJECT_Tab_Enums_Enable_Params_TT')}
      onclick={() => openPanel('project/projects', { focus: true })}
    >
      {t('PROJECT_Tab_Enums_Enable_Params')}
    </Button>
  </EmptyState>
{:else}
  <EmptyState title={t('PROJECT_Tab_Loading_Title', shell.project?.name ?? '')} />
{/if}
