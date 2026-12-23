<!-- Makes the upgrade data for a version of the game that the program has none for yet. -->
<script lang="ts">
  import { platform, resource, useProject } from '$lib/api'
  import { Button, ErrorPanel, Progress, t, tooltip } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { GeneratedDiff, RegulationSource } from '../../../bindings/ed-param/upgrader'
  import Source from './Source.svelte'
  import { workOf } from './work.svelte'

  interface Props {
    gameVersion: string
    /** The upgrade needs what this makes, so it opens. */
    isMissing: boolean
  }

  let { gameVersion, isMissing }: Props = $props()

  const api = useProject()

  let open = $state(false)
  $effect(() => {
    if (isMissing) open = true
  })

  const kept = resource(() => api.startTask('param/upgrade/snapshots').done, { outdated: () => false })
  const options = $derived([
    { value: 'Game', label: t('PARAM_Upgrader_Generator_Source_Game', gameVersion) },
    ...(kept.value ?? []).map(({ version, text }) => ({
      value: version,
      label: t('PARAM_Upgrader_Generator_Source_Snapshot', text),
    })),
    { value: 'File', label: t('PARAM_Upgrader_Generator_Source_File') },
  ])

  /** `Game`, `File`, or the version of a copy that was kept. The copy of the game as it is now is no older one. */
  let olderChoice = $derived(kept.value?.findLast(({ text }) => text !== gameVersion)?.version ?? 'File')
  let newerChoice = $state('Game')
  let olderFile = $state('')
  let newerFile = $state('')
  const older = $derived(sourceOf(olderChoice, olderFile))
  const newer = $derived(sourceOf(newerChoice, newerFile))

  function sourceOf(choice: string, path: string): RegulationSource | undefined {
    if (choice === 'Game') return { kind: 'Game' }
    if (choice === 'File') return path ? { kind: 'File', path } : undefined
    return { kind: 'Snapshot', version: choice }
  }

  const making = workOf(api, 'param/upgrade/generate')
  let made = $state.raw<GeneratedDiff>()

  async function generate() {
    if (!older || !newer) return
    made = undefined
    made = await making.follow(api.startTask('param/upgrade/generate', { older, newer }))
  }

  async function openFolder() {
    try {
      await platform.openFolder(await api.startTask('param/upgrade/folder').done)
    } catch (error) {
      report(error)
    }
  }
</script>

<details bind:open>
  <summary>{t('PARAM_Upgrader_Generator_Header')}</summary>
  <div class="generator">
    <p class="hint">{t('PARAM_Upgrader_Generator_Hint')}</p>
    {#if kept.error}<ErrorPanel error={kept.error} onretry={kept.refresh} compact />{/if}
    <Source label={t('PARAM_Upgrader_Generator_Older')} {options} bind:choice={olderChoice} bind:file={olderFile} />
    <Source label={t('PARAM_Upgrader_Generator_Newer')} {options} bind:choice={newerChoice} bind:file={newerFile} />
    <div class="buttons">
      <Button
        icon="Cogs"
        disabled={making.runs || (older && newer ? false : t('PARAM_Upgrader_Generator_Error_No_Source'))}
        tip={t('PARAM_Upgrader_Generator_Generate_TT')}
        onclick={() => void generate()}
      >
        {t('PARAM_Upgrader_Generator_Generate')}
      </Button>
      <Button icon="FolderOpen" tip={t('PARAM_Upgrader_Generator_Open_Folder_TT')} onclick={() => void openFolder()}>
        {t('PARAM_Upgrader_Generator_Open_Folder')}
      </Button>
    </div>
    {#if making.runs}
      <Progress
        value={making.progress}
        label={t('PARAM_Upgrader_Generator_Status_Working')}
        oncancel={() => making.cancel()}
      />
    {:else if making.error}
      <ErrorPanel error={making.error} />
    {:else if made}
      <p class="kit-selectable made" role="status">{made.text}</p>
      {#if made.notes.length}
        <details>
          <summary>{t('PARAM_Upgrader_Generator_Notes', made.notes.length)}</summary>
          <ul class="kit-selectable">
            {#each made.notes as note, index (index)}<li>{note}</li>{/each}
          </ul>
        </details>
      {/if}
    {/if}
  </div>
</details>

<style>
  summary {
    width: fit-content;
  }

  .generator {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0.4rem 0 0 1rem;
  }

  p {
    margin: 0;
  }

  .hint {
    color: var(--kit-muted);
  }

  .made,
  li {
    overflow-wrap: anywhere;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  ul {
    max-height: 20rem;
    margin: 0.3rem 0 0;
    padding: 0;
    overflow: auto;
    list-style: none;
  }
</style>
