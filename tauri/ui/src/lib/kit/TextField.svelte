<!-- One line of text. It applies when it is left by Enter, Tab or a click elsewhere, not by Escape. -->
<script lang="ts" generics="T = undefined">
  import type { HTMLInputAttributes } from 'svelte/elements'
  import { t } from './backend.svelte'
  import { fieldEdit } from './edit.svelte'
  import { newId } from './focus'
  import type { TextProps } from './types'

  type Props = TextProps<T> & Omit<HTMLInputAttributes, 'value' | 'oninput' | 'onblur' | 'onkeydown'>

  let { value, target, oncommit, error, label, tone, mixed, placeholder, class: extra = '', ...rest }: Props = $props()

  const edit = fieldEdit<T>({
    value: () => value,
    target: () => target as T,
    commit: (text, target) => oncommit?.(text, target),
  })
  const id = newId('error')
  const problem = $derived(edit.error ?? error)
  let input: HTMLInputElement

  export function focus() {
    input.focus()
    input.select()
  }
</script>

<span class="field">
  <input
    type="text"
    autocomplete="off"
    spellcheck="false"
    {...rest}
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
    onkeydown={edit.onkeydown}
  />
  {#if problem}<span class="kit-message" role="alert" {id}>{problem}</span>{/if}
</span>

<style>
  .field {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
  }
</style>
