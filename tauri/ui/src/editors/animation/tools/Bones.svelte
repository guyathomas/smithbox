<!-- The bones that are worked on, their keys, and the skeleton they are chosen in (`AnimationBonesView.cs`). -->
<script lang="ts">
  import { resource, type ListRow } from '$lib/api'
  import { EmptyState, ErrorPanel, IconButton, Section, t, tooltip, Tree } from '$lib/kit'
  import Header from '../../hkx/ui/Header.svelte'
  import { item } from '../../hkx/ui/menus'
  import { ROOT_MOTION } from '../ui/keys.svelte'
  import { run, useAnimations } from '../ui/shared.svelte'
  import BoneSets from './BoneSets.svelte'
  import Keyed from './Keyed.svelte'

  const animations = useAnimations()
  const { api, state: answer } = animations
  const selected = resource(() => api.call('animation/bones/selected'), { outdated: animations.keysOutdated })
  const bone = $derived(selected.value?.[0])
  const hidden = resource(() => api.call('animation/bones/hidden'), { outdated: animations.keysOutdated })
  const anyHidden = $derived(!!hidden.value?.length)

  let tree = $state<ReturnType<typeof Tree>>()
  let search = $state.raw({ text: '', exact: false })
  const title = $derived(t('ANIM_Bones_Tree_Header'))

  const hide = (bone: number | null, hidden: boolean, below = false) =>
    run(api.call('animation/bones/hide', { bone, below, hidden }))
  /** The root motion is the first row. */
  const boneOf = (row: ListRow) => row.id - 1
</script>

{#snippet line(row: ListRow)}
  {const [name = '', hasKeys, isStill, isHidden] = $derived(row.cells)}
  {#if row.id > 0}
    <IconButton
      plain
      icon={isHidden ? 'EyeSlash' : 'Eye'}
      label={t(isHidden ? 'ANIM_Bones_Show' : 'ANIM_Bones_Hide', name)}
      tip={t('ANIM_Bones_Visibility_TT')}
      onclick={(event) => hide(boneOf(row), !isHidden, event.altKey)}
    />
  {/if}
  <span
    class={['kit-cut', { still: isStill }]}
    {@attach tooltip(
      row.id === 0
        ? { text: t('ANIM_Bones_Root_TT'), wide: true }
        : isStill
          ? { text: t('ANIM_Bones_No_Track'), wide: true }
          : undefined,
    )}
  >
    {name}{hasKeys ? ' *' : ''}
  </span>
{/snippet}

{#if answer.error && !answer.value}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if answer.value && !animations.open}
  <EmptyState title={t('ANIM_Clips_No_Character')} />
{:else if animations.open && selected.value}
  <div class="page">
    {#if bone === undefined}
      <p>{t('ANIM_Bones_None_Selected')}</p>
    {:else}
      <Keyed {animations} {bone} isRoot={bone === ROOT_MOTION} />
    {/if}
    <BoneSets {animations} hasBones={selected.value.some((bone) => bone >= 0)} />
    <Section {title} tip={t('ANIM_Bones_Tree_Header_TT')} fill>
      <Header
        {title}
        start={search}
        cog={() => [
          item('ANIM_Bones_Show_All', () => hide(null, false), {
            tip: t('ANIM_Bones_Show_All_TT'),
            disabled: !anyHidden,
          }),
          item('ANIM_Bones_Hide_All', () => hide(null, true), { tip: t('ANIM_Bones_Hide_All_TT') }),
        ]}
        onsearch={(text, exact) => (search = { text, exact })}
        onleave={() => tree?.focus()}
      >
        <IconButton
          icon="Eye"
          label={t('ANIM_Bones_Show_All')}
          tip={t('ANIM_Bones_Show_All_TT')}
          disabled={!anyHidden}
          onclick={() => hide(null, false)}
        />
        <IconButton
          icon="EyeSlash"
          label={t('ANIM_Bones_Hide_All')}
          tip={t('ANIM_Bones_Hide_All_TT')}
          onclick={() => hide(null, true)}
        />
      </Header>
      <div class="tree">
        <Tree
          bind:this={tree}
          source="animation/bone-tree"
          args={{ filter: search.text, exact: search.exact }}
          label={title}
          row={line}
          active={bone === undefined ? undefined : bone === ROOT_MOTION ? 0 : bone + 1}
          outdated={animations.treeOutdated}
          ontoggle={(row, open) => run(api.call('animation/bones/open', { bone: boneOf(row), open }))}
        >
          {#snippet empty()}<EmptyState title={t('KIT_No_Matches')} />{/snippet}
        </Tree>
      </div>
    </Section>
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    box-sizing: border-box;
    min-height: 100%;
    padding: 0.5rem;
  }

  p {
    margin: 0;
  }

  .tree {
    display: flex;
    flex: 1;
    flex-direction: column;
    height: 22rem;
    min-height: 22rem;
  }

  .still {
    color: var(--kit-muted);
  }
</style>
