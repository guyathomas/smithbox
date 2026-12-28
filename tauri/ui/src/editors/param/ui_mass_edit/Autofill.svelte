<!-- A button that opens a menu to write a command, or a search for one of the lists, without knowing the language
     (`AutoFill.cs`). It goes step by step; what a step wrote is shown above the next one. -->
<script lang="ts" module>
  // By menu, step, section and entry. It stays for the way back, and as in the C# for the next time
  const args = $state<Record<string, string[]>>({})
  const ticked = $state<Record<string, boolean>>({})
</script>

<script lang="ts">
  import { tick } from 'svelte'
  import type { ProjectApi } from '$lib/api'
  import { Checkbox, ErrorPanel, IconButton, Popup, t } from '$lib/kit'
  import type { MassEditHelp } from '../../../bindings/ed-param/mass_edit_engine'
  import { follow, isFilled, sections, write, type Part, type Section } from './autofill'
  import AutofillEntry from './AutofillEntry.svelte'
  import { helpOf, type Help } from './engine'

  interface Props {
    api: ProjectApi
    part: Exclude<Part, 'Operation'>
    /** Rule editors cannot offer a selector that refers back to the rule being edited. */
    excludeFilter?: string
    /** Gets what was written once it is complete, and with what the menu was told to begin. */
    onfill: (text: string, begun: string) => void
  }

  let { api, part, onfill, excludeFilter }: Props = $props()

  const titles: Record<typeof part, string> = {
    Command: 'PARAM_MassEdit_AutoFill_Add_Command',
    Params: 'PARAM_MassEdit_AutoFill_Select_Params',
    Rows: 'PARAM_MassEdit_AutoFill_Select_Rows',
    Fields: 'PARAM_MassEdit_AutoFill_Select_Fields',
  }

  interface Step {
    written: string
    sections: Section[]
  }

  let open = $state(false)
  let button = $state<HTMLButtonElement>()
  let box = $state<HTMLDivElement>()
  let help = $state.raw<MassEditHelp>()
  let error = $state.raw<unknown>()
  let steps = $state.raw<Step[]>([])

  const step = $derived(steps.at(-1))

  let begun = ''

  /** Opens the menu. When a command is begun, up to its fields, only what is done with them is left to choose. */
  export async function show(command = '') {
    begun = command
    open = true
    error = undefined
    try {
      await go([])
      const choices = await helpOf(api)
      help = excludeFilter
        ? { ...choices, filters: choices.filters.filter(({ name }) => name !== excludeFilter) }
        : choices
      await go([{ written: begun, sections: sections(help, begun ? 'Operation' : part) }])
    } catch (reason) {
      error = reason
    }
  }

  /** The button that was pressed goes with its step, so the focus has to be moved. Escape needs it in the menu too. */
  async function go(to: Step[]) {
    steps = to
    await tick()
    box?.focus({ preventScroll: true })
    box?.scrollIntoView({ block: 'start' })
  }

  function choose(section: Section, entry: Help, args: string[], invert: boolean, more: boolean) {
    if (!help) return
    const written = (step?.written ?? '') + write(help, section, entry, { args, invert, more })
    const next = follow(section, more)
    if (next.length) return void go([...steps, { written, sections: next }])
    open = false
    onfill(written, begun)
  }
</script>

<IconButton
  plain
  bind:element={button}
  icon="CaretDown"
  label={t(titles[part])}
  aria-haspopup="dialog"
  aria-expanded={open}
  onclick={() => (open ? (open = false) : void show())}
/>
<Popup bind:open anchor={button} role="dialog" aria-label={t(titles[part])}>
  <div class="autofill" bind:this={box} tabindex="-1" data-focus-home>
    {#if error}
      <ErrorPanel {error} onretry={() => show(begun)} />
    {:else if !step || !help}
      <p>{t('KIT_Loading')}</p>
    {:else}
      {#if step.written}
        <div class="written">
          {#if steps.length > 1}
            <IconButton
              plain
              icon="ChevronLeft"
              label={t('PARAM_MassEdit_AutoFill_Back')}
              onclick={() => go(steps.slice(0, -1))}
            />
          {/if}
          <code>{step.written}</code>
        </div>
      {/if}
      {#each step.sections as section (section.title)}
        {const place = $derived(`${part}/${steps.length}/${section.title}`)}
        {const invert = $derived(section.canInvert && (ticked[`${place}/!`] ?? false))}
        {const more = $derived(!!section.others && (ticked[`${place}/&&`] ?? false))}
        <section aria-label={t(section.title)}>
          <h3>{t(section.title)}</h3>
          <div class="toggles">
            {#if section.canInvert}
              <Checkbox checked={invert} onchange={(on) => void (ticked[`${place}/!`] = on)}>
                {t('PARAM_MassEdit_AutoFill_InvertSelection')}
              </Checkbox>
            {/if}
            {#if section.others}
              <Checkbox checked={more} onchange={(on) => void (ticked[`${place}/&&`] = on)}>
                {t('PARAM_MassEdit_AutoFill_AddCondition')}
              </Checkbox>
            {/if}
          </div>
          {#each section.entries as entry (entry.name)}
            {const key = $derived(`${place}/${entry.name}`)}
            {const given = $derived(args[key] ?? entry.args.map(() => ''))}
            <AutofillEntry
              {entry}
              {help}
              args={given}
              disabled={!isFilled(entry, given) && t('PARAM_MassEdit_AutoFill_Missing_Arguments')}
              isOperation={section.isOperation}
              onchange={(index, text) => {
                args[key] = given.with(index, text)
              }}
              onchoose={() => choose(section, entry, given, invert, more)}
            />
          {/each}
        </section>
      {/each}
    {/if}
  </div>
</Popup>

<style>
  .autofill {
    width: min(34rem, 90vw);
    padding: 0.4rem 0.6rem;
  }

  .autofill:focus {
    outline: none;
  }

  .written {
    display: flex;
    align-items: center;
    gap: 0.3rem;
  }

  code {
    font-family: var(--kit-mono);
    overflow-wrap: anywhere;
  }

  section + section {
    margin-top: 0.5rem;
    border-top: 1px solid var(--kit-line);
  }

  h3 {
    margin: 0.3rem 0;
    font: inherit;
    font-weight: 600;
  }

  .toggles {
    display: flex;
    flex-wrap: wrap;
    gap: 0.2rem 1rem;
  }

  p {
    margin: 0;
  }
</style>
