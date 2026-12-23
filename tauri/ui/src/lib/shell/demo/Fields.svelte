<script lang="ts">
  import { Button, NumberField, TextField } from '$lib/kit'

  let name = $state('Soldier of the old kingdom')
  let hp = $state('1200')
  let broken = $state(false)
  const values = $derived.by(() => {
    if (broken) throw new Error('The field "behaviorVariationId" has no type')
    return [
      ['resistCorrectId', '100'],
      ['npcType', '0'],
      ['moveType', '3'],
      ['turnVelocity', '240'],
    ]
  })
</script>

<div class="fields">
  <span>Name</span>
  <TextField label="Name" value={name} oncommit={(text) => void (name = text)} />
  <span>hp</span>
  <NumberField label="hp" value={hp} oncommit={(text) => void (hp = text)} />
  {#each values as [label, value] (label)}
    <span>{label}</span>
    <NumberField {label} value={value!} oncommit={() => {}} />
  {/each}
</div>
<div class="end"><Button onclick={() => (broken = true)}>Break this panel</Button></div>

<style>
  .fields {
    display: grid;
    grid-template-columns: minmax(6rem, 14rem) 1fr;
    gap: 0.15rem 0.6rem;
    align-items: center;
    padding: 0.4rem 0.6rem;
  }

  .end {
    padding: 0.6rem;
  }
</style>
