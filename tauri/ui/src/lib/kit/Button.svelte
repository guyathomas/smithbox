<!-- A disabled button stays reachable, so that its tooltip can say why: `disabled` takes the reason. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { HTMLButtonAttributes } from 'svelte/elements'
  import Icon from './Icon.svelte'
  import type { IconName } from './icons'
  import { tooltip } from './tooltip'

  interface Props extends Omit<HTMLButtonAttributes, 'disabled' | 'title'> {
    /** A text says why it can't be used. */
    disabled?: boolean | string
    tip?: string
    shortcut?: string
    icon?: IconName
    /** The one that is meant, as Apply in a dialog. */
    primary?: boolean
    /** Without a frame until the pointer is over it. */
    plain?: boolean
    element?: HTMLButtonElement
    children?: Snippet
  }

  let {
    disabled = false,
    tip,
    shortcut,
    icon,
    primary = false,
    plain = false,
    element = $bindable(),
    children,
    onclick,
    class: extra = '',
    ...rest
  }: Props = $props()

  const text = $derived([tip, typeof disabled === 'string' ? disabled : ''].filter(Boolean).join('\n\n'))

  function click(event: MouseEvent & { currentTarget: HTMLButtonElement }) {
    if (disabled) {
      event.preventDefault()
      event.stopImmediatePropagation()
    } else onclick?.(event)
  }
</script>

<button
  type="button"
  {...rest}
  bind:this={element}
  class={['button', { primary, plain, square: !children }, extra]}
  aria-disabled={disabled ? 'true' : undefined}
  onclick={click}
  {@attach tooltip(text ? { text, shortcut } : undefined)}
>
  {#if icon}<Icon name={icon} />{/if}
  {#if children}<span class="kit-cut">{@render children()}</span>{/if}
</button>

<style>
  .button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    min-width: 0;
    height: var(--kit-control);
    margin: 0;
    padding: 0 0.7rem;
    border: 1px solid var(--kit-line);
    border-radius: 0;
    background: var(--ImGui_Button);
    color: var(--kit-text);
    font: inherit;
    white-space: nowrap;
  }

  .square {
    width: var(--kit-control);
    padding: 0;
    flex: none;
  }

  .plain {
    border-color: transparent;
    background: transparent;
  }

  .primary {
    border-color: var(--kit-accent);
  }

  .button:hover,
  .button[aria-expanded='true'] {
    background: var(--ImGui_Button_Hovered);
  }

  .button:active {
    background: var(--ImGui_ButtonActive);
  }

  .button[aria-disabled] {
    border-color: var(--kit-faint);
    background: transparent;
    color: color-mix(in srgb, var(--kit-text) 40%, transparent);
  }
</style>
