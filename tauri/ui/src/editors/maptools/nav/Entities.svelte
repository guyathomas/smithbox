<script lang="ts">
  import { Button, Checkbox, NumberField, parse, Section } from '$lib/kit'
  import type { NvmAction } from '../../../bindings/ed-maptools/nav'
  import { c, tip, type Panel } from './state.svelte'
  const { page, send, update }: Panel = $props()
  const data = $derived(page.nvm)
  const inspector = $derived(page.inspector)
  const item = $derived(inspector && page.items[inspector.pick.face.entry])
  const entity = $derived(data && data.entity != null && data.entities[data.entity])
  const editing = $derived(page.display.mode === 'Entity')
  const picking = $derived(page.display.mode === 'Pick')
  const act = (edit: NvmAction) => send({ kind: 'Nvm', edit })
  const id = (value: string) => parse(value, { min: -2147483648, max: 2147483647, perUnit: 1 })
  let newId = $state(0)
</script>

<Section title={c('Nvm_Entities_Room_Header')} tip={tip('Nvm_Entities_Room_Header')}>
  <Button
    primary={picking}
    tip={tip('Nvm_Pick')}
    onclick={() => update({ shown: true, mode: picking ? 'Off' : 'Pick' })}
  >
    {c('Nvm_Pick_' + (picking ? 'Stop' : 'Start'))}
  </Button>
  <p>{item?.label ?? c('Nvm_Entities_Pick_First')}</p>
</Section>
{#if item && data}
  <Section title={c('Nvm_Entities_Header')} tip={tip('Nvm_Entities_Header')}>
    <div class="items">
      {#each data.entities as [eid, count], i}
        <Button
          plain
          primary={data.entity === i}
          onclick={() => act({ kind: 'ChooseEntity', entity: data?.entity === i ? null : i })}
        >
          {c('Nvm_Entity_Row', eid, count)}
        </Button>
      {:else}
        <p>{c('Nvm_Entities_None')}</p>
      {/each}
    </div>
  </Section>
  <Section title={c('Nvm_Entity_New_Header')} tip={tip('Nvm_Entity_New_Header')}>
    <div class="line">
      <NumberField label={c('Nvm_Entity_New_Id_TT')} value={String(newId)} oncommit={(v) => (newId = id(v))} />
      <Button tip={tip('Nvm_Entity_New')} onclick={() => act({ kind: 'AddEntity', id: newId })}>
        {c('Nvm_Entity_New')}
      </Button>
    </div>
  </Section>
  {#if entity}
    <Section title={c('Nvm_Entity_Selected_Header')} tip={tip('Nvm_Entity_Selected_Header')}>
      <NumberField
        label={c('Nvm_Entity_Id_TT')}
        value={String(entity[0])}
        target={data.entity}
        oncommit={(v, target) => target === data?.entity && act({ kind: 'SetEntity', id: id(v) })}
      />
      <Checkbox
        checked={data.remove}
        tip={tip('Nvm_Entity_Remove_Clicked')}
        onchange={(remove) => act({ kind: 'Membership', remove })}
      >
        {c('Nvm_Entity_Remove_Clicked')}
      </Checkbox>
      <div class="actions">
        <Button
          primary={editing}
          tip={tip('Nvm_Entity_Edit')}
          onclick={() => update({ shown: true, mode: editing ? 'Off' : 'Entity' })}
        >
          {c('Nvm_Entity_Edit_' + (editing ? 'Stop' : 'Start'))}
        </Button>
        <Button tip={tip('Nvm_Entity_Delete')} onclick={() => act({ kind: 'DeleteEntity' })}>
          {c('Nvm_Entity_Delete')}
        </Button>
      </div>
    </Section>
  {/if}
{/if}
