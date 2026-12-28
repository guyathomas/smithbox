<script lang="ts">
  import { Button, ErrorPanel, Section, Tabs, TextField } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import { openTool } from '$lib/shell'
  import type { EyeAction } from '../../../bindings/ed-maptools/visibility'
  import { run, useMaps } from '../../map/ui/shared.svelte'
  import Toggle from '../transform/Toggle.svelte'
  import Detail from './Detail.svelte'
  import { label, modes, overview, title } from './shared'

  const { api, view } = useMaps()
  const config = liveSettings()
  const page = overview(api, () => view.view)
  const data = $derived(page.value)
  const tabs = $derived(['Editor_Visibility', 'Low_Detail'].map((id) => ({ id, label: title(id) })))
  let tab = $state('Editor_Visibility')
  const tag = $derived(config.value?.Toolbar_Tag_Visibility_Target?.trim() ?? '')
  let report = $state('')
  function commitTag(value: string) {
    report = ''
    return config.change({ Toolbar_Tag_Visibility_Target: value.trim() })
  }
  function byTag(visible: boolean) {
    if (!tag) return
    run(
      config.change({
        Toolbar_Tag_Visibility_State_Enabled: visible,
        Toolbar_Tag_Visibility_State_Disabled: !visible,
      }),
    )
    change({ Tag: { tag, visible } })
  }
  function change(action: EyeAction) {
    report = ''
    run(
      api.call('map/visibility/editor', { view: view.view, action }).then((count) => {
        if (typeof action === 'object' && 'Tag' in action) report = label('Tagged', count)
        page.refresh()
      }),
    )
  }
</script>

<div class="tool">
  <Tabs {tabs} label={title('Visibility')} selected={tab} onselect={(id) => (tab = id)} />
  {#if tab === 'Low_Detail'}
    <Detail {config} />
  {:else if page.error}
    <ErrorPanel error={page.error} onretry={page.refresh} compact />
  {:else if data}
    <span role="status">{label('Hidden', data.hidden, data.total)}</span>
    <Section title={label('Selection', data.selected)}>
      <div class="line">
        {#each modes as mode (mode)}
          <Button disabled={!data.selected} onclick={() => change({ Selection: mode })}>
            {label(mode + 'Selection')}
          </Button>
        {/each}
      </div>
      <Toggle {config} field="MapEditor_MapContentList_Show_Hidden_Selection" label={label('Reveal')} />
    </Section>
    <Section title={label('All')}>
      <div class="line">
        {#each modes as mode (mode)}
          <Button disabled={!data.total} onclick={() => change({ All: mode })}>{label(mode + 'All')}</Button>
        {/each}
      </div>
    </Section>
    <Section title={label('FocusTitle')}>
      <div class="line">
        <Button disabled={!data.selected} onclick={() => change('Focus')}>{label('Focus')}</Button>
        <Button disabled={!data.focused.length} onclick={() => change('ClearFocus')}>{label('ClearFocus')}</Button>
      </div>
      {#if data.focused.length}<p>{data.focused.join(', ')}</p>{/if}
    </Section>
    <Section title={label('Aliases')}>
      <TextField
        label={label('Tag')}
        placeholder={label('Tag')}
        value={tag}
        disabled={!config.value}
        oncommit={commitTag}
      />
      <div class="line">
        {#each [true, false] as visible (visible)}
          <Button disabled={!tag} onclick={() => byTag(visible)}>
            {label(visible ? 'ShowTag' : 'HideTag')}
          </Button>
        {/each}
      </div>
      {#if report}<span role="status">{report}</span>{/if}
    </Section>
    {#if data.session}
      <Button onclick={() => openTool('map/session-preview')}>{title('Session_Preview')}</Button>
    {/if}
  {/if}
</div>

<style>
  .tool {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.45rem;
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    margin: 0.35rem 0;
  }
  p {
    overflow-wrap: anywhere;
    margin: 0.25rem 0;
  }
</style>
