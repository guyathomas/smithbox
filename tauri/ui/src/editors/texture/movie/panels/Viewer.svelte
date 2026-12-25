<script lang="ts">
  import Textures from '../../ui/Viewer.svelte'
  import Movies from '../Stage.svelte'
  import { useMovieState } from '../shared.svelte'

  const state = useMovieState()
</script>

{#if state.value?.movies}<Movies />{:else if state.value || state.error}<Textures />{/if}
