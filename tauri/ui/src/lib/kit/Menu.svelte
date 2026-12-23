<!-- A button that opens a menu, such as the cog over a list. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import Button from './Button.svelte'
  import type { IconName } from './icons'
  import type { MenuItem } from './menu'
  import MenuList from './MenuList.svelte'
  import Popup from './Popup.svelte'

  interface Props {
    /** A function is asked when the menu opens and whenever what it reads changes. */
    items: MenuItem[] | (() => MenuItem[])
    /** The tooltip and the name for screen readers. */
    label: string
    icon?: IconName
    plain?: boolean
    disabled?: boolean | string
    /** Text on the button. */
    children?: Snippet
  }

  let { items, label, icon, plain, disabled, children }: Props = $props()

  let open = $state(false)
  let begin = $state<'first' | 'last'>('first')
  let button = $state<HTMLButtonElement>()

  function key(event: KeyboardEvent) {
    if (disabled || open || (event.key !== 'ArrowDown' && event.key !== 'ArrowUp')) return
    event.preventDefault()
    event.stopPropagation()
    begin = event.key === 'ArrowUp' ? 'last' : 'first'
    open = true
  }
</script>

<Button
  bind:element={button}
  {icon}
  {plain}
  {disabled}
  {children}
  tip={label}
  aria-label={children ? undefined : label}
  aria-haspopup="menu"
  aria-expanded={open}
  onclick={() => ((begin = 'first'), (open = !open))}
  onkeydown={key}
/>
<Popup bind:open anchor={button}>
  <MenuList items={typeof items === 'function' ? items() : items} {label} {begin} onclose={() => (open = false)} />
</Popup>
