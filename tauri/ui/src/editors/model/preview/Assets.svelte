<script lang="ts">
  import { onDestroy } from 'svelte'
  import type { Task } from '$lib/api'
  import { t } from '$lib/kit'
  import Browser from '$lib/preview/Browser.svelte'
  import type { ModelChoice } from '../../../bindings/ed-preview/browser'
  import { useModels } from '../ui/shared.svelte'

  const { api, view, file, shared } = useModels()
  const current = $derived(file.value?.file)
  const scope = $derived({ view: view.view })
  let disposed = false
  onDestroy(() => {
    disposed = true
  })

  // A preview names the file, whereas the model loader needs its container id.
  // Ask for a literal name in Assets. A model name can contain search operators.
  async function asset(target: number, name: string) {
    const { list, count } = await api.call('list/open', {
      source: 'model/files',
      args: { view: target, list: 'assets', name },
    })
    try {
      const { rows } = await api.call('list/window', { list, first: 0, count })
      return rows.find((row) => row.cells[0]?.toLowerCase() === name.toLowerCase())?.id
    } finally {
      await api.call('list/close', { list })
    }
  }

  async function open({ id }: ModelChoice) {
    const target = scope
    const choosing = shared.choosing(target.view)
    // A newer choice in either the browser or the Files panel also supersedes a pending lookup.
    const error = await choosing.run((options) => {
      let cancelled = false
      let loading: Task<unknown> | undefined
      const done = asset(target.view, id).then((file) => {
        if (cancelled || disposed || scope !== target) return
        if (file === undefined) throw new Error(t('MODEL_Link_No_File', id))
        loading = api.startTask('model/view/choose', { view: target.view, file, load: { kind: 'first' } }, options)
        return loading.done
      })
      return {
        done,
        cancel: async () => {
          cancelled = true
          await loading?.cancel()
        },
      }
    })
    if (error && error === choosing.error) throw error
  }
</script>

<div class="page">
  <span>{t('MODEL_AssetBrowser_Hint')}</span>
  {#key scope}
    <Browser kind="Asset" selected={current?.list === 'assets' ? current.name : undefined} onactivate={open} />
  {/key}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    gap: 0.5rem;
    height: 100%;
    padding: 0.5rem;
  }
</style>
