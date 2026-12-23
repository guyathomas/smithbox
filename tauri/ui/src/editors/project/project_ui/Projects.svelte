<!-- The list of projects on the left; on the right what fits: how to begin, the form for a new project, or the chosen one. -->
<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import { callApp, startAppTask } from '$lib/api'
  import { Button, EmptyState, ErrorPanel, Splitter, t } from '$lib/kit'
  import { defineDrafts, report, shell } from '$lib/shell'
  import Create from './Create.svelte'
  import Overview from './Overview.svelte'
  import { editor, guidOf } from './projects.svelte'
  import Sidebar from './Sidebar.svelte'
  import { steadyClicks } from './steady'
  import Welcome from './Welcome.svelte'

  defineDrafts(() => editor.unsaved())

  /** The one that is opened at the start, if it isn't open. */
  const last = $derived(shell.projects.find((project) => project.autoLoad && project.open === null))

  onMount(() => {
    startAppTask('project/games').done.then((games) => (editor.games = games), report)
    void showFailedStart().catch(report)
  })

  // The project whose editors are shown, unless a form is being filled in
  const shown = $derived(shell.project?.guid)
  $effect(() => {
    if (shown !== undefined && !untrack(() => editor.creating)) editor.select(shown)
  })

  /** It should be open by now. Its page says what is wrong and how to correct it. */
  async function showFailedStart() {
    const { Project_Enable_Auto_Load: autoLoad } = await callApp('settings/get', { keys: ['Project_Enable_Auto_Load'] })
    if (autoLoad && last && !shell.open.length && !editor.selected && !editor.creating) editor.select(guidOf(last))
  }
</script>

<Splitter size={0.24} min={13} label={t('PROJECT_List_Width')}>
  {#snippet first()}<Sidebar />{/snippet}
  {#snippet second()}
    <div class="detail" {@attach steadyClicks}>
      {#if editor.failure}
        <ErrorPanel error={editor.failure.error} title={editor.failure.title} />
      {/if}
      {#if editor.creating}
        <Create />
      {:else if editor.project}
        {#key editor.selected}<Overview project={editor.project} />{/key}
      {:else if !shell.projects.length}
        <Welcome />
      {:else}
        <EmptyState title={t('PROJECT_Open_Title')} text={t('PROJECT_Open_Body')}>
          {#if last}
            {const guid = $derived(guidOf(last))}
            <Button
              primary
              icon="Play"
              tip={t('PROJECT_Open_Load_Last_TT')}
              disabled={shell.loading !== null}
              onclick={() => {
                editor.select(guid)
                void editor.loadOrSwitch(guid)
              }}
            >
              {t('PROJECT_Open_Load_Last', last.configuration.name)}
            </Button>
          {/if}
          <Button icon="Plus" tip={t('PROJECT_Sidebar_New_Project_TT')} onclick={() => editor.showCreate()}>
            {t('PROJECT_Sidebar_New_Project')}
          </Button>
        </EmptyState>
      {/if}
    </div>
  {/snippet}
</Splitter>

<style>
  .detail {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.8rem;
    min-height: 0;
    padding: 0.8rem;
    overflow: auto;
    background: var(--ImGui_ChildBg);
  }

  .detail > :global(*) {
    flex: none;
    width: 100%;
    max-width: 60rem;
  }
</style>
