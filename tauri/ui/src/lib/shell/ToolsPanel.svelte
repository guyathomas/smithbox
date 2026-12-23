<!-- The tools of an editor: a list of them beside the chosen one, as `ToolSections.cs`. -->
<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity'
  import { getScope } from '$lib/api/scope'
  import { ErrorPanel, IconButton, Menu, SearchField, Select, t } from '$lib/kit'
  import type { Tool } from './define'
  import { groupBy } from './group'
  import { crash } from './report'
  import { openTools, setSetting, settings, shell } from './state.svelte'
  import { useView } from './view'

  const view = useView()
  const project = getScope()?.id

  let width = $state(0)
  let filter = $state('')
  let exact = $state(false)
  const closed = new SvelteSet<string>()

  const all = $derived(shell.toolsOf(view.editor, project))
  const current = $derived(all.find(([id]) => id === openTools.get(view.editor)) ?? all[0])
  /** In rem: below this the tool needs the width for itself. */
  const NARROW = 30
  const rem = () => parseFloat(getComputedStyle(document.documentElement).fontSize) || 14
  const dropdown = $derived(settings.Interface_Tool_Window_Dropdown_Navigation || (width > 0 && width < NARROW * rem()))

  function fits([, tool]: [string, Tool]): boolean {
    const wanted = filter.trim().toLowerCase()
    const texts = [t(tool.title), t(tool.category ?? '')].map((text) => text.toLowerCase())
    return !wanted || texts.some((text) => (exact ? text === wanted : text.includes(wanted)))
  }

  /** By category, each where its first tool is. */
  const groups = $derived([...groupBy(all.filter(fits), ([, tool]) => tool.category ?? '')])

  const choose = (id: string) => void openTools.set(view.editor, id)
  const toggle = (category: string) => (closed.has(category) ? closed.delete(category) : closed.add(category))

  let round = $state(0)
  // The same function when only the list is another one, or the tool would be made anew and lose what is in it
  const load = $derived(current?.[1].load)
  const component = $derived.by(() => {
    void round
    return load?.()
  })
</script>

{#if all.length > 1}
  <div class="top">
    <Menu
      icon="Cogs"
      label={t('SHELL_Tools_Options')}
      items={() => [
        {
          label: t('PREF_Interface_Tool_Window_Dropdown_Navigation'),
          tip: t('PREF_Interface_Tool_Window_Dropdown_Navigation_TT'),
          checked: settings.Interface_Tool_Window_Dropdown_Navigation,
          onselect: () =>
            setSetting({
              Interface_Tool_Window_Dropdown_Navigation: !settings.Interface_Tool_Window_Dropdown_Navigation,
            }),
        },
      ]}
    />
    <SearchField value={filter} {exact} onfilter={(text, whole) => void ((filter = text), (exact = whole))} />
  </div>
{/if}
<div class={['tools', { dropdown }]} bind:clientWidth={width}>
  {#if all.length > 1}
    {#if dropdown}
      <div class="choice">
        <Select
          label={t('EDITOR_ToolSections_Dropdown_TT')}
          value={current?.[0] ?? ''}
          options={groups.flatMap(([category, tools]) =>
            tools.map(([id, tool]) => ({
              value: id,
              label: category ? `${t(category)}: ${t(tool.title)}` : t(tool.title),
            })),
          )}
          text={current && t(current[1].title)}
          onselect={choose}
        />
      </div>
    {:else}
      <nav aria-label={t('EDITOR_Menubar_Header_Tools')}>
        {#each groups as [category, tools] (category)}
          {#if category}
            <div class="category">
              <IconButton
                plain
                icon={closed.has(category) ? 'CaretRight' : 'CaretDown'}
                label={t(category)}
                aria-expanded={!closed.has(category)}
                onclick={() => toggle(category)}
              />
              <!-- The button beside it is for the keyboard -->
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <span class="kit-cut" ondblclick={() => toggle(category)}>{t(category)}</span>
            </div>
          {/if}
          {#if !category || !closed.has(category) || filter}
            {#each tools as [id, tool] (id)}
              <button
                type="button"
                class={['kit-cut', { inside: category }]}
                aria-current={id === current?.[0] ? 'true' : undefined}
                onclick={() => choose(id)}
              >
                {t(tool.title)}
              </button>
            {/each}
          {/if}
        {:else}
          <p>{t('EDITOR_ToolSections_Filter_No_Match')}</p>
        {/each}
      </nav>
    {/if}
  {/if}
  <div class="content">
    {#key current?.[0]}
      <svelte:boundary onerror={(error) => void crash(error, current?.[0])}>
        {#await component then module}
          {#if module}<module.default />{/if}
        {:catch error}
          <ErrorPanel {error} onretry={() => round++} />
        {/await}
        {#snippet failed(error, reset)}<ErrorPanel {error} onretry={reset} />{/snippet}
      </svelte:boundary>
    {/key}
  </div>
</div>

<style>
  .top {
    display: flex;
    gap: 0.25rem;
    padding: 0.3rem;
    border-bottom: 1px solid var(--kit-line);
    background: var(--ImGui_MainBg);
  }

  .tools {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  .dropdown {
    flex-direction: column;
  }

  .choice {
    padding: 0.3rem;
  }

  nav {
    flex: none;
    width: 13rem;
    padding: 0.3rem 0;
    overflow: auto;
    border-right: 1px solid var(--kit-line);
  }

  nav button.kit-cut {
    display: block;
    width: 100%;
    height: var(--kit-row);
    margin: 0;
    padding: 0 0.6rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
  }

  nav button.inside {
    padding-left: 1.7rem;
  }

  nav button.kit-cut:hover {
    background: var(--ImGui_Selection_Hover);
  }

  nav button[aria-current] {
    background: var(--ImGui_Selection_Active);
  }

  .category {
    display: flex;
    align-items: center;
    color: var(--kit-muted);
  }

  nav p {
    margin: 0.3rem 0.6rem;
    color: var(--kit-muted);
  }

  .content {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow: auto;
  }
</style>
