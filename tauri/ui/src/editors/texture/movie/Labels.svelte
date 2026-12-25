<!-- The labels of a timeline, by which the game plays it. -->
<script lang="ts">
  import { Section, t, TextField } from '$lib/kit'
  import type { MovieLabel } from '../../../bindings/ed-texture/movies'
  import Field from './Field.svelte'
  import type { Movie } from './shared.svelte'

  let { movie, labels }: { movie: Movie; labels: readonly MovieLabel[] } = $props()

  let isOpen = $state(false)
  const rename = (value: string, { tag, name }: MovieLabel) =>
    value && value !== name ? movie.edit({ path: [] }, { kind: 'Label', tag, value }) : undefined
</script>

{#if labels.length}
  <Section title={t('TEXVIEW_Movie_Section_Labels', labels.length)} bind:open={isOpen}>
    {#if isOpen}
      <div class="fields">
        {#each labels as label (label.tag)}
          {const name = $derived(t('TEXVIEW_Movie_Label_Frame', label.frame))}
          <Field label={name} tip={t('TEXVIEW_Movie_Label_TT')}>
            {#if movie.look.allowRename}
              <TextField value={label.name} target={label} label={name} oncommit={rename} />
            {:else}{label.name}{/if}
          </Field>
        {/each}
      </div>
    {/if}
  </Section>
{/if}

<style>
  .fields {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem 0.6rem;
  }
</style>
