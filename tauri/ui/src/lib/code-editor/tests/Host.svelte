<!-- An editor in a page with something else to go to. -->
<script lang="ts" generics="T">
  import { CodeEditor } from '..'
  import type { CodeEditorProps } from '../types'

  interface Props extends CodeEditorProps<T> {
    mounted?: boolean
    hidden?: boolean
    height?: string
    /** The keys that get to what is around the editor. */
    onkey?: (key: string) => void
  }

  let { mounted = true, hidden = false, height = '20rem', onkey, ...props }: Props = $props()

  let editor = $state<ReturnType<typeof CodeEditor<T>>>()
  export const handle = () => editor!
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div onkeydown={(event) => onkey?.(event.key)}>
  <button>Other</button>
  <div style:height style:display={hidden ? 'none' : undefined}>
    {#if mounted}<CodeEditor {...props} bind:this={editor} />{/if}
  </div>
</div>
