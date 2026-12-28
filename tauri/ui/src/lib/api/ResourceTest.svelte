<!-- Shows a resource for api.test.ts. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource, useProject } from './index'

  let { add, custom }: { add: number; custom: boolean } = $props()
  const api = useProject()
  const number = resource(
    async () => {
      const wanted = add
      const { text, version, docs } = await api.call('test/number')
      return { text: `${text}+${wanted}`, version, docs }
    },
    {
      outdated: untrack(() => custom)
        ? (event, value) =>
            event.kind === 'doc-changed' &&
            event.project === api.id &&
            !!value &&
            event.docs.some((doc) => value.docs.includes(doc))
        : undefined,
    },
  )
</script>

<output>{number.value?.text}{number.error?.code}</output>
