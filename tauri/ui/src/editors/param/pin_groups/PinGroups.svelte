<script lang="ts">
  import { onDestroy, onMount } from 'svelte'
  import { useProject } from '$lib/api'
  import { Button, Checkbox, EmptyState, ErrorPanel, IconButton, Section, Tabs, TextField, confirm, t } from '$lib/kit'
  import type { PinKind, PinPreview } from '../../../bindings/ed-param/pin_groups'
  import { settingsOf } from '../ui_shell_lists/shared'

  const api = useProject()
  const kinds = [
    { id: 'Params', item: 'Param', setting: 'Param_PinGroups_ShowOnlyPinnedParams' },
    { id: 'Rows', item: 'Row', setting: 'Param_PinGroups_ShowOnlyPinnedRows' },
    { id: 'Fields', item: 'Field', setting: 'Param_PinGroups_ShowOnlyPinnedFields' },
  ] as const
  const settings = settingsOf(kinds.map(({ setting }) => setting))
  let kind = $state<PinKind>('Params')
  const item = $derived(kinds.find((tab) => tab.id === kind)!.item)
  const heading = $derived(t('PARAM_PinGroups_Header_' + item + '_Groups'))
  const createTitle = $derived(t('PARAM_PinGroups_Action_Create_' + item + '_Pin_Group'))
  const loadTip = $derived(t('PARAM_PinGroups_' + item + 'Group_Set_TT'))
  let name = $state('')
  let names = $state.raw<string[]>([])
  let selected = $state('')
  let preview = $state.raw<PinPreview>()
  let error = $state.raw<unknown>()
  let status = $state('')
  let busy = $state(false)
  let closed = false
  let reading: Promise<PinPreview> | undefined

  function unselect() {
    reading = undefined
    selected = ''
    preview = undefined
  }

  // A second click may arrive while the first preview is still being read.
  // Only the most recently selected file may update the right pane.
  async function select(file: string) {
    if (selected === file && (reading || preview)) return
    selected = file
    preview = undefined
    error = undefined
    status = ''
    const request = api.startTask('param/pin-groups/preview', { kind, name: file }).done
    reading = request
    try {
      const value = await request
      if (reading === request) preview = value
    } catch (cause) {
      if (reading === request) error = cause
    } finally {
      if (reading === request) reading = undefined
    }
  }

  async function refresh(file = '') {
    unselect()
    names = []
    const all = await api.startTask('param/pin-groups/list', { kind }).done
    if (closed) return
    names = all
    if (file && all.includes(file)) await select(file)
  }

  async function run(action: () => Promise<void>) {
    if (busy || closed) return
    busy = true
    error = undefined
    status = ''
    try {
      await action()
    } catch (cause) {
      // A failed commit has consumed the old review. Require another preview.
      unselect()
      error = cause
    } finally {
      busy = false
    }
  }

  onMount(() => void run(refresh))
  onDestroy(() => {
    closed = true
    unselect()
  })

  function switchKind(id: string) {
    kind = kinds.find((tab) => tab.id === id)!.id
    void run(refresh)
  }

  async function create() {
    const file = name
    if (!file.trim()) {
      error = new Error(t('PARAM_PinGroups_Empty_Group_Name'))
      return
    }
    const review = await api.startTask('param/pin-groups/create', { kind, name: file }).done
    if (closed) return
    if (review !== null) {
      const accepted = await confirm({
        title: createTitle,
        text: t('PARAM_PinGroups_Confirm_Overwrite', file, heading),
        accept: t('PARAM_DeltaPatcher_Overwrite'),
        danger: true,
      })
      if (closed || !accepted) return
      await api.startTask('param/pin-groups/confirm', { review, action: 'Overwrite' }).done
    }
    if (closed) return
    name = ''
    await refresh(file)
    status = t('PARAM_PinGroups_Saved', file)
  }

  async function load() {
    const file = selected
    const shown = preview ?? (await reading)
    if (!shown || shown.problem || closed || selected !== file) return
    await api.startTask('param/pin-groups/confirm', { review: shown.review, action: 'Load' }).done
    if (closed) return
    unselect()
    await select(file)
    status = t('PARAM_PinGroups_Loaded', file)
  }

  async function remove() {
    if (!preview) return
    const { review } = preview
    const file = selected
    const title = t('PARAM_PinGroups_Action_Delete')
    const accepted = await confirm({
      title,
      text: t('PARAM_PinGroups_Confirm_Delete', file, heading),
      accept: title,
      danger: true,
    })
    if (closed || !accepted) return
    await api.startTask('param/pin-groups/confirm', { review, action: 'Delete' }).done
    if (closed) return
    await refresh()
    status = t('PARAM_PinGroups_Deleted', file)
  }

  async function clear(which: PinKind) {
    await api.call('param/pin-groups/clear', { kind: which })
    if (closed) return
    if (which === kind && selected) {
      const file = selected
      unselect()
      await select(file)
    }
    status = t('PARAM_PinGroups_Cleared')
  }
</script>

<div class="groups" aria-busy={busy}>
  <Section title={t('PARAM_PinGroups_Header_Options')} tip={t('PARAM_PinGroups_Hint')}>
    {#each kinds as tab (tab.id)}
      <div class="option">
        <Checkbox
          checked={settings.values[tab.setting] === true}
          onchange={(value) => settings.set({ [tab.setting]: value })}
          tip={t('PARAM_PinGroups_Checkbox_Pinned_' + tab.id + '_Only_TT')}
        >
          {t('PARAM_PinGroups_Checkbox_Pinned_' + tab.id + '_Only')}
        </Checkbox>
        <Button
          tip={t('PARAM_PinGroups_Action_Clear_' + tab.item + '_Pins_TT')}
          disabled={busy}
          onclick={() => void run(() => clear(tab.id))}
        >
          {t('PARAM_PinGroups_Action_Clear_' + tab.item + '_Pins')}
        </Button>
      </div>
    {/each}
  </Section>
  {#if error}<ErrorPanel {error} compact />{/if}
  {#if status}<span role="status">{status}</span>{/if}
  <div class="browser" inert={busy}>
    <Tabs
      label={t('PARAM_PinGroups_Header_Display')}
      selected={kind}
      onselect={switchKind}
      tabs={kinds.map(({ id, item }) => ({
        id,
        label: t('PARAM_PinGroups_Header_' + item + '_Groups'),
        tip: t('PARAM_PinGroups_Header_' + item + '_Groups_TT'),
      }))}
    >
      {#snippet end()}
        <IconButton
          icon="Refresh"
          label={t('PARAM_DeltaPatcher_Action_Refresh_List')}
          onclick={() => void run(refresh)}
        />
      {/snippet}
      {#snippet children()}
        <div class="tab">
          <div class="create">
            <TextField
              value={name}
              placeholder={t('PARAM_PinGroups_Input_Name_Hint')}
              label={t('PARAM_PinGroups_Input_Name_Hint')}
              oncommit={(text) => (name = text)}
            />
            <Button tip={t('PARAM_PinGroups_Action_Create_' + item + '_Pin_Group_TT')} onclick={() => void run(create)}>
              {createTitle}
            </Button>
          </div>
          {#if names.length}
            <div class="columns">
              <div class="files" role="group" aria-label={heading}>
                {#each names as file (file)}
                  <Button
                    plain={selected !== file}
                    aria-pressed={selected === file}
                    tip={loadTip}
                    onclick={() => void select(file)}
                    ondblclick={() => void run(load)}
                  >
                    {file}
                  </Button>
                {/each}
              </div>
              <div class="detail">
                {#if preview}
                  <div class="data">
                    <strong>{preview.name}</strong>
                    {#if preview.problem}
                      <ErrorPanel error={preview.problem} compact />
                    {:else if !preview.sections.some((section) => section.pins.length)}
                      <p>{t('PARAM_PinGroups_Empty_Pins')}</p>
                    {:else}
                      {#each preview.sections as section}
                        {#if section.param !== null}<strong>{section.param}</strong>{/if}
                        <ul>
                          {#each section.pins as pin}<li>{pin}</li>{/each}
                        </ul>
                      {/each}
                    {/if}
                  </div>
                  <div class="actions">
                    <Button primary disabled={!!preview.problem} onclick={() => void run(load)}>
                      {t('PARAM_PinGroups_Action_Load')}
                    </Button>
                    <Button tip={t('PARAM_PinGroups_Action_Delete_TT')} onclick={() => void run(remove)}>
                      {t('PARAM_PinGroups_Action_Delete')}
                    </Button>
                  </div>
                {:else if !error}
                  <EmptyState title={t(selected ? 'KIT_Loading' : 'PARAM_PinGroups_Choose')} />
                {/if}
              </div>
            </div>
          {:else if !error}
            <EmptyState title={t(busy ? 'KIT_Loading' : 'PARAM_PinGroups_Empty')} />
          {/if}
        </div>
      {/snippet}
    </Tabs>
  </div>
</div>

<style>
  .groups,
  .tab,
  .files,
  .detail {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    min-height: 0;
    gap: 0.35rem;
  }
  .groups {
    padding: 0.4rem;
    overflow: auto;
  }
  .option,
  .create,
  .actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.35rem;
  }
  .option {
    justify-content: space-between;
  }
  .create {
    padding-block: 0.35rem;
  }
  .browser {
    display: flex;
    flex: 1;
    min-height: 14rem;
  }
  .columns {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 3fr);
    min-height: 0;
    flex: 1;
    gap: 0.5rem;
  }
  .data,
  .files {
    overflow: auto;
    overflow-wrap: anywhere;
  }
  .files {
    border-right: 1px solid var(--ImGui_Border);
    padding-right: 0.4rem;
  }
  .files :global(button) {
    white-space: normal;
    text-align: left;
    justify-content: start;
    height: auto;
    min-height: 1.6rem;
  }
  .data {
    user-select: text;
    flex: 1;
  }
  .data strong {
    display: block;
    margin-top: 0.25rem;
  }
  ul {
    margin: 0.25rem 0;
    padding-left: 1.3rem;
  }
</style>
