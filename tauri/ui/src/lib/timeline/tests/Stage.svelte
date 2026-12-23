<!-- A timeline of a known size, with a field beside it to leave. -->
<script lang="ts">
  import { flushSync } from 'svelte'
  import { TextField } from '$lib/kit'
  import type { TimelineProps } from '..'
  import Timeline from '../Timeline.svelte'

  interface Props {
    first: TimelineProps<string>
    onfield?: (text: string) => void
  }

  let { first, onfield }: Props = $props()

  // svelte-ignore state_referenced_locally
  let now = $state.raw(first)
  let timeline = $state<ReturnType<typeof Timeline>>()
  let gone = $state(false)

  /** As if something had come from Rust. */
  export function set(more: Partial<TimelineProps<string>>) {
    now = { ...now, ...more }
    flushSync()
  }
  export function remove() {
    gone = true
    flushSync()
  }
  export const handle = () => timeline!
</script>

<div class="stage">
  {#if !gone}<Timeline {...now} bind:this={timeline} />{/if}
</div>
{#if onfield}<div class="field"><TextField value="" label="Field" oncommit={(text) => onfield(text)} /></div>{/if}

<style>
  .stage {
    display: flex;
    position: fixed;
    top: 0;
    left: 0;
    height: 300px;
  }

  .field {
    position: fixed;
    top: 400px;
    left: 0;
  }
</style>
