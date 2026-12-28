<!-- The box over a list. Unlike other fields it sends its text while typing. The filter itself is kept and read in Rust. -->
<script lang="ts">
  import { onDestroy } from 'svelte'
  import { ApiError, callApp } from '$lib/api'
  import { look, t } from './backend.svelte'
  import { newId } from './focus'
  import IconButton from './IconButton.svelte'
  import { tooltip } from './tooltip'

  interface Props {
    /** The filter that is in force. */
    value: string
    /** The toggle before the field. Left out: the list has none. */
    exact?: boolean
    /** After 150 ms without a key. A promise that fails puts its message under the field. */
    onfilter: (text: string, exact: boolean) => unknown
    error?: string
    label?: string
    placeholder?: string
    /** Another text than the one about `+`, `|` and `!`. */
    tip?: string
    exactTip?: string
    /** Enter or the down arrow: focus the list. */
    onleave?: () => void
  }

  let { value, exact, onfilter, error, label, placeholder, tip, exactTip, onleave }: Props = $props()

  /** Undefined: the field follows `value`. */
  let typed = $state<string>()
  let refused = $state<string>()
  let resizeError = $state<string>()
  let resizing = $state(false)
  let input: HTMLInputElement
  let timer: ReturnType<typeof setTimeout> | undefined
  let round = 0

  const id = newId('error')
  const text = $derived(typed ?? value)
  const problem = $derived(resizeError ?? refused ?? error)
  const fixed = $derived(look.Interface_Display_Searchbar_Minimize && look.Interface_Searchbar_Fixed_Width)

  async function resize() {
    resizing = true
    resizeError = undefined
    try {
      await callApp('settings/set', { values: { Interface_Searchbar_Fixed_Width: !fixed } })
    } catch (error) {
      resizeError = ApiError.from(error).message
    } finally {
      resizing = false
    }
  }

  export function focus() {
    input.focus()
    input.select()
  }

  async function send(text: string, exact: boolean) {
    clearTimeout(timer)
    timer = undefined
    const mine = ++round
    try {
      await onfilter(text, exact)
      if (mine !== round) return
      refused = undefined
      // The answer to older text says nothing, and neither does a value while there is newer text
      if (!timer) settle(mine)
    } catch (error) {
      if (mine === round) refused = ApiError.from(error).message
    }
  }

  /** Back to following `value`, once it had the time to arrive. */
  function settle(mine: number) {
    setTimeout(() => {
      if (mine === round && !timer) typed = undefined
    }, 300)
  }

  function change(text: string) {
    typed = text
    clearTimeout(timer)
    timer = setTimeout(() => void send(text, !!exact), 150)
  }

  /** What was typed takes effect now. */
  function flush() {
    if (timer && typed !== undefined) void send(typed, !!exact)
  }

  function clear() {
    typed = ''
    void send('', !!exact)
  }

  function key(event: KeyboardEvent) {
    if (event.isComposing || event.keyCode === 229) return
    if (event.key === 'Escape' && text) {
      event.preventDefault()
      event.stopPropagation()
      clear()
    } else if (event.key === 'Enter' || event.key === 'ArrowDown') {
      event.preventDefault()
      event.stopPropagation()
      flush()
      onleave?.()
    }
  }

  onDestroy(() => clearTimeout(timer))
</script>

<div class="search" role="search">
  {#if exact !== undefined}
    <input
      type="checkbox"
      class="kit-check"
      checked={exact}
      aria-label={t('KIT_Exact')}
      onchange={(event) => void send(text, event.currentTarget.checked)}
      {@attach tooltip(exactTip ?? t('EDITOR_List_Filter_Exact_Match_TT'))}
    />
  {/if}
  {#if look.Interface_Display_Searchbar_Minimize}
    <IconButton
      plain
      icon={fixed ? 'CaretRight' : 'CaretLeft'}
      label={t('EDITOR_Search_Size_Toggle_TT')}
      aria-expanded={!fixed}
      disabled={resizing}
      onclick={resize}
    />
  {/if}
  <div class={['box', { fixed }]}>
    <input
      type="text"
      class="kit-input"
      autocomplete="off"
      spellcheck="false"
      bind:this={input}
      value={text}
      placeholder={placeholder ?? t('KIT_Search')}
      aria-label={label ?? t('KIT_Search')}
      aria-invalid={problem ? 'true' : undefined}
      aria-describedby={problem ? id : undefined}
      oninput={(event) => change(event.currentTarget.value)}
      onblur={flush}
      onkeydown={key}
      {@attach tooltip(tip ?? t('EDITOR_List_Filter_Input_TT', '+', '|'))}
    />
    {#if problem}<div class="kit-message" role="alert" {id}>{problem}</div>{/if}
  </div>
  <!-- Always there, so that nothing moves while typing -->
  <IconButton
    plain
    icon="Times"
    label={t('EDITOR_Search_Clear_TT')}
    disabled={!text}
    onclick={() => (clear(), input.focus())}
  />
</div>

<style>
  .search {
    display: flex;
    align-items: flex-start;
    gap: 0.25rem;
    min-width: 0;
    flex: 1;
  }

  .search > input {
    margin-top: calc((var(--kit-control) - 1rem) / 2);
  }

  .box {
    flex: 1;
    min-width: 0;
  }

  .fixed {
    flex: 0 1 var(--kit-search-width, 80px);
  }
</style>
