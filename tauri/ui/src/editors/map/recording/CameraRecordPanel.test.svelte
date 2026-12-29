<script lang="ts">
  import { ProjectScope } from '$lib/api'
  import CameraRecordPanel from './CameraRecordPanel.svelte'
  import type { Recorder } from './recorder.svelte'

  let { recorder }: { recorder: Recorder } = $props()
</script>

<ProjectScope project={901}>
  <CameraRecordPanel {recorder} />
</ProjectScope>
