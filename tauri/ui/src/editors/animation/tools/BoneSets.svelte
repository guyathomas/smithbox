<!-- Groups of bones with a name, to select them again (`AnimationSelectionSets.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ContextMenu, Section, t, TextField, tooltip, type MenuItem } from '$lib/kit'
  import type { BoneSet, BoneSetEdit } from '../../../bindings/ed-animation/keying'
  import { item } from '../../hkx/ui/menus'
  import NameDialog from '../../tae/ui/NameDialog.svelte'
  import { run, type Animations } from '../ui/shared.svelte'

  interface Props {
    animations: Animations
    /** Whether any are selected that could be a set. */
    hasBones: boolean
  }
  const { animations, hasBones }: Props = $props()
  const { api } = $derived(animations)

  const sets = resource(() => api.call('animation/bone-sets'), { outdated: (event) => animations.keysOutdated(event) })
  let name = $state('')
  let renaming = $state.raw<{ set: number; name: string }>()

  const edit = (edit: BoneSetEdit) => api.call('animation/bone-sets/edit', edit)
  async function add() {
    await edit({ kind: 'Add', name: name.trim() })
    name = ''
  }

  function menu(event: MouseEvent): MenuItem[] {
    const set = Number((event.target as Element).closest<HTMLElement>('[data-set]')?.dataset.set ?? NaN)
    const found = sets.value?.[set]
    if (!found) return []
    return [
      { heading: found.name },
      item('ANIM_Sets_Update', () => run(edit({ kind: 'Update', set })), { disabled: !hasBones }),
      item('ANIM_Sets_Rename', () => (renaming = { set, name: found.name })),
      item('ANIM_Sets_Remove', () => run(edit({ kind: 'Remove', set }))),
    ]
  }
  const tip = ({ names }: BoneSet) => ({ text: t('ANIM_Sets_Set_TT', names.join(', ')), wide: true })
</script>

{#if sets.value}
  {const title = $derived(t('ANIM_Sets_Header', sets.value.length))}
  <Section {title}>
    {#if sets.value.length}
      <ContextMenu items={menu} label={title}>
        <div class="sets">
          {#each sets.value as set, at (at)}
            <button
              type="button"
              data-set={at}
              onclick={({ ctrlKey, metaKey }) =>
                run(api.call('animation/bone-sets/select', { set: at, add: ctrlKey || metaKey }))}
              {@attach tooltip(tip(set))}
            >
              {set.name}
            </button>
          {/each}
        </div>
      </ContextMenu>
    {:else}
      <p>{t('ANIM_Sets_None')}</p>
    {/if}
    <div class="line">
      <TextField
        value={name}
        label={t('ANIM_Sets_New_Hint')}
        placeholder={t('ANIM_Sets_New_Hint')}
        oncommit={(text) => void (name = text)}
      />
      <Button tip={t('ANIM_Sets_Add_TT')} disabled={!name.trim() || !hasBones} onclick={() => run(add())}>
        {t('ANIM_Sets_Add')}
      </Button>
      <Button tip={t('ANIM_Sets_Defaults_TT')} onclick={() => run(edit({ kind: 'Reset' }))}>
        {t('ANIM_Sets_Defaults')}
      </Button>
    </div>
  </Section>
{/if}

{#if renaming}
  {const { set, name } = $derived(renaming)}
  <NameDialog
    title={t('ANIM_Sets_Rename')}
    text={t('ANIM_Poses_Name')}
    tip={t('ANIM_Sets_New_Hint')}
    value={name}
    apply={t('ANIM_Sets_Rename')}
    check={async (text) => ({ refusal: text.trim() ? null : t('ANIM_Sets_New_Hint'), isSame: text.trim() === name })}
    onapply={(text) => edit({ kind: 'Rename', set, name: text.trim() })}
    onclose={() => (renaming = undefined)}
  />
{/if}

<style>
  .sets,
  .line {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .sets button {
    padding: 0.1rem 0.5rem;
    border: 1px solid var(--ImGui_Border);
    background: var(--ImGui_Button);
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  .sets button:hover {
    background: var(--ImGui_ButtonHovered);
  }

  .line > :global(:first-child) {
    flex: 1 1 8rem;
    min-width: 0;
  }

  p {
    margin: 0;
    color: var(--kit-muted);
  }
</style>
