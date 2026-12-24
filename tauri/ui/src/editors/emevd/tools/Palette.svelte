<!-- Palette: every instruction of the game, by class. A double click inserts one after the selected blocks, and a drag onto the
     blocks where it is let go (`EmevdPaletteTool.cs`). -->
<script lang="ts">
  import { drag, ErrorPanel, SearchField, Section, t, tooltip } from '$lib/kit'
  import type { EmevdClass, EmevdInstruction } from '../../../bindings/ed-emevd/emevd_core'
  import { isMatch } from '../ui/format'
  import { run, useCatalog, useEmevd } from '../ui/shared.svelte'
  import { formsOf } from './state.svelte'
  import Tool from './Tool.svelte'

  const emevd = useEmevd()
  const { api, view } = emevd
  const forms = $derived(formsOf(api.id, view.view))
  const filter = $derived(forms.palette)
  const catalog = useCatalog(api)
  const title = $derived(t('EMEVD_PaletteTool_Instructions_Header'))

  const shown = $derived.by(() => {
    const { text, exact } = filter
    if (!catalog.value || !text.trim()) return catalog.value?.classes ?? []
    const isShown = ({ name, key }: EmevdInstruction) => isMatch(text, exact, [key, name])
    return catalog.value.classes
      .map((of): EmevdClass => ({ ...of, instructions: of.instructions.filter(isShown) }))
      .filter(({ instructions }) => instructions.length > 0)
  })
  const isOpen = (bank: number) => !!filter.text.trim() || forms.open.has(bank)
  const toggle = (bank: number, open: boolean) => {
    // The search opens all of them, which says nothing about the user
    if (filter.text.trim()) return
    if (open) forms.open.add(bank)
    else forms.open.delete(bank)
  }

  function insert(bank: number, id: number) {
    if (emevd.panel && emevd.panel.event !== null) {
      run(api.call('emevd/selection/insert', { view: view.view, bank, id }))
    }
  }
</script>

<Tool hint={t('EMEVD_PaletteTool_Hint')}>
  {#if catalog.error}<ErrorPanel error={catalog.error} compact onretry={catalog.refresh} />{/if}
  {#if catalog.value && !catalog.value.classes.length}<p>{t('EMEVD_PaletteTool_No_Layouts')}</p>{/if}
  {#if emevd.panel?.event === null}<p>{t('EMEVD_PaletteTool_No_Event')}</p>{/if}
  <Section {title} tip={t('EMEVD_PaletteTool_Instructions_Header_TT')} fill>
    <SearchField
      value={filter.text}
      exact={filter.exact}
      onfilter={(text, exact) => void Object.assign(filter, { text, exact })}
      label={title}
    />
    <div class="all">
      {#each shown as { bank, name, instructions } (bank)}
        <details open={isOpen(bank)} ontoggle={(event) => toggle(bank, event.currentTarget.open)}>
          <summary>{name}</summary>
          {#if isOpen(bank)}
            {#each instructions as { id, key, name, confidence, uses } (id)}
              <button
                type="button"
                ondblclick={() => insert(bank, id)}
                onkeydown={(event) => {
                  if (event.key !== 'Enter' || event.repeat) return
                  event.preventDefault()
                  insert(bank, id)
                }}
                {@attach drag({ data: () => ({ data: { instruction: { bank, id } }, label: name }) })}
                {@attach tooltip(t('EMEVD_PaletteTool_Item_TT', key, confidence ?? '', uses))}
              >
                <span class="kit-cut">{name} <span class="key">{key}</span></span>
              </button>
            {/each}
          {/if}
        </details>
      {/each}
    </div>
  </Section>
</Tool>

<style>
  .all {
    flex: 1 0 16rem;
    min-height: 0;
    overflow: auto;
    user-select: none;
  }

  summary {
    padding: 0.1rem 0.2rem;
    cursor: default;
  }

  button {
    display: flex;
    width: 100%;
    padding: 0.05rem 0.3rem 0.05rem 1.2rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }

  button:hover {
    background: var(--ImGui_Selection);
  }

  .key {
    color: var(--kit-muted);
  }
</style>
