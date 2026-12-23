<!-- What the keys and the mouse buttons do. A click on one waits for another to take its place. -->
<script lang="ts">
  import { onDestroy } from 'svelte'
  import { callApp, resource } from '$lib/api'
  import { EmptyState, ErrorPanel, IconButton, SearchField, Tabs, t } from '$lib/kit'
  import { report } from '$lib/shell'
  import { groupBy } from '$lib/shell/group'
  import type { BindingInfo, KeybindId, KeybindInfo, MousebindId } from '../../../bindings/sb-settings/settings'
  import type { Device } from '../../../bindings/ed-project/preferences_ui'
  import Section from '../project_ui/Section.svelte'
  import { capture } from './capture'
  import { keepScroll, type Places } from './scroll'

  type Info = KeybindInfo<KeybindId | MousebindId>

  /** The number of no key and of no button. A binding that was cleared has it, and keeps its Ctrl, Shift and Alt. */
  const none: Record<Device, number> = { Keyboard: 0, Mouse: 99 }

  const table = resource(() => callApp('settings/keybinds'), {
    // The names of the keys are texts
    outdated: (event) => event.kind === 'settings-changed' || event.kind === 'locale-changed',
  })

  const devices = [
    { device: 'Keyboard', title: 'INPUT_Tab_Keybinds', hint: 'INPUT_Keybinds_Filter_Hint' },
    { device: 'Mouse', title: 'INPUT_Tab_Mousebinds', hint: 'INPUT_Mousebinds_Filter_Hint' },
  ] as const
  let device = $state<Device>('Keyboard')
  const hint = $derived(devices.find((one) => one.device === device)!.hint)

  let search = $state('')
  /** The sections that were closed, by device, title and search. So each search begins with all of them open. */
  let closed = $state<Record<string, boolean>>({})
  const places: Places = {}

  function finds({ id, category, title, help, bindings }: Info): boolean {
    const wanted = search.trim().toLowerCase()
    return [id, category, t(title), t(help), ...bindings.map(({ text }) => text)].some((text) =>
      text.toLowerCase().includes(wanted),
    )
  }

  const groups = $derived.by(() => {
    const all: Info[] = (device === 'Keyboard' ? table.value?.keys : table.value?.mouse) ?? []
    const found = all.filter((info) => !info.hidden && finds(info))
    return [...groupBy(found, (info) => info.categoryTitle)]
  })

  /** Which one waits for a key. */
  let waiting = $state<string>()
  let stop: (() => void) | undefined
  onDestroy(() => stop?.())

  const idOf = (info: Info, index: number) => `${device}/${info.id}/${index}`

  function listen(info: Info, index: number, button: Element) {
    stop?.()
    const id = idOf(info, index)
    const end = () => (waiting = undefined)
    if (waiting === id) return end()
    waiting = id
    stop = capture(
      device,
      button,
      (pressed) => {
        end()
        void callApp('settings/set-binding', { action: info.id, index, ...pressed }).catch(report)
      },
      end,
    )
  }

  const textOf = (binding: BindingInfo | undefined) => (!binding || binding.key === none[device] ? '...' : binding.text)
  const reset = (info: Info) => void callApp('settings/reset-bindings', { device, action: info.id }).catch(report)
  const clear = (info: Info) => void callApp('settings/clear-bindings', { device, action: info.id }).catch(report)
</script>

<div class="page">
  <div class="search">
    <SearchField value={search} placeholder={t(hint)} label={t(hint)} tip="" onfilter={(text) => (search = text)} />
  </div>
  {#if table.value}
    <Tabs
      tabs={devices.map(({ device, title }) => ({ id: device, label: t(title) }))}
      bind:selected={device}
      label={t('INPUT_Window_Shortcuts')}
    >
      <div class="groups" {@attach keepScroll(places, device)}>
        {#each groups as [title, actions] (title)}
          {const key = $derived(`${device}/${title}/${search.trim()}`)}
          <Section title={t(title)} bind:open={() => !closed[key], (open) => (closed[key] = !open)}>
            {#each actions as info (info.id)}
              <div class="action" role="group" aria-label={t(info.title)}>
                <div class="top">
                  <span class="name">{t(info.title)}</span>
                  <!-- One without any still has a place for one -->
                  {#each info.bindings.length ? info.bindings : [undefined] as binding, index (index)}
                    {const isWaiting = $derived(waiting === idOf(info, index))}
                    <button
                      type="button"
                      class={['key', { waiting: isWaiting }]}
                      onclick={(event) => listen(info, index, event.currentTarget)}
                    >
                      {isWaiting ? t('INPUT_Action_Press_Combo') : textOf(binding)}
                    </button>
                  {/each}
                  <div class="both">
                    <IconButton icon="Refresh" label={t('INPUT_Action_Revert_Binding')} onclick={() => reset(info)} />
                    <IconButton
                      icon="WindowClose"
                      label={t('INPUT_Action_Clear_Binding')}
                      onclick={() => clear(info)}
                    />
                  </div>
                </div>
                {#if t(info.help)}<p>{t(info.help)}</p>{/if}
              </div>
            {/each}
          </Section>
        {:else}
          <EmptyState title={t('KIT_No_Matches')} />
        {/each}
      </div>
    </Tabs>
  {:else if table.error}
    <ErrorPanel error={table.error} />
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    height: 100%;
    padding: 0.4rem;
  }

  .search {
    display: flex;
  }

  .groups {
    display: flex;
    flex-direction: column;
    flex: 1;
    gap: 0.6rem;
    min-height: 0;
    padding: 0.5rem 0.2rem;
    overflow: auto;
  }

  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
  }

  .name {
    flex: 1;
    min-width: 7rem;
  }

  .both {
    display: flex;
    gap: 0.3rem;
    margin-left: auto;
  }

  .key {
    min-width: 6rem;
    min-height: var(--kit-control);
    padding: 0 0.6rem;
    border: 1px solid var(--kit-line);
    background: var(--ImGui_Button);
    color: var(--kit-text);
    font: inherit;
  }

  .key:hover {
    background: var(--ImGui_Button_Hovered);
  }

  .key.waiting {
    background: var(--ImGui_ButtonActive);
    font-style: italic;
  }

  p {
    margin: 0;
    color: var(--kit-muted);
  }
</style>
