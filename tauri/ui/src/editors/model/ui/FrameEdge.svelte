<!-- The eye beside an entry in the EDGE property list. -->
<script lang="ts">
  import { callApp, useProject } from '$lib/api'
  import { IconButton, t } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import { openTool, useView } from '$lib/shell'
  import type { FrameEntry } from '../../../bindings/ed-model/edge'
  import { run } from './shared.svelte'

  const { data }: PartProps = $props()
  const entry = $derived(data as FrameEntry)
  const api = useProject()
  const view = useView()

  async function frame(target: FrameEntry) {
    // The selection or the entry order could have changed since the grid loaded.
    // Only reveal the markers once the model has accepted this entry.
    await api.call('model/edge/frame-entry', target)
    await callApp('settings/set', { values: { ModelEditor_DisplayEdgePoints: true } })
    if (view.current && view.view === target.view) openTool('model/edge')
  }
</script>

<IconButton
  plain
  icon="Eye"
  label={t('MODEL_Properties_Edge_Select_Entry_TT')}
  disabled={view.view !== entry.view}
  onclick={() => run(frame(entry))}
/>
