<!-- One text of an entry. The field is as high as its text, up to half of the panel, and what is wrong with the markup is
     under it. The preview shows the colours of the markup. -->
<script lang="ts">
  import type { Attachment } from 'svelte/attachments'
  import { t, TextArea, tooltip } from '$lib/kit'
  import type { TextEntry } from '../../../bindings/ed-text/text_core'
  import { pieces, warnings } from './markup'

  interface Props {
    entry: TextEntry
    label: string
    /** The least that the field has. */
    rows: number
    wraps: boolean
    previews: boolean
    oncommit: (text: string, entry: number) => Promise<unknown>
  }

  let { entry, label, rows, wraps, previews, oncommit }: Props = $props()

  const value = $derived(entry.text ?? '')
  /** What is in the field while it is edited. */
  let typed = $state<string>()
  const shown = $derived(typed ?? value)
  const bytes = $derived(new TextEncoder().encode(shown).length)
  const problems = $derived(warnings(shown))

  /** What the fields adds around its text: the frame and the bar to scroll sideways. */
  const grow: Attachment<HTMLTextAreaElement> = (field) => {
    void [value, wraps, rows]
    const fit = () => {
      field.style.height = 'auto'
      const most = (field.closest('.fields')?.clientHeight ?? 600) / 2
      const around = field.offsetHeight - field.clientHeight
      field.style.height = `${Math.min(field.scrollHeight + around, Math.max(most, field.offsetHeight))}px`
    }
    const input = () => {
      typed = field.value
      fit()
    }
    const leave = () => (typed = undefined)
    let width = 0
    // A new width breaks the lines elsewhere. Its own height doesn't count, or it would never end
    const watch = new ResizeObserver(() => {
      if (field.clientWidth === width) return
      width = field.clientWidth
      fit()
    })
    watch.observe(field)
    // After the field got the new text
    queueMicrotask(fit)
    field.addEventListener('input', input)
    field.addEventListener('blur', leave)
    return () => {
      watch.disconnect()
      field.removeEventListener('input', input)
      field.removeEventListener('blur', leave)
    }
  }
</script>

<div class="text" {@attach tooltip(t('TEXT_Contents_Text_Length_TT', shown.length, bytes))}>
  <TextArea
    {value}
    target={entry.entry}
    {oncommit}
    {label}
    {rows}
    placeholder={entry.text === null ? '<null>' : undefined}
    dir="auto"
    wrap={wraps ? 'soft' : 'off'}
    {@attach grow}
  />
  {#each problems as problem (problem)}<p class="warning">{problem}</p>{/each}
  {#if previews}
    <div class="preview" role="note" aria-label={t('TEXT_CogMenu_Show_Text_Preview')}>
      {#each pieces(shown) as piece, at (at)}<span class={[piece.isTag && 'tag']} style:color={piece.color}>
          {piece.text}
        </span>{/each}
    </div>
  {/if}
</div>

<style>
  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .warning {
    margin: 0.2rem 0 0;
    color: var(--ImGui_Warning_Text_Color);
  }

  .preview {
    min-height: 1.35em;
    margin-top: 0.3rem;
    padding: 0.25rem 0.4rem;
    border: 1px solid var(--kit-line);
    line-height: 1.35;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
    /* Each line has a direction of its own */
    unicode-bidi: plaintext;
  }

  .tag {
    color: var(--kit-muted);
  }
</style>
