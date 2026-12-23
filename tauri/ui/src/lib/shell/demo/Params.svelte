<script lang="ts">
  import { SearchField, Toolbar } from '$lib/kit'

  const names = [
    'AtkParam_Npc',
    'AtkParam_Pc',
    'Bullet',
    'EquipParamGoods',
    'EquipParamWeapon',
    'NpcParam',
    'SpEffectParam',
  ]
  let chosen = $state('NpcParam')
</script>

<Toolbar label="Params"><SearchField value="" onfilter={() => {}} exact={false} /></Toolbar>
<div class="list">
  {#each names as name (name)}
    <button type="button" class={{ chosen: name === chosen }} onclick={() => (chosen = name)}>{name}</button>
  {/each}
</div>

<style>
  .list {
    flex: 1;
    overflow: auto;
  }

  button {
    display: block;
    width: 100%;
    height: var(--kit-row);
    padding: 0 0.5rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
  }

  button:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .chosen {
    background: var(--ImGui_Selection);
  }
</style>
