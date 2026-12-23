<!-- The params that a search or a report is limited to. None means all. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, Combo, IconButton, t } from '$lib/kit'

  interface Props {
    targets: string[]
    onchange: (targets: string[]) => void
    /** Tooltips. */
    about: string
    reset: string
  }

  let { targets, onchange, about, reset }: Props = $props()

  const api = useProject()

  async function others() {
    const names = await api.call('param/find/params')
    return names.filter((name) => !targets.includes(name)).map((name) => ({ value: name, label: name }))
  }
</script>

<div class="add">
  <Combo
    value=""
    options={others}
    onselect={(name) => onchange([...targets, name])}
    placeholder={t('PARAM_Find_Target_Add')}
    label={t('PARAM_DataFinder_Header_Target_Params')}
    tip={about}
  />
  <Button disabled={!targets.length} tip={reset} onclick={() => onchange([])}>
    {t('PARAM_DataFinder_Action_Reset_Param_Target')}
  </Button>
</div>
{#if targets.length}
  <ul>
    {#each targets as name (name)}
      <li>
        <span class="kit-cut">{name}</span>
        <IconButton
          plain
          icon="Times"
          label={t('PARAM_Find_Target_Remove', name)}
          onclick={() => onchange(targets.filter((other) => other !== name))}
        />
      </li>
    {/each}
  </ul>
{/if}

<style>
  .add {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 0.3rem;
  }

  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    max-width: 100%;
    padding-left: 0.4rem;
    border: 1px solid var(--kit-line);
  }
</style>
