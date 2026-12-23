<!-- Shows a resource for api.test.ts. -->
<script lang="ts">
  import { resource, useProject } from './index'

  let { add }: { add: number } = $props()
  const api = useProject()
  const number = resource(async () => {
    const wanted = add
    const { text, version, docs } = await api.call('test/number')
    return { text: `${text}+${wanted}`, version, docs }
  })
</script>

<output>{number.value?.text}{number.error?.code}</output>
