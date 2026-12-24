<!-- A question with several answers beside Cancel. From code, `choose()` shows one and waits. -->
<script lang="ts">
  import Button from './Button.svelte'
  import Dialog from './Dialog.svelte'

  interface Props {
    open: boolean
    title: string
    text: string
    /** The first is the button that stands out. */
    choices: readonly { id: string; label: string }[]
    onchoose: (id: string) => void
    oncancel: () => void
  }

  let { open = $bindable(), title, text, choices, onchoose, oncancel }: Props = $props()

  const [first, ...others] = $derived(choices)

  function pick(id: string) {
    open = false
    onchoose(id)
  }
</script>

{#snippet more()}
  {#each others as { id, label } (id)}<Button onclick={() => pick(id)}>{label}</Button>{/each}
{/snippet}

<Dialog
  bind:open
  {title}
  width={34}
  apply={first?.label}
  onapply={() => first && pick(first.id)}
  {oncancel}
  buttons={more}
>
  <p>{text}</p>
</Dialog>

<style>
  p {
    margin: 0;
    white-space: pre-line;
    overflow-wrap: anywhere;
  }
</style>
