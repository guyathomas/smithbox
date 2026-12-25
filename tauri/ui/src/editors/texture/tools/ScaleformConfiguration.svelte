<!-- Images that the stage shows in place of others (`ScaleformConfigurationTool.cs`), such as those that the game puts in itself. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, Icon, Rows, Section, t, TextField, tooltip } from '$lib/kit'
  import type { MovieSubstitute } from '../../../bindings/ed-texture/movies'
  import { useFound } from '../movie/found.svelte'
  import Preview from '../movie/Preview.svelte'
  import { useImagesVersion, useMovie } from '../movie/shared.svelte'
  import { isOf, run } from '../ui/shared.svelte'

  const movie = useMovie()
  const { api, view } = movie
  const version = useImagesVersion()
  let placeholder = $state('')
  let substitute = $state('')
  const wanted = $derived(substitute.trim())

  const config = resource(() => api.call('texture/movie/substitutes'), {
    outdated: (event) => isOf(event, api.id, view.view),
  })
  const names = resource(
    async () => (version() === undefined ? [] : await api.startTask('texture/movie/images/names').done),
    { outdated: () => false },
  )
  const matches = $derived.by(() => {
    const text = wanted.toLowerCase()
    if (text.length < 2) return []
    const found = (names.value ?? []).filter((name) => name.toLowerCase().includes(text))
    return found.length === 1 && found[0]!.toLowerCase() === text ? [] : found
  })
  const typed = useFound(() => (wanted ? [wanted] : []), true)
  const info = $derived(wanted ? typed.get(wanted) : undefined)

  const entries = $derived(config.value?.entries ?? [])
  const known = useFound(() => [...new Set(entries.map(({ substitute }) => substitute).filter(Boolean))], true)
  let shown = $state<string>()
  let hasMissing = $state(false)

  /** Without the extensions of images, as Rust looks for them. */
  const stemOf = (name: string) => {
    const file = name.slice(Math.max(name.lastIndexOf('/'), name.lastIndexOf('\\')) + 1)
    return file.replace(/(?<=.)(\.(tga|tiff?|png|dds|psd|bmp|jpg))+$/i, '')
  }
  const files = $derived([...new Set((movie.scene?.images ?? []).map(({ file }) => file))])
  const inMovie = useFound(() => files)
  const missing = $derived(
    files.filter((file) => {
      const found = inMovie.get(file)
      return found === null || found?.substitute
    }),
  )
  const movieName = $derived(movie.state.value?.path?.split('/').pop()?.split('.')[0] ?? '')

  const clear = () => void (placeholder = substitute = '')
  async function set() {
    await api.call('texture/movie/substitutes/set', { placeholder, substitute })
    clear()
  }
  const change = (entry: MovieSubstitute) => void ({ placeholder, substitute } = entry)
  const remove = ({ placeholder }: MovieSubstitute) =>
    run(api.call('texture/movie/substitutes/remove', { placeholder }))
</script>

{#snippet match(index: number)}
  <button type="button" onclick={() => (substitute = matches[index]!)}>{matches[index]}</button>
{/snippet}

<div class="page">
  <p>{t('TEXVIEW_ScaleformConfig_Hint')}</p>
  <!-- Set needs what was typed before a field is left -->
  <div
    class="fields"
    oninput={(event) => {
      const { name, value } = event.target as HTMLInputElement
      if (name === 'placeholder') placeholder = value
      else substitute = value
    }}
  >
    <span {@attach tooltip(t('TEXVIEW_ScaleformConfig_Placeholder_TT'))}>
      {t('TEXVIEW_ScaleformConfig_Placeholder')}
    </span>
    <TextField
      name="placeholder"
      value={placeholder}
      maxlength={255}
      label={t('TEXVIEW_ScaleformConfig_Placeholder')}
      oncommit={(text) => void (placeholder = text)}
    />
    <span {@attach tooltip(t('TEXVIEW_ScaleformConfig_Substitute_TT'))}>{t('TEXVIEW_ScaleformConfig_Substitute')}</span>
    <TextField
      name="substitute"
      value={substitute}
      maxlength={255}
      label={t('TEXVIEW_ScaleformConfig_Substitute')}
      oncommit={(text) => void (substitute = text)}
    />
  </div>
  {#if matches.length}
    <div class="matches" style:height="calc({Math.min(matches.length, 8)} * var(--kit-row) + 2px)">
      <Rows count={matches.length} row={match} role="group" aria-label={t('TEXVIEW_ScaleformConfig_Matches')} />
    </div>
  {/if}
  {#if info}
    <p class="muted">{t('TEXVIEW_ScaleformConfig_Substitute_Found', info.source)}</p>
    <Preview name={wanted} />
  {:else if info === null}
    <p class="warning">{t('TEXVIEW_ScaleformConfig_Substitute_Not_Found')}</p>
  {:else if wanted}
    <p class="muted">{t('TEXVIEW_Movie_Image_Loading')}</p>
  {/if}
  <div class="buttons">
    <Button primary disabled={!placeholder.trim() || !wanted} tip={t('TEXVIEW_ScaleformConfig_Set_TT')} onclick={set}>
      {t('TEXVIEW_ScaleformConfig_Set')}
    </Button>
    <Button onclick={clear}>{t('TEXVIEW_ScaleformConfig_Clear')}</Button>
  </div>

  {#if movie.scene && movie.state.value?.movies}
    <Section title={t('TEXVIEW_ScaleformConfig_Open_Movie', movieName, missing.length)} bind:open={hasMissing}>
      {#if hasMissing}
        {#each missing as file (file)}
          {const instead = $derived(inMovie.get(file))}
          <button
            type="button"
            class="pick"
            onclick={() => (placeholder = stemOf(file))}
            {@attach tooltip(instead?.source ?? t('TEXVIEW_ScaleformConfig_Pick_Placeholder_TT'))}
          >
            {stemOf(file)}{#if instead}&nbsp;<Icon name="ArrowRight" />{/if}
          </button>
        {:else}
          <p class="muted">{t('TEXVIEW_ScaleformConfig_Open_Movie_None')}</p>
        {/each}{/if}
    </Section>
  {:else}
    <p>{t('TEXVIEW_ScaleformConfig_No_Movie')}</p>
  {/if}

  <Section title={t('TEXVIEW_ScaleformConfig_Entries', entries.length)}>
    {#if config.error}<ErrorPanel error={config.error} onretry={config.refresh} compact />{/if}
    {#if entries.length}
      <table>
        <thead>
          <tr>
            <th>{t('TEXVIEW_ScaleformConfig_Placeholder')}</th>
            <th>{t('TEXVIEW_ScaleformConfig_Substitute')}</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          {#each entries as entry (entry.placeholder)}
            {const found = $derived(known.get(entry.substitute))}
            <tr>
              <td>{entry.placeholder}</td>
              <td>
                <button
                  type="button"
                  class={['pick', { warning: found === null }]}
                  aria-expanded={shown === entry.placeholder}
                  onclick={() => (shown = shown === entry.placeholder ? undefined : entry.placeholder)}
                  {@attach tooltip(
                    found?.source ?? t(found === null ? 'TEXVIEW_Movie_Image_Missing' : 'TEXVIEW_Movie_Image_Loading'),
                  )}
                >
                  {entry.substitute}
                </button>
                {#if shown === entry.placeholder && found}<Preview name={entry.substitute} />{/if}
              </td>
              <td class="buttons">
                <Button onclick={() => change(entry)}>{t('TEXVIEW_ScaleformConfig_Edit')}</Button>
                <Button onclick={() => remove(entry)}>{t('TEXVIEW_ScaleformConfig_Remove')}</Button>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else}
      <p class="muted">{t('TEXVIEW_ScaleformConfig_Entries_None')}</p>
    {/if}
  </Section>
  <p class="muted">{config.value?.path}</p>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0.4rem;
  }

  .fields {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem 0.6rem;
  }

  .matches {
    display: grid;
    border: 1px solid var(--kit-line);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .matches button,
  .pick {
    overflow: hidden;
    width: 100%;
    padding: 0.1rem 0.3rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    text-overflow: ellipsis;
    cursor: pointer;
  }

  .matches button:hover,
  .pick:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .pick {
    overflow-wrap: anywhere;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
    white-space: pre-line;
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning,
  .pick.warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  table {
    width: 100%;
    border-collapse: collapse;
  }

  th,
  td {
    padding: 0.2rem;
    text-align: left;
    overflow-wrap: anywhere;
  }
</style>
