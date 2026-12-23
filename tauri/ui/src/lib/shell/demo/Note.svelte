<script lang="ts">
  import { EmptyState } from '$lib/kit'
  import { useView } from '..'

  const view = useView()
</script>

<EmptyState title={view.panel} text="View {view.view}" />
