<!-- Steps through the lines of the applied text that contain something. The editor's own Ctrl+F searches what is typed. -->
<script lang="ts">
  import { IconButton, t } from '$lib/kit'

  interface Props {
    lines: string[]
    onfound: (line: number) => void
  }
  let { lines, onfound }: Props = $props()
  let text = $state('')

  const found = $derived.by(() => {
    const wanted = text.toLowerCase()
    return wanted ? lines.flatMap((line, at) => (line.toLowerCase().includes(wanted) ? [at] : [])) : []
  })
  // Another text or another search starts before the first
  let at = $derived((void found, -1))
  function step(by: 1 | -1) {
    if (!found.length) return
    at = (Math.max(at, by === 1 ? -1 : 0) + by + found.length) % found.length
    onfound(found[at]!)
  }
  function onkeydown(event: KeyboardEvent) {
    if (event.key !== 'Enter' || event.isComposing) return
    event.preventDefault()
    step(event.shiftKey ? -1 : 1)
  }
</script>

<div class="find">
  <input
    type="text"
    bind:value={text}
    placeholder={t('HAVOK_Script_Find_Hint')}
    aria-label={t('HAVOK_Script_Find_Hint')}
    {onkeydown}
  />
  <IconButton
    icon="ArrowUp"
    label={t('HAVOK_Script_Find_Previous')}
    disabled={!found.length}
    onclick={() => step(-1)}
  />
  <IconButton icon="ArrowDown" label={t('HAVOK_Script_Find_Next')} disabled={!found.length} onclick={() => step(1)} />
  {#if text}<span class="count" role="status">{t('HAVOK_Script_Find_Count', at + 1, found.length)}</span>{/if}
</div>

<style>
  .find {
    display: flex;
    flex: 0 1 auto;
    align-items: center;
    gap: 0.3rem;
    min-width: 0;
  }

  input {
    width: 14rem;
    min-width: 5rem;
  }

  .count {
    color: var(--kit-muted);
    white-space: nowrap;
  }
</style>
