<!-- Above the parameters: the problems of the material and how it compares with the game's. Above the textures: the scan. -->
<script lang="ts">
  import { Button, Progress, t, tooltip } from '$lib/kit'
  import type { MaterialInfo } from '../../../bindings/ed-material/analysis'
  import type { PropertySection } from '../../../bindings/ed-material/edit'
  import Problem from './Problem.svelte'
  import { run, type Materials } from './shared.svelte'

  interface Props {
    materials: Materials
    info: MaterialInfo | undefined
    section: PropertySection
  }
  const { materials, info, section }: Props = $props()
  const { api, view } = $derived(materials)
  const scan = $derived(materials.shared.textureScan)

  const edit = (name: 'material/file/revert' | 'material/entries/restore') => () => {
    const file = materials.panel?.file
    if (file != null) run(api.call(name, { view: view.view, file }))
  }
</script>

{#if section === 'Textures'}
  {#if scan.running}
    <div class="about">
      <Progress
        value={scan.info?.progress ?? null}
        label={t('MAT_Texture_Scan')}
        message={scan.info?.message}
        oncancel={() => scan.cancel()}
      />
    </div>
  {:else if scan.error}
    <p class="about error" role="alert">{scan.error.message}</p>
  {/if}
{:else if info}
  <div class="about">
    {#each info.problems as problem, at (at)}
      <Problem
        severity={problem.severity}
        text={problem.text}
        onclick={problem.target ? () => run(materials.search(null, { text: problem.target, exact: false })) : undefined}
      />
    {/each}
    {#if info.vanilla === 'Unchanged'}
      <p class="muted">{t('MAT_Vanilla_Same')}</p>
    {:else if info.vanilla === 'Added'}
      <p class="added" {@attach tooltip(t('MAT_Vanilla_Added_TT'))}>{t('MAT_Vanilla_Added')}</p>
    {:else if info.vanilla === 'Modified'}
      <p>
        <span class="modified">{t('MAT_Vanilla_Modified')}</span>
        <Button tip={t('MAT_Vanilla_Revert_Material_TT')} onclick={edit('material/file/revert')}>
          {t('MAT_Vanilla_Revert_Material')}
        </Button>
      </p>
      {#if info.removed.length}
        <p>
          <span {@attach tooltip(info.removed.join('\n'))}>{t('MAT_Vanilla_Removed', info.removed.length)}</span>
          <Button tip={t('MAT_Vanilla_Restore_TT')} onclick={edit('material/entries/restore')}>
            {t('MAT_Vanilla_Restore')}
          </Button>
        </p>
      {/if}
    {/if}
  </div>
{/if}

<style>
  .about {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    max-height: 40%;
    padding: 0.1rem 0.5rem 0.4rem;
    overflow-y: auto;
  }

  p {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.2rem 0.6rem;
    margin: 0;
  }

  .muted {
    color: var(--kit-muted);
  }

  .added {
    color: var(--ImGui_Vanilla_Added_Text);
  }

  .modified {
    color: var(--ImGui_Vanilla_Modified_Text);
  }

  .error {
    color: var(--ImGui_Invalid_Text_Color);
  }
</style>
