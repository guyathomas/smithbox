<!-- A row of buttons and a search, as over each list. The left and right arrows go from one button to the next. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { isTextEntry } from './focus'

  let { label, children }: { label: string; children: Snippet } = $props()

  function key(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    const direction = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0
    const from = event.target as HTMLElement
    if (!direction || isTextEntry(from) || from.closest('.kit-popup') || event.ctrlKey || event.altKey) return
    const all = [...event.currentTarget.querySelectorAll<HTMLElement>('button, input')].filter(
      (element) => !element.closest('.kit-popup'),
    )
    const next = all[all.indexOf(from) + direction]
    if (!next) return
    event.preventDefault()
    event.stopPropagation()
    next.focus()
  }
</script>

<!-- svelte-ignore a11y_interactive_supports_focus -->
<div class="toolbar" role="toolbar" aria-label={label} onkeydown={key}>{@render children()}</div>

<style>
  .toolbar {
    display: flex;
    align-items: flex-start;
    gap: 0.25rem;
    padding: 0.3rem;
    border-bottom: 1px solid var(--kit-line);
    background: var(--ImGui_MainBg);
  }
</style>
