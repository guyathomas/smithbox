<!-- The containers of textures, or the movies. -->
<script lang="ts">
  import Textures from '../../ui/FileList.svelte'
  import ModeSelect from '../ModeSelect.svelte'
  import Movies from '../MovieList.svelte'
  import { useMovieState } from '../shared.svelte'

  const state = useMovieState()
</script>

{#if state.value || state.error}
  <div class="page">
    <ModeSelect movies={state.value?.movies ?? false} />
    <div class="list">
      {#if state.value?.movies}<Movies />{:else}<Textures />{/if}
    </div>
  </div>
{/if}

<style>
  .page,
  .list {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .list {
    flex: 1;
  }
</style>
