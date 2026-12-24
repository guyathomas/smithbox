<!-- The box in which a test or an argument is written as text. It applies when it is left, unless that is by Escape or the text
     is wrong. -->
<script lang="ts">
  import { onMount, tick, untrack } from 'svelte'
  import { Popup, t, type Anchor } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { CheckedEsdText, EsdBlockAt, EsdCatalog } from '../../../bindings/ed-esd/ui'
  import { run, type Esd } from './shared.svelte'

  interface Props {
    esd: Esd
    block: EsdBlockAt
    arg: number | null
    isShared: boolean
    catalog: EsdCatalog | null | undefined
    anchor: Anchor
    onclose: () => void
  }

  let { esd, block, arg, isShared, catalog, anchor, onclose }: Props = $props()

  const { api, view } = untrack(() => esd)
  const of = untrack(() => ({ view: view.view, block, arg }))
  let open = $state(true)
  let text = $state<string>()
  let checked = $state.raw<CheckedEsdText>()
  let input = $state<HTMLInputElement>()
  /** The end of the word that is being written. */
  let caret = $state(0)
  let round = 0

  async function check(next: string | null) {
    const mine = ++round
    if (next !== null) text = next
    const answer = await api.call('esd/text', { of, text: next })
    if (mine !== round) return
    checked = answer
    text ??= answer.text
  }
  onMount(() => {
    check(null)
      .then(tick)
      .then(() => {
        input?.focus()
        input?.select()
        caret = text?.length ?? 0
      })
      .catch((error) => (report(error), onclose()))
  })

  const word = $derived(/[A-Za-z_]\w+$/.exec((text ?? '').slice(0, caret))?.[0] ?? '')
  const suggested = $derived.by(() => {
    const wanted = word.toLowerCase()
    if (wanted.length < 2) return []
    const names = (catalog?.functions ?? []).map(({ name }) => name)
    const found = names.filter((name) => name.toLowerCase().includes(wanted) && name.toLowerCase() !== wanted)
    const isFirst = (name: string) => name.toLowerCase().startsWith(wanted)
    return [...found.filter(isFirst), ...found.filter((name) => !isFirst(name))].slice(0, 8)
  })
  async function take(name: string) {
    const end = caret
    const start = end - word.length
    const before = (text ?? '').slice(0, start)
    const after = (text ?? '').slice(end)
    const call = after.startsWith('(') ? name : `${name}(`
    await check(`${before}${call}${after}`)
    await tick()
    caret = start + call.length
    input?.focus()
    input?.setSelectionRange(caret, caret)
  }

  function apply() {
    const wanted = text
    // What Rust said may be of the text before the last key; it says no again then
    if (wanted !== undefined && !checked?.isSame && checked?.problem == null) {
      run(esd.edit(block, { kind: 'SetText', arg, text: wanted }))
    }
    onclose()
  }
  function key(event: KeyboardEvent) {
    if (event.key !== 'Enter') return
    event.preventDefault()
    event.stopPropagation()
    if (checked?.problem == null) apply()
  }
</script>

{#if text !== undefined}
  {const title = $derived(t(arg === null ? 'ESD_Text_Header_Test' : 'ESD_Text_Header_Arg'))}
  <Popup
    bind:open
    {anchor}
    onclose={(reason) => (reason === 'away' ? apply() : onclose())}
    role="dialog"
    aria-label={title}
  >
    <div class="box">
      <div>{title}</div>
      {#if isShared}<div class="warning">{t('ESD_Edit_Shared_Warning')}</div>{/if}
      <input
        class="kit-input"
        bind:this={input}
        value={text}
        aria-label={title}
        aria-invalid={checked?.problem != null}
        autocomplete="off"
        spellcheck="false"
        oninput={(event) => {
          caret = event.currentTarget.selectionStart ?? event.currentTarget.value.length
          run(check(event.currentTarget.value))
        }}
        onkeydown={key}
      />
      {#if checked}
        <div class={[checked.problem !== null ? 'warning' : 'muted']} role="status">
          {#if checked.problem !== null}
            {checked.problem}
            {t('ESD_Text_At', checked.position + 1)}
            <span class="rest">{text.slice(checked.position, checked.position + 24)}</span>
          {:else}
            {checked.isSame ? t('ESD_Text_Unchanged') : t('ESD_Text_Compiles', checked.size ?? 0)}
          {/if}
        </div>
      {/if}
      {#if suggested.length}
        <div class="names">
          {#each suggested as name (name)}
            <!-- Without the focus leaving the field -->
            <button type="button" onpointerdown={(event) => event.preventDefault()} onclick={() => run(take(name))}>
              {name}
            </button>
          {/each}
        </div>
      {/if}
      <div class="muted">{t('ESD_Text_Hint')}</div>
    </div>
  </Popup>
{/if}

<style>
  .box {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    width: 32rem;
    padding: 0.5rem;
  }

  input {
    font-family: monospace;
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .rest {
    font-family: monospace;
  }

  .names {
    display: flex;
    flex-direction: column;
  }

  button {
    padding: 0.05rem 0.4rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }

  button:hover {
    background: var(--ImGui_Selection_Hover);
  }
</style>
