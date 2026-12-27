<script lang="ts">
  import {
    Button,
    ContextMenu,
    Dialog,
    IconButton,
    Menu,
    MenuBar,
    Splitter,
    Table,
    Tabs,
    TextField,
    type MenuItem,
    type TableSort,
  } from '..'

  interface Props {
    onapply?: (draft: string) => unknown
    oncancel?: () => void
    onselect?: (what: string) => void
  }

  let { onapply, oncancel, onselect }: Props = $props()

  let open = $state(false)
  let draft = $state('')
  let checked = $state(false)
  let page = $state('a')

  const items = (): MenuItem[] => [
    { label: 'Copy', onselect: () => onselect?.('Copy') },
    { label: 'Paste', disabled: 'Nothing to paste.', onselect: () => onselect?.('Paste') },
    '-',
    { label: 'Aliases', checked, onselect: () => (checked = !checked) },
    { label: 'More', items: [{ label: 'Inner', onselect: () => onselect?.('Inner') }] },
  ]

  let sort = $state.raw<TableSort>()
</script>

<Button onclick={() => (open = true)}>Open</Button>
<Button disabled="Not now." onclick={() => onselect?.('disabled')}>Blocked</Button>
<IconButton icon="Eye" label="Show" pressed={checked} onclick={() => (checked = !checked)} />
<Menu label="Actions" {items} />
<MenuBar
  label="Main"
  menus={[
    { label: 'File', items },
    { label: 'Edit', items: [{ label: 'Undo' }] },
  ]}
/>
<ContextMenu label="Here" {items}><p>Place</p></ContextMenu>

<Dialog
  bind:open
  title="Rename"
  blocked={draft ? false : 'A name is missing.'}
  onapply={() => onapply?.(draft)}
  {oncancel}
>
  <TextField value={draft} label="Name" oncommit={(text) => (draft = text)} />
  <TextField value="" label="Second" />
</Dialog>

<Tabs
  label="Pages"
  bind:selected={page}
  tabs={[
    { id: 'a', label: 'A' },
    { id: 'b', label: 'B', closable: true },
    { id: 'c', label: 'C' },
  ]}
  onclose={(id) => onselect?.(`close ${id}`)}
>
  {#snippet children(id)}Page {id}{/snippet}
</Tabs>

<div style="width: 400px; height: 60px">
  <Splitter label="Bar" min={1}>
    {#snippet first()}one{/snippet}
    {#snippet second()}two{/snippet}
  </Splitter>
</div>
<div style="width: 402px">
  <Table
    label="Table"
    columns={[
      { id: 'x', label: 'X' },
      { id: 'y', label: 'Y' },
    ]}
    count={2}
    onresized={(shares) => onselect?.(JSON.stringify(shares))}
  >
    {#snippet cell(index, column)}{column.id}{index}{/snippet}
  </Table>
  <Table
    label="Sorted table"
    columns={[
      { id: 'x', label: 'Sorted X' },
      { id: 'y', label: 'Sorted Y' },
    ]}
    count={1}
    {sort}
    onsort={(now) => {
      sort = now
      onselect?.(JSON.stringify(now))
    }}
  >
    {#snippet cell(index, column)}sorted {column.id}{index}{/snippet}
  </Table>
</div>
