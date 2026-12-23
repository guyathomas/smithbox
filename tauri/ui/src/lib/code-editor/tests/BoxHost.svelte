<!-- A text box between two buttons, in a dialog on demand. -->
<script lang="ts" generics="T">
  import { CodeTextBox } from '..'
  import type { CodeTextBoxProps } from '../types'

  interface Props extends CodeTextBoxProps<T> {
    mounted?: boolean
    onkey?: (key: string) => void
  }

  let { mounted = true, onkey, ...props }: Props = $props()
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div onkeydown={(event) => onkey?.(event.key)}>
  <button>Other</button>
  <button data-cancel>Cancel</button>
  <div style:height="12rem">
    {#if mounted}<CodeTextBox {...props} />{/if}
  </div>
  <button>After</button>
</div>
