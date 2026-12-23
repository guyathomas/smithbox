<script lang="ts">
  import { platform } from '$lib/api'
  import { Button, TextField, t } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { PathPicker } from './definitions/define'

  interface Props {
    value: string
    picker: PathPicker
    label: string
    onchange: (value: string) => Promise<unknown>
  }

  let { value, picker, label, onchange }: Props = $props()

  async function pick() {
    const options = { title: t(picker.title), folder: picker.pick === 'folder' && value ? value : undefined }
    const { extensions = [] } = picker
    // Elsewhere a program has no extension
    const filters =
      extensions.length && navigator.platform.startsWith('Win')
        ? [{ name: extensions.map((one) => `*.${one}`).join(', '), extensions }]
        : undefined
    const path =
      picker.pick === 'folder' ? await platform.pickFolder(options) : await platform.pickFile({ ...options, filters })
    if (path !== null) await onchange(path)
  }
</script>

<div>
  <TextField {value} {label} oncommit={onchange} />
  <Button icon={picker.pick === 'folder' ? 'FolderOpen' : 'FileO'} onclick={() => void pick().catch(report)}>
    {t(picker.button)}
  </Button>
</div>

<style>
  div {
    display: flex;
    gap: 0.4rem;
    width: 100%;
    max-width: 40rem;
  }
</style>
