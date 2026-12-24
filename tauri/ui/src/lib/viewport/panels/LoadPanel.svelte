<!-- What is being loaded, along the bottom of a viewport. It takes its height from the picture. C#: ResourceLoadWindow. -->
<script lang="ts">
  import { callApp, resource } from '$lib/api'
  import { t } from '$lib/kit'
  import type { ViewportId } from '../../../bindings/sb-render/presenter'
  import type { Category, Progress } from '../../../bindings/sb-render/viewport_ui'
  import { changes } from './commands.svelte'

  interface Props {
    viewport: ViewportId
  }

  const { viewport }: Props = $props()

  const answer = resource(() => callApp('viewport/loads', viewport), { outdated: changes(() => viewport, 'Loads') })
  const loads = $derived(answer.value)

  function title({ session, otherSessions }: Progress) {
    if (session === null) return t('REND_Load_Panel_Title_Resources')
    return otherSessions > 0
      ? t('REND_Load_Panel_Title_Multiple', session, otherSessions)
      : t('REND_Load_Panel_Title', session)
  }

  function part({ state, loaded, total }: Category): number {
    if (state === 'done') return 1
    return state === 'loading' && total > 0 ? Math.min(loaded / total, 1) : 0
  }

  function text({ state, loaded, total, isEstimate }: Category): string {
    if (state === 'waiting') return t('REND_Load_Panel_Waiting')
    return state === 'done' ? t('REND_Load_Panel_Done') : `${loaded} / ${isEstimate ? '~' : ''}${total}`
  }
</script>

{#if loads?.categories.length}
  <section aria-label={title(loads)}>
    <div class="title">
      <span>{title(loads)}</span>
      {#if loads.currentFile}<span class="file kit-cut">{loads.currentFile}</span>{/if}
    </div>
    <div class="categories">
      {#each loads.categories as category (category.name)}
        <div class="category">
          <span class={['kit-cut', { waiting: category.state === 'waiting' }]}>{category.name}</span>
          <div
            class="track"
            role="progressbar"
            aria-label={category.name}
            aria-valuemin="0"
            aria-valuemax="100"
            aria-valuenow={Math.round(part(category) * 100)}
            aria-valuetext={text(category)}
          >
            <div class="bar" style:width="{part(category) * 100}%"></div>
            <span>{text(category)}</span>
          </div>
        </div>
      {/each}
    </div>
  </section>
{/if}

<style>
  /* Not more than half of the viewport */
  section {
    flex: none;
    max-height: 50%;
    overflow: hidden;
    padding: 0.4rem 0.6rem;
    border-top: 1px solid var(--kit-line);
    container-type: inline-size;
  }

  .title {
    display: flex;
    gap: 0.6rem;
    white-space: nowrap;
  }

  .file {
    color: var(--kit-muted);
  }

  .categories {
    display: grid;
    gap: 0.25rem 1rem;
  }

  @container (min-width: 560px) {
    .categories {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }

  @container (min-width: 840px) {
    .categories {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }

  .category {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr);
    align-items: center;
    gap: 0.5rem;
  }

  .waiting {
    color: var(--kit-muted);
  }

  .track {
    position: relative;
    height: 1.3rem;
    overflow: hidden;
    background: var(--ImGui_Input_Background);
    text-align: center;
  }

  .bar {
    position: absolute;
    inset: 0 auto 0 0;
    background: var(--kit-accent);
  }

  .track span {
    position: relative;
    font-variant-numeric: tabular-nums;
  }
</style>
