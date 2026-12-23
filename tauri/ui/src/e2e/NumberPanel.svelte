<script lang="ts">
  import { ApiError, resource, useProject } from '$lib/api'

  const api = useProject()
  const number = resource(() => api.call('test/number'))

  let text = $state('')
  let problem = $state('')
  let progress = $state<number | null>(null)
  let sum = $state<number>()
  let size = $state<number>()

  async function attempt(run: () => Promise<unknown>) {
    problem = ''
    try {
      await run()
    } catch (error) {
      problem = error instanceof ApiError ? `${error.code}: ${error.message}` : String(error)
    }
  }

  const add = () =>
    attempt(async () => {
      const task = api.startTask(
        'test/add-slowly',
        { amount: 3, steps: 10 },
        { onprogress: (info) => (progress = info.progress) },
      )
      sum = await task.done
    })
</script>

<section>
  <output aria-label="Number">{number.value?.text}</output>
  <input aria-label="New number" bind:value={text} />
  <button onclick={() => attempt(() => api.call('test/set-number', { text }))}>Set</button>
  <button onclick={add}>Add slowly</button>
  <button onclick={() => attempt(async () => (size = (await api.bytes('test/bytes', 300)).byteLength))}>Bytes</button>
  <output aria-label="Progress">{progress}</output>
  <output aria-label="Sum">{sum}</output>
  <output aria-label="Size">{size}</output>
  <p role="alert">{problem}</p>
</section>
