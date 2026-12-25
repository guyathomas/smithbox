<!-- What the community calls an object. It is kept beside the project, so there is nothing to save or undo. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { t, TextField } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import type { ObjectName } from './shared.svelte'

  const { data }: PartProps = $props()
  const api = useProject()
  const { file, object, name } = $derived(data as ObjectName)

  const commit = async (text: string, target: { file: number; object: string }) => {
    await api.startTask('havok/properties/name', { ...target, name: text }).done
  }
</script>

<TextField
  value={name}
  target={{ file, object }}
  oncommit={commit}
  label={t('HAVOK_Properties_Community_Name')}
  placeholder={object}
/>
