<!-- Another name or number for something. What is typed is checked while it is written. -->
<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import { Dialog, t, TextField, tooltip } from '$lib/kit'
  import { report } from '$lib/shell'

  interface Checked {
    refusal: string | null
    /** What it becomes. */
    note?: string | undefined
    /** It is what it has already. */
    isSame: boolean
  }
  interface Props {
    title: string
    /** Over the field. */
    text: string
    tip: string
    value: string
    apply: string
    check: (text: string) => Promise<Checked>
    onapply: (text: string) => Promise<unknown>
    onclose: () => void
  }

  let { title, text, tip, value, apply, check, onapply, onclose }: Props = $props()

  let open = $state(true)
  let typed = $state(untrack(() => value))
  let checked = $state.raw<Checked>()
  let round = 0

  async function ask(next: string) {
    // Leaving the field with a press on the button must not disable that again
    if (round && next === typed) return
    const mine = ++round
    typed = next
    checked = undefined
    const answer = await check(next)
    if (mine === round) checked = answer
  }
  onMount(() => void ask(typed).catch(report))
  $effect(() => {
    if (!open) onclose()
  })
</script>

<Dialog
  bind:open
  {title}
  {apply}
  width={26}
  blocked={!checked || checked.isSame ? tip : (checked.refusal ?? false)}
  onapply={() => onapply(typed)}
>
  <div
    class="field"
    oninput={(event) => void ask((event.target as HTMLInputElement).value).catch(report)}
    {@attach tooltip(tip)}
  >
    <p>{text}</p>
    <TextField value={typed} label={text} error={checked?.refusal ?? undefined} oncommit={ask} />
    {#if checked?.note}<p>{checked.note}</p>{/if}
  </div>
</Dialog>

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
