<!-- Goes to an entry of the file by its ID or its text (`TextFindMenu.cs`). It stays open, so that the next one can be found. -->
<script lang="ts">
  import type { ProjectApi } from '$lib/api'
  import { Button, Dialog, NumberField, Tabs, t, TextField } from '$lib/kit'
  import { run } from './shared.svelte'

  let { open = $bindable(), api, view }: { open: boolean; api: ProjectApi; view: number } = $props()

  let by = $state<'id' | 'text'>('id')
  let id = $state('')
  let text = $state('')
  let isMissing = $state(false)

  const number = $derived(/^\s*[+-]?\d+\s*$/.test(id) ? Number(id) : undefined)
  const canFind = $derived(by === 'id' ? number !== undefined && Math.abs(number) <= 0x7fffffff : text !== '')

  async function find(from_selection: boolean) {
    if (!canFind) return
    const what = by === 'id' ? { id: number ?? 0, text: null } : { id: 0, text }
    isMissing = !(await api.call('text/view/find', { view, ...what, from_selection }))
  }

  /** Leaving the field after an edit goes to the first match. */
  function commit(now: string) {
    if (by === 'id') id = now
    else text = now
    if (pressed) isDone = true
    return find(false)
  }

  // The click that leaves the field may be on the button, and doesn't look for another one then
  let pressed = false
  let isDone = false
  function next() {
    const skip = isDone
    pressed = isDone = false
    if (!skip) run(find(true))
  }

  $effect(() => {
    if (open) isMissing = false
  })
</script>

<Dialog bind:open title={t('TEXT_Find_Title')}>
  <div class="fields">
    <Tabs
      tabs={[
        { id: 'id', label: t('TEXT_Find_Mode_ID') },
        { id: 'text', label: t('TEXT_Find_Mode_Text') },
      ]}
      selected={by}
      onselect={(tab) => {
        by = tab as typeof by
        isMissing = false
      }}
      label={t('TEXT_Find_Title')}
    />
    <div class="line">
      {#if by === 'id'}
        <NumberField value={id} oncommit={commit} label={t('TEXT_Find_Mode_ID')} />
      {:else}
        <TextField value={text} oncommit={commit} label={t('TEXT_Find_Mode_Text')} dir="auto" />
      {/if}
      <Button icon="LocationArrow" tip={t('TEXT_Find_Jump_TT')} onpointerdown={() => (pressed = true)} onclick={next}>
        {t('TEXT_Find_Next')}
      </Button>
    </div>
    <p role="status">{isMissing ? t('TEXT_Find_Not_Found') : ''}</p>
  </div>
</Dialog>

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .line {
    display: flex;
    gap: 0.4rem;
  }

  p {
    min-height: 1.4em;
    margin: 0;
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
