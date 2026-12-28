<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, Checkbox, Section, confirm, t } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { MergeForm } from './state.svelte'
  import type { FileMergeEditor } from './types'

  interface Props {
    editor: FileMergeEditor
    form: MergeForm
    run: number
    files: string[]
    act: (what: () => Promise<unknown>) => Promise<void>
  }
  let { editor, form, run, files, act }: Props = $props()
  const api = useProject()
  const view = useView()
  let selected = $state.raw<string[]>([])
  let busy = $state(false)
  const chosen = $derived(files.filter((path) => selected.includes(path)))

  // A character's split animation binders hold its clips. Include them in the same confirmation.
  function family(file: string) {
    if (editor !== 'tae') return file
    return file.toLowerCase().replace(/(_[^/]*)?\.anibnd(\.dcx)?$/, '')
  }

  async function add() {
    const origin = form
    const paths = chosen
    const task = `${editor}/merge/add-files` as const
    const target = { run, view: view.view, paths }
    const title = t('MERGE_Copy', paths.length)
    if (!(await confirm({ title, accept: title, text: t('MERGE_Copy_Confirm', paths.length) }))) return
    if (origin !== form || run !== target.run || view.view !== target.view) return
    busy = true
    await act(async () => {
      const result = await api.startTask(task, target).done
      origin.messages = result.messages
    })
    busy = false
  }
</script>

<Section title={t('MERGE_Only_In_Source')}>
  <div class="paths">
    {#each files as file (file)}
      <Checkbox
        checked={selected.includes(file)}
        target={file}
        onchange={(on, path) => {
          const group = family(path)
          selected = files.filter((file) => (family(file) === group ? on : selected.includes(file)))
        }}
      >
        {file}
      </Checkbox>
    {/each}
  </div>
  <Button disabled={busy || !chosen.length} tip={t('MERGE_Copy_TT')} onclick={add}>
    {t('MERGE_Copy', chosen.length)}
  </Button>
</Section>

<style>
  .paths {
    max-height: 9rem;
    overflow: auto;
  }
</style>
