<!-- Leaving the field puts something above what is pressed. -->
<script lang="ts">
  import { Button, Checkbox, Tabs, TextField } from '..'
  import { drag } from '../drag'

  interface Props {
    onclick: (what: string) => void
    /** Whether the button that is dragged has the pointer. */
    ondragged?: (held: boolean) => void
  }

  let { onclick, ondragged }: Props = $props()

  let value = $state('')
  let page = $state('a')
  let dragged: HTMLButtonElement
  const held = ({ event }: { event: PointerEvent }) => ondragged?.(dragged.hasPointerCapture(event.pointerId))
  const dragging = drag({ move: held, end: held })
</script>

{#if value}<div style="height: 80px">{value}</div>{/if}
<TextField {value} label="Field" oncommit={(text) => (value = text)} />
<div style="height: 30px"><Button onclick={() => onclick('button')}>Press</Button></div>
<div style="height: 30px"><Checkbox checked={false} onchange={() => onclick('box')}>Tick</Checkbox></div>
<div style="height: 30px"><Button disabled={!value} data-cancel onclick={() => onclick('cancel')}>Cancel</Button></div>
<Tabs
  label="Pages"
  bind:selected={page}
  tabs={[
    { id: 'a', label: 'A' },
    { id: 'b', label: 'B' },
  ]}
  onselect={(id) => onclick(id)}
/>
<label>Named <input aria-label="Inner" value="some text" /></label>
<button bind:this={dragged} {@attach dragging}>Drag</button>
<p>Far away</p>
