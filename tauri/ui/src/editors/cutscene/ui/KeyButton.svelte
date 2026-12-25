<!-- Adds a key of an animated parameter at the playhead, or deletes the one of its row. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, IconButton, t } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import { clockOf, run } from './shared.svelte'

  const { data, row, place }: PartProps = $props()

  const api = useProject()
  const button = $derived(data as 'add' | 'delete')

  function press() {
    const { objects, view } = place.target
    const [event] = objects
    if (view == null || event === undefined) return
    const key = { view, event, path: row.path }
    if (button === 'delete') run(api.call('cutscene/event/keys/delete', key))
    else run(api.call('cutscene/event/keys/add', { ...key, frame: Math.floor(clockOf(api.id, view).at) }))
  }
</script>

{#if button === 'delete'}
  <IconButton icon="Times" label={t('CUTSCENE_Properties_Key_Delete_TT')} plain onclick={press} />
{:else}
  <Button tip={t('CUTSCENE_Properties_Key_Add_TT')} onclick={press}>{t('CUTSCENE_Properties_Key_Add')}</Button>
{/if}
