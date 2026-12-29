<script lang="ts">
  import { useProject } from '$lib/api'
  import { Section, t } from '$lib/kit'
  import { sharedOf } from '../ui/shared.svelte'
  import Display from './Display.svelte'
  import { display, groups } from './display'
  const options = display()
  const shared = sharedOf(useProject().id)
</script>

<div class="configuration">
  {#each groups as group (group)}
    <Section title={t(group)} tip={group === groups[3] ? t('ANIM_Compare_Menu_TT') : undefined}>
      <Display {group} {options} missing={shared.viewport?.picture?.comparisonMissing ?? false} />
    </Section>
  {/each}
</div>

<style>
  .configuration {
    height: 100%;
    overflow: auto;
    box-sizing: border-box;
    padding: 0.4rem;
  }
</style>
