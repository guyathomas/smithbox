<script lang="ts">
  import Textures from '../../ui/TpfList.svelte'
  import Movies from '../DisplayList.svelte'
  import { useMovieState } from '../shared.svelte'

  const state = useMovieState()
</script>

{#if state.value?.movies}<Movies />{:else if state.value || state.error}<Textures />{/if}
