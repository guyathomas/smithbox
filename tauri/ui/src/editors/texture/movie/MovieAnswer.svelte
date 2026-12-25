<!-- What a panel shows until its movie is there, or why it isn't. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { EmptyState, ErrorPanel, Progress, t } from '$lib/kit'
  import type { Scene } from './scene'
  import type { Movie } from './shared.svelte'

  let { movie, children }: { movie: Movie; children: Snippet<[Scene]> } = $props()

  const { api, view, shared, state: answer } = $derived(movie)
  const reading = $derived(shared.readingMovieOf(view.view))
  const read = () => void reading.run((options) => api.startTask('texture/movie/read', { view: view.view }, options))
</script>

{#if movie.scene}
  {@render children(movie.scene)}
{:else if answer.error && !answer.value}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if answer.value && answer.value.path === null}
  <EmptyState title={t('TEXVIEW_Movie_None_Open')} />
{:else if movie.answer.error}
  <ErrorPanel error={movie.answer.error} onretry={movie.answer.refresh} />
{:else if reading.running}
  <div class="reading">
    <Progress value={reading.info?.progress ?? null} label={t('TEXVIEW_Container_Reading')} />
  </div>
{:else if reading.error}
  <ErrorPanel error={reading.error} onretry={read} />
{/if}

<style>
  .reading {
    padding: 0.4rem;
  }
</style>
