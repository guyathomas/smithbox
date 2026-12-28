<script lang="ts">
  import { EmptyState, t } from '$lib/kit'
  import { shell } from '$lib/shell'
  import { editor } from '../project_ui/store.svelte'
  import Release from './Release.svelte'

  // Highlighting a row does not switch the active editing session.
  const row = $derived(
    editor.selected !== undefined
      ? editor.project
      : shell.projects.find((project) => project.open !== null && project.open === shell.selected),
  )
  const source = $derived.by(() => {
    if (!row || editor.creating) return
    const { guid, name, projectPath } = row.configuration
    return { guid, name, projectPath, open: row.open }
  })
</script>

{#if !source}
  <EmptyState title={t('PROJECT_Release_Select_Project')} />
{:else if source.guid === shell.loading || row?.state === 'Loading'}
  <EmptyState title={t('PROJECT_Tab_Loading_Title', source.name)} />
{:else}
  {#key JSON.stringify(source)}
    <Release project={source} />
  {/key}
{/if}
