<!-- A button that is only an icon. With `pressed` it is a switch: in the normal colour when on, else in the colour the C#
     program uses for filters that are off. -->
<script lang="ts">
  import type { ComponentProps } from 'svelte'
  import Button from './Button.svelte'
  import type { IconName } from './icons'

  interface Props extends Omit<ComponentProps<typeof Button>, 'icon' | 'children' | 'tip'> {
    icon: IconName
    /** What it does. The tooltip and the name for screen readers. */
    label: string
    /** More for the tooltip. */
    tip?: string
    pressed?: boolean
  }

  let { icon, label, tip, pressed, element = $bindable(), class: extra = '', ...rest }: Props = $props()
</script>

<span class={['wrap', pressed === false && 'off']}>
  <Button {...rest} bind:element {icon} class={extra} tip={tip ?? label} aria-label={label} aria-pressed={pressed} />
</span>

<style>
  .wrap {
    display: contents;
  }

  .off :global(button:not([aria-disabled])) {
    color: var(--ImGui_Viewport_Filter_OFF_Text_Color);
  }
</style>
