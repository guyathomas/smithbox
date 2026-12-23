<!-- Whether the program is connected to the running game, in one line. -->
<script lang="ts">
  import { ErrorPanel } from '$lib/kit'
  import { useGameLink } from './link'

  interface Props {
    /** Why the tool can do nothing although the game is connected. Shown in place of the state. */
    problem?: { message: string; isFailure: boolean } | null
  }

  let { problem }: Props = $props()

  const link = useGameLink()
  const shown = $derived.by(() => {
    if (!link.value) return
    const { state, message } = link.value
    return state === 'Attached' && problem ? problem : { message, isFailure: state === 'Failed' }
  })
</script>

{#if shown}
  <p class={['kit-selectable', { failure: shown.isFailure }]} role="status">{shown.message}</p>
{:else if link.error}
  <ErrorPanel compact error={link.error} />
{/if}

<style>
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .failure {
    color: var(--kit-error);
  }
</style>
