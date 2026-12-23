<!-- A page that keeps its document as deep state and changes it in place. -->
<script lang="ts">
  import { CodeEditor } from '..'
  import type { CodeDoc, CodeEditorProps, CodeMarker } from '../types'
  import type { Target } from './drive'

  const { oncommit, ondiscard }: Pick<CodeEditorProps<Target>, 'oncommit' | 'ondiscard'> = $props()

  let doc = $state<CodeDoc<Target>>({ key: 'a', text: 'one', version: 1, target: { id: 97 } })
  let markers = $state<{ version: number; items: CodeMarker[] }>({ version: 1, items: [] })

  export function change(text: string) {
    doc.text = text
    doc.version++
  }
  export const mark = () => markers.items.push({ line: 0, column: 0, severity: 'error', message: 'Bad' })
</script>

<button>Other</button>
<div style:height="10rem">
  <CodeEditor {doc} {markers} {oncommit} {ondiscard} language={null} label="Script" />
</div>
