<!-- Above the text, and part of the editor: moving here doesn't leave it. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { Button, IconButton, t, tooltip } from '$lib/kit'
  import type { Finder } from './finder.svelte'
  import { withCtrl } from './links'

  let { finder, readonly }: { finder: Finder; readonly: boolean } = $props()

  /** As in the C#. */
  const LONGEST = 1024
  const replacing = $derived(finder.replacing && !readonly)
  const options = [
    ['matchCase', 'Aa', 'CODE_Find_Match_Case_TT'],
    ['wholeWord', 'W', 'CODE_Find_Whole_Word_TT'],
    ['regex', '.*', 'CODE_Find_Regex_TT'],
  ] as const

  let field: HTMLInputElement

  $effect(() => {
    void finder.asked
    untrack(() => {
      field.focus()
      field.select()
    })
  })

  function key(event: KeyboardEvent) {
    // The Enter and Escape that end an IME composition
    if (event.isComposing || event.keyCode === 229) return
    const name = event.key.toLowerCase()
    if (name === 'escape') finder.close()
    else if (name === 'f3') void finder.step(!event.shiftKey)
    else if (withCtrl(event) && !event.shiftKey && name === 'f') finder.ask(false)
    else if (withCtrl(event) && !event.shiftKey && name === 'h') finder.ask(!readonly)
    else return
    event.preventDefault()
    // Not also the dialog around the editor
    event.stopPropagation()
  }

  const enter = (act: (event: KeyboardEvent) => unknown) => (event: KeyboardEvent) => {
    if (event.key !== 'Enter' || event.isComposing || event.keyCode === 229) return
    event.preventDefault()
    event.stopPropagation()
    // One match for each press
    if (!event.repeat) act(event)
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="bar" role="search" onkeydown={key}>
  <div class="row">
    <input
      class="kit-input"
      type="text"
      spellcheck="false"
      autocomplete="off"
      maxlength={LONGEST}
      placeholder={t('CODE_Find_Hint')}
      aria-label={t('CODE_Find_Hint')}
      aria-invalid={finder.problem ? 'true' : undefined}
      value={finder.query.text}
      bind:this={field}
      oninput={(event) => void finder.change({ text: event.currentTarget.value })}
      onkeydown={enter((event) => finder.step(!event.shiftKey))}
      {@attach tooltip(finder.problem || undefined)}
    />
    {#each options as [name, sign, tip] (name)}
      <Button
        class="code-find-option"
        aria-pressed={finder.query[name]}
        aria-label={t(tip)}
        tip={t(tip)}
        onclick={() => void finder.change({ [name]: !finder.query[name] })}
      >
        {sign}
      </Button>
    {/each}
    <span class="status" role="status">{finder.status}</span>
    <IconButton icon="ChevronUp" label={t('CODE_Find_Previous_TT')} onclick={() => void finder.step(false)} />
    <IconButton icon="ChevronDown" label={t('CODE_Find_Next_TT')} onclick={() => void finder.step(true)} />
    <IconButton icon="Times" plain label={t('CODE_Find_Close_TT')} onclick={() => finder.close()} />
  </div>
  {#if replacing}
    <div class="row">
      <input
        class="kit-input"
        type="text"
        spellcheck="false"
        autocomplete="off"
        maxlength={LONGEST}
        placeholder={t('CODE_Replace_Hint')}
        aria-label={t('CODE_Replace_Hint')}
        bind:value={finder.replacement}
        onkeydown={enter(() => finder.replace())}
      />
      <Button tip={t('CODE_Replace_One_TT')} onclick={() => void finder.replace()}>{t('CODE_Replace_One')}</Button>
      <Button onclick={() => void finder.replaceAll()}>{t('CODE_Replace_All')}</Button>
    </div>
  {/if}
</div>

<style>
  .bar {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    padding: 0.25rem;
    border-bottom: 1px solid var(--kit-line);
    background: var(--ImGui_ChildBg);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 0.25rem;
  }

  input {
    flex: 1;
    min-width: 8rem;
  }

  input[aria-invalid='true'],
  input[aria-invalid='true']:hover:not(:disabled),
  input[aria-invalid='true']:focus {
    background: var(--ImGui_ErrorInput_Background);
  }

  .bar :global(.code-find-option) {
    flex: none;
    width: 2rem;
    padding: 0;
    font-family: var(--kit-mono);
  }

  .bar :global(.code-find-option[aria-pressed='true']) {
    border-color: var(--kit-accent);
    background: var(--ImGui_ButtonActive);
  }

  /* Room for large numbers, so that the buttons stay where they are */
  .status {
    flex: none;
    min-width: 6.5rem;
    padding: 0 0.3rem;
    color: var(--kit-muted);
    font-size: var(--kit-small);
    white-space: nowrap;
  }
</style>
