<!-- What the view edits: textures or movies. Not there for a game without movies. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Select, t } from '$lib/kit'
  import { useView } from '$lib/shell'

  let { movies }: { movies: boolean } = $props()

  const api = useProject()
  const view = useView()
  // Which files there are is known when the project is open
  const hasMovies = resource(() => api.call('texture/movies/any'), { outdated: () => false })
</script>

{#if hasMovies.value}
  <div class="mode">
    <Select
      value={movies ? 'GFX' : 'Texture'}
      label={t('TEXVIEW_Mode')}
      tip={t('TEXVIEW_Mode_TT')}
      options={['Texture', 'GFX'].map((mode) => ({ value: mode, label: t(`TEXVIEW_Mode_${mode}`) }))}
      onselect={(mode) => api.call('texture/movie/mode', { view: view.view, movies: mode === 'GFX' })}
    />
  </div>
{/if}

<style>
  .mode {
    padding: 0.3rem 0.3rem 0;
  }
</style>
