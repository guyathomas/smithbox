<!-- Several lines of text. Enter makes a new line and Ctrl+Enter leaves the field; the rest is as in TextField. -->
<script lang="ts" generics="T = undefined">
  import type { HTMLTextareaAttributes } from 'svelte/elements'
  import { t } from './backend.svelte'
  import { fieldEdit } from './edit.svelte'
  import { newId } from './focus'
  import type { TextProps } from './types'

  type Props = TextProps<T> & Omit<HTMLTextareaAttributes, 'value' | 'oninput' | 'onblur' | 'onkeydown'>

  let {
    value,
    target,
    oncommit,
    error,
    label,
    tone,
    mixed,
    placeholder,
    rows = 4,
    class: extra = '',
    ...rest
  }: Props = $props()

  // The browser turns CRLF into LF. Text that had it gets it back, so that an edit changes no other line
  const crlf = (text: string) => /\r\n/.test(text)
  const edit = fieldEdit<{ target: T; crlf: boolean }>({
    value: () => value.replace(/\r\n?/g, '\n'),
    target: () => ({ target: target as T, crlf: crlf(value) }),
    commit: (text, kept) => oncommit?.(kept.crlf ? text.replace(/\n/g, '\r\n') : text, kept.target),
    multiline: true,
  })
  const id = newId('error')
  const problem = $derived(edit.error ?? error)
  let input: HTMLTextAreaElement

  export function focus() {
    input.focus()
  }
</script>

<span class="field">
  <textarea
    spellcheck="false"
    {...rest}
    {rows}
    bind:this={input}
    class={['kit-input', extra]}
    value={edit.text}
    placeholder={mixed ? t('KIT_Multiple_Values') : placeholder}
    aria-label={label}
    aria-invalid={problem ? 'true' : undefined}
    aria-describedby={problem ? id : undefined}
    data-tone={tone}
    oninput={edit.oninput}
    onblur={edit.onblur}
    onkeydown={edit.onkeydown}></textarea>
  {#if problem}<span class="kit-message" role="alert" {id}>{problem}</span>{/if}
</span>

<style>
  .field {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
  }

  textarea {
    height: auto;
    padding: 0.25rem 0.4rem;
    resize: vertical;
    line-height: 1.35;
  }
</style>
