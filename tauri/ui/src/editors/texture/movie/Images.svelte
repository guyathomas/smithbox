<!-- The images that a movie uses, where each one is, and how the selected one looks. -->
<script lang="ts">
  import { ErrorPanel, IconButton, Menu, Rows, t, Toolbar, tooltip } from '$lib/kit'
  import { action } from '../ui/menus'
  import { useFound } from './found.svelte'
  import MovieAnswer from './MovieAnswer.svelte'
  import Preview from './Preview.svelte'
  import { reloadImages, useMovie } from './shared.svelte'

  const movie = useMovie()
  const title = $derived(t('TEXVIEW_Movie_Images_Header'))
  const images = $derived(movie.scene?.images ?? [])
  const found = useFound(() => [...new Set(images.map(({ file }) => file))])
  let chosen = $state<string>()
  const shown = $derived(images.find(({ file }) => file === chosen))

  const reload = () => reloadImages(movie)
  const sourceOf = (file: string) => {
    const info = found.get(file)
    if (info === undefined) return t('TEXVIEW_Movie_Image_Loading')
    return info ? info.source : t('TEXVIEW_Movie_Image_Missing_TT')
  }
</script>

{#snippet row(index: number)}
  {const image = $derived(images[index]!)}
  {const info = $derived(found.get(image.file))}
  <button
    type="button"
    class={{ missing: info === null, selected: chosen === image.file }}
    aria-pressed={chosen === image.file}
    onclick={() => (chosen = chosen === image.file ? undefined : image.file)}
    {@attach tooltip(`${image.file}  ${image.width} x ${image.height}\n${sourceOf(image.file)}`)}
  >
    {image.file}
    {#if info === undefined}({t('TEXVIEW_Movie_Image_Loading')}){:else if info === null}({t(
        'TEXVIEW_Movie_Image_Missing',
      )}){/if}
  </button>
{/snippet}

<div class="page">
  <MovieAnswer {movie}>
    {#snippet children()}
      <Toolbar label={title}>
        <Menu
          icon="Cogs"
          label={t('TEXVIEW_List_Options', title)}
          items={() => [action('TEXVIEW_Movie_Images_Reload', reload)]}
        />
        <IconButton
          icon="Refresh"
          label={t('TEXVIEW_Movie_Images_Reload')}
          tip={t('TEXVIEW_Movie_Images_Reload_TT')}
          onclick={reload}
        />
        <span class="title" {@attach tooltip(t('TEXVIEW_Movie_Images_Header_TT'))}>{title} ({images.length})</span>
      </Toolbar>
      {#if found.error}<ErrorPanel error={found.error} compact />{/if}
      <div class="list"><Rows count={images.length} {row} role="group" aria-label={title} /></div>
      {#if shown}
        <div class="shown">
          <span>{shown.file} {shown.width} x {shown.height}</span>
          <span class="source">{sourceOf(shown.file)}</span>
          <Preview name={shown.file} size={shown} />
        </div>
      {/if}
    {/snippet}
  </MovieAnswer>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .title {
    align-self: center;
  }

  .list {
    display: grid;
    flex: 1;
    min-height: 0;
  }

  .shown {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    padding: 0.4rem;
    border-top: 1px solid var(--kit-line);
    overflow-wrap: anywhere;
  }

  .source {
    color: var(--kit-muted);
  }

  button {
    overflow: hidden;
    width: 100%;
    padding: 0 0.4rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }

  button:hover {
    background: var(--ImGui_Selection_Hover);
  }

  button.selected {
    background: var(--ImGui_Selection);
  }

  .missing {
    color: var(--ImGui_Invalid_Text_Color);
  }
</style>
