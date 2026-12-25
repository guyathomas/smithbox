<!-- What else in the source has to do with what is selected. That takes reading all of it, so only once this is opened. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { resource } from '$lib/api'
  import { ErrorPanel, Icon, Rows, t, tooltip } from '$lib/kit'
  import type { PropertyLink, PropertyLinks } from '../../../bindings/ed-tae/ui'
  import { panelOutdated, run, type TimeActs } from './shared.svelte'

  interface Props {
    timeActs: TimeActs
    title: string
    tip: string
    /** Asked again when what it reads changes. */
    links: () => Promise<PropertyLinks>
    /** The source. */
    docs: number[]
    /** Above the list. */
    options?: Snippet
  }

  let { timeActs, title, tip, links, docs, options }: Props = $props()

  const { api, view } = $derived(timeActs)
  let open = $state(false)
  const answer = resource(async () => (open ? { ...(await links()), docs } : undefined), {
    outdated: (event, value) => !!value && panelOutdated(api.id, () => view.view)(event, value),
  })
  const found = $derived(open ? answer.value : undefined)

  async function go({ animation, event }: PropertyLink) {
    await api.call('tae/view/select-animation', { view: view.view, animation })
    if (event !== null) await api.call('tae/view/select-events', { view: view.view, events: [event], mode: 'Replace' })
  }
</script>

{#snippet row(index: number)}
  {const link = $derived(found?.links[index])}
  {#if link}
    <button
      type="button"
      class="kit-cut"
      onclick={() => run(go(link))}
      {@attach tooltip(t('TAE_PropertiesWindow_Link_TT', link.timeActName))}
    >
      {link.label}
    </button>
  {/if}
{/snippet}

<section>
  <button
    type="button"
    class="title"
    aria-expanded={open}
    onclick={() => (open = !open)}
    {@attach tooltip({ text: tip, wide: true })}
  >
    <Icon name={open ? 'CaretDown' : 'CaretRight'} />
    {title}
  </button>
  {#if open}
    {@render options?.()}
    {#if answer.error}
      <ErrorPanel error={answer.error} onretry={answer.refresh} />
    {:else}
      <p>{found?.text ?? t('KIT_Loading')}</p>
      {#if found?.links.length}
        <div class="links" style:height="calc({Math.min(found.links.length, 12)} * var(--kit-row))">
          <Rows count={found.links.length} {row} aria-label={title} role="group" />
        </div>
      {/if}
    {/if}
  {/if}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    padding: 0.2rem 0.3rem;
    border-top: 1px solid var(--kit-line);
  }

  button {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
  }

  .title {
    font-weight: 600;
    line-height: var(--kit-control);
  }

  .links {
    display: grid;
  }

  .links button {
    /* Two spaces are between its parts */
    white-space: pre;
    width: 100%;
    color: var(--ImGui_IsRef_Text);
  }

  .links button:hover {
    text-decoration: underline;
  }

  p {
    margin: 0;
  }
</style>
