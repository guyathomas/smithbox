<!-- The box beside a button, as the property grid has it. -->
<script lang="ts">
  import { ProjectScope } from '$lib/api'
  import { PickValue, type Link } from '..'

  interface Props {
    link: Link
    onpick: (value: string) => void
    onclose?: () => void
  }

  let { link, onpick, onclose }: Props = $props()

  let button = $state<HTMLButtonElement>()
  let open = $state(false)
</script>

<button bind:this={button} onclick={() => (open = true)}>Open</button>
<ProjectScope project={1}>
  {#if open && button}
    <PickValue {link} label="Pick" anchor={button} {onpick} onclose={() => ((open = false), onclose?.())} />
  {/if}
</ProjectScope>
