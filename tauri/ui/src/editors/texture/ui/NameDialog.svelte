<!-- Asks for a name, and says what is wrong with it while it is typed (`TexNamePrompt.cs`). -->
<script lang="ts">
  import { onMount } from 'svelte'
  import { Dialog, t, TextField } from '$lib/kit'
  import { report } from '$lib/shell'

  interface Props {
    title: string
    hint: string
    /** What it begins with. */
    name: string
    problem: (name: string) => Promise<string | null>
    apply: (name: string) => Promise<unknown>
    onclose: () => void
  }
  let { title, hint, name: first, problem, apply, onclose }: Props = $props()

  let open = $state(true)
  let name = $state('')
  /** Undefined until Rust has looked at it. */
  let wrong = $state.raw<string | null>()
  let round = 0

  async function check(next: string) {
    // Leaving the field with a press on the button must not disable that again
    if (round && next === name) return
    const mine = ++round
    name = next
    wrong = undefined
    const answer = await problem(next.trim())
    if (mine === round) wrong = answer
  }
  onMount(() => void check(first).catch(report))
  $effect(() => {
    if (!open) onclose()
  })
</script>

<Dialog
  bind:open
  {title}
  apply={t('TEXVIEW_NamePrompt_Accept')}
  cancel={t('TEXVIEW_NamePrompt_Cancel')}
  width={32}
  blocked={wrong === null ? false : (wrong ?? title)}
  onapply={() => apply(name.trim())}
>
  <div class="fields" oninput={(event) => void check((event.target as HTMLInputElement).value).catch(report)}>
    <p>{hint}</p>
    <TextField value={name} label={t('TEXVIEW_NamePrompt_Name')} error={wrong ?? undefined} oncommit={check} />
  </div>
</Dialog>

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
