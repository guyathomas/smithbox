<script lang="ts">
  import { ApiError, ProjectScope } from '$lib/api'
  import {
    Alias,
    Button,
    Checkbox,
    ColorField,
    Combo,
    confirm,
    ContextMenu,
    Dialog,
    drag,
    drop,
    EmptyState,
    ErrorPanel,
    HelpButton,
    Icon,
    icons,
    IconButton,
    look,
    Menu,
    MenuBar,
    NumberField,
    Progress,
    SearchField,
    Select,
    setLook,
    setTheme,
    Splitter,
    Table,
    Tabs,
    TextArea,
    TextField,
    Toolbar,
    Tooltip,
    Tree,
    VanillaMark,
    VirtualList,
    type Color,
    type IconName,
    type MenuItem,
  } from '..'
  import { themes } from './assets'
  import Section from './Section.svelte'

  let { toggle }: { toggle: (id: number, open: boolean) => void } = $props()

  const themeNames = ['', ...Object.keys(themes)]
  let theme = $state('')
  let scale = $state('1')

  let name = $state('Wandering Noble')
  let level = $state('120')
  let note = $state('First line\nSecond line')
  let on = $state(true)
  let faction = $state('2')
  let color = $state<Color>({ r: 0.85, g: 0.45, b: 0.2, a: 0.8 })
  let filter = $state('')
  let exact = $state(false)
  let page = $state('one')
  let dialog = $state(false)
  let draft = $state('')
  let log = $state('')
  let order = $state(['Alpha', 'Beta', 'Gamma', 'Delta'])
  let iconFilter = $state('')

  const factions = ['None', 'Ally', 'Enemy', 'Boss'].map((label, at) => ({ value: String(at), label }))
  const many = Array.from({ length: 2000 }, (_, at) => ({ value: String(at), label: `${at}: Behaviour ${at * 7}` }))
  const fields = [
    ['hp', 'Health', '1200', '1000'],
    ['atk', 'Attack', '85', '85'],
    ['def', 'Defence', '40', '44'],
  ]
  const shownIcons = $derived(
    (Object.keys(icons) as IconName[]).filter((name) => name.toLowerCase().includes(iconFilter.toLowerCase())),
  )

  const number = (text: string) => {
    if (!/^-?\d+$/.test(text)) {
      throw new ApiError({ code: 'Invalid', message: `"${text}" is not a whole number.`, details: null })
    }
    level = text
  }

  const items = (): MenuItem[] => [
    { label: 'Duplicate', icon: 'Clone', shortcut: 'Ctrl+D', onselect: () => (log = 'Duplicate') },
    { label: 'Copy', icon: 'FilesO', shortcut: 'Ctrl+C', onselect: () => (log = 'Copy') },
    { label: 'Paste', icon: 'Clipboard', disabled: 'Nothing has been copied.' },
    '-',
    { heading: 'Show' },
    { label: 'Show aliases', checked: on, onselect: () => (on = !on) },
    { label: 'Move to', items: [{ label: 'Top', onselect: () => (log = 'Top') }, { label: 'Bottom' }] },
    '-',
    { label: 'Delete', icon: 'TrashO', danger: true, shortcut: 'Del', onselect: () => (log = 'Delete') },
  ]
</script>

<MenuBar
  label="Main menu"
  menus={[
    { label: 'File', items },
    { label: 'Edit', items },
    { label: 'Help', items: [{ label: 'About' }] },
  ]}
/>

<ProjectScope project={1}>
  <main>
    <header>
      <span class="setting">
        Theme
        <Select
          label="Theme"
          value={theme}
          options={themeNames.map((value) => ({ value, label: value || 'Default' }))}
          onselect={(value) => {
            theme = value
            setTheme(themes[value] ?? {})
          }}
        />
      </span>
      <span class="setting">
        Scale
        <Select
          label="Scale"
          value={scale}
          options={['0.8', '1', '1.25', '1.5', '2'].map((value) => ({ value, label: value }))}
          onselect={(value) => {
            scale = value
            setLook({ Interface_UI_Scale: Number(value) })
          }}
        />
      </span>
      <Checkbox
        checked={look.Interface_Vanilla_Highlight}
        onchange={(value) => setLook({ Interface_Vanilla_Highlight: value })}
      >
        Vanilla colours
      </Checkbox>
      <output>{log}</output>
    </header>

    <div class="grid">
      <Section title="VirtualList, 100,000 rows">
        <Toolbar label="Rows">
          <Menu icon="Cogs" label="Options" {items} />
          <SearchField value={filter} {exact} onfilter={(text, only) => ((filter = text), (exact = only))} />
          <IconButton icon="Eye" label="Show names" pressed={on} onclick={() => (on = !on)} />
        </Toolbar>
        <div class="tall">
          <VirtualList
            source="npcs"
            args={{ filter }}
            label="Rows"
            menu={items}
            drag={(row) => ({ data: row.id, label: row.cells[0]! })}
            over={(_, row, where) => !!row && where !== 'into'}
            ondrop={(data, row, where) => (log = `${data} ${where} ${row?.cells[0]}`)}
            onactivate={(row) => (log = `Open ${row.cells[0]}`)}
          >
            {#snippet empty()}<EmptyState title="No rows" text="Clear the search to see all rows." />{/snippet}
          </VirtualList>
        </div>
      </Section>

      <Section title="Tree">
        <div class="tall"><Tree source="tree" label="Files" ontoggle={(row, open) => toggle(row.id, open)} /></div>
      </Section>

      <Section title="Fields">
        <div class="form">
          <span>TextField</span>
          <TextField value={name} label="Name" oncommit={(text) => (name = text)} />
          <span>NumberField</span>
          <NumberField
            value={level}
            label="Level"
            oncommit={async (text) => number(text)}
            onstep={(steps, _, phase) => {
              log = `${steps} ${phase}`
              if (phase === 'done') level = String(Number(level) + steps)
            }}
          />
          <span>With an error</span>
          <TextField value="abc" label="Wrong" error={'"abc" is not a number.'} />
          <span>Multiple values</span>
          <TextField value="" mixed tone="multiple" label="Mixed" />
          <span>Tones</span>
          <span class="line">
            <TextField value="vanilla" tone="vanilla" label="Vanilla" />
            <TextField value="conflict" tone="conflict" label="Conflict" />
            <TextField value="compare" tone="compare" label="Compare" />
          </span>
          <span>Disabled</span>
          <TextField value="Can't be changed" disabled label="Disabled" />
          <span>TextArea</span>
          <TextArea value={note} label="Note" rows={3} oncommit={(text) => (note = text)} />
          <span>Select</span>
          <Select value={faction} options={factions} label="Faction" onselect={(value) => (faction = value)} />
          <span>Combo</span>
          <Combo value={faction} options={many} label="Behaviour" onselect={(value) => (faction = value)} />
          <span>ColorField</span>
          <ColorField value={color} alpha label="Tint" oncommit={(value) => (color = value)} />
          <span>Checkbox</span>
          <span class="line">
            <Checkbox checked={on} onchange={(value) => (on = value)}>On</Checkbox>
            <Checkbox checked={false} mixed>Mixed</Checkbox>
            <Checkbox checked disabled="This game has no such option.">Disabled</Checkbox>
          </span>
        </div>
      </Section>

      <Section title="Buttons, dialogs and menus">
        <div class="line wrap">
          <Button onclick={() => (log = 'Pressed')}>Button</Button>
          <Button primary>Primary</Button>
          <Button icon="FloppyO" tip="Saves the open file." shortcut="Ctrl+S">Save</Button>
          <Button disabled="Open a project first.">Disabled</Button>
          <IconButton icon="Refresh" label="Reload" />
          <IconButton icon="EyeSlash" label="Off" pressed={false} />
          <HelpButton title="Help" texts={['What this is for.', 'How to use it.']} />
        </div>
        <div class="line wrap">
          <Button onclick={() => ((draft = name), (dialog = true))}>Dialog...</Button>
          <Button
            onclick={async () => {
              const yes = await confirm({ title: 'Delete', text: 'Delete 3 rows?', accept: 'Delete', danger: true })
              log = yes ? 'Deleted' : 'Kept'
            }}
          >
            Confirm...
          </Button>
          <Menu label="Menu" {items}>Menu</Menu>
          <Tooltip text="A longer explanation that wraps when there is not enough room for it on a single line.">
            Tooltip
          </Tooltip>
        </div>
        <ContextMenu label="Text" items={() => items()}><div class="place">Right click here</div></ContextMenu>
        <div class="line wrap">
          <VanillaMark status="Unchanged">Unchanged</VanillaMark>
          <VanillaMark status="Modified">Modified</VanillaMark>
          <VanillaMark status="Added">Added</VanillaMark>
          <span>c4710 <Alias text="Giant Crab" /></span>
          <span class="narrow"><Alias text="A name that is too long for this place" mode="cut" /></span>
        </div>
        <ul>
          {#each order as item (item)}
            <li
              {@attach drag({ data: () => ({ data: item, label: item }) })}
              {@attach drop({
                over: (data) => typeof data === 'string' && data !== item,
                drop: (data) => {
                  const rest = order.filter((other) => other !== data)
                  rest.splice(order.indexOf(item), 0, data as string)
                  order = rest
                },
              })}
            >
              <Icon name="Bars" />
              {item}
            </li>
          {/each}
        </ul>
      </Section>

      <Section title="Table">
        <Table
          label="Fields"
          columns={[
            { id: 'name', label: 'Field', share: 1.4 },
            { id: 'value', label: 'Value' },
            { id: 'vanilla', label: 'Vanilla' },
          ]}
          count={fields.length}
        >
          {#snippet cell(index, column)}
            {const field = $derived(fields[index]!)}
            {#if column.id === 'name'}<span class="kit-cut">{field[1]}</span>
            {:else if column.id === 'value'}
              <NumberField
                value={field[2]!}
                tone={field[2] === field[3] ? 'default' : 'vanilla'}
                label={field[1]}
              />{:else}{field[3]}{/if}
          {/snippet}
        </Table>
      </Section>

      <Section title="Tabs and Splitter">
        <div class="tall">
          <Tabs
            label="Pages"
            bind:selected={page}
            tabs={[
              { id: 'one', label: 'NpcParam', icon: 'Table', closable: true },
              { id: 'two', label: 'SpEffectParam', marked: true, closable: true },
              { id: 'three', label: 'Settings' },
            ]}
            onclose={(id) => (log = `Close ${id}`)}
          >
            {#snippet children(id)}
              <Splitter label="Size of the list" size={0.35}>
                {#snippet first()}<div class="pad">{id}</div>{/snippet}
                {#snippet second()}
                  <Splitter label="Size of the top" direction="column" min={2}>
                    {#snippet first()}<div class="pad">Top</div>{/snippet}
                    {#snippet second()}<div class="pad">Bottom</div>{/snippet}
                  </Splitter>
                {/snippet}
              </Splitter>
            {/snippet}
          </Tabs>
        </div>
      </Section>

      <Section title="States">
        <Progress value={0.42} label="Loading params" message="NpcParam" oncancel={() => (log = 'Cancelled')} />
        <Progress value={null} label="Reading archives" />
        <ErrorPanel
          title="The params couldn't be loaded"
          error={new ApiError({
            code: 'Io',
            message: 'regulation.bin is open in another program.',
            details: 'sharing violation (os error 32)\n  at regulation.bin',
          })}
          onretry={() => (log = 'Retry')}
        />
        <EmptyState title="No project is open" text="Create one, or open an existing project.json.">
          <Button primary>New project</Button>
          <Button>Open...</Button>
        </EmptyState>
      </Section>

      <Section title="Icon">
        <SearchField value={iconFilter} onfilter={(text) => (iconFilter = text)} tip="Part of the name" />
        <div class="icons">
          {#each shownIcons as name (name)}<Tooltip text={name}><Icon {name} label={name} /></Tooltip>{/each}
        </div>
      </Section>
    </div>
  </main>
</ProjectScope>

<Dialog
  bind:open={dialog}
  title="Rename"
  blocked={draft ? false : 'Enter a name first.'}
  onapply={() => (name = draft)}
  oncancel={() => (log = 'Dialog cancelled')}
>
  <div class="form">
    <span>Name</span>
    <TextField value={draft} label="New name" oncommit={(text) => (draft = text)} />
    <span>Faction</span>
    <Combo value={faction} options={factions} label="New faction" onselect={(value) => (faction = value)} />
  </div>
</Dialog>

<style>
  main {
    padding: 0.8rem;
  }

  header,
  .setting,
  .line {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  header {
    gap: 1.2rem;
    margin-bottom: 0.8rem;
  }

  .setting {
    width: 14rem;
  }

  .line {
    min-width: 0;
  }

  .wrap {
    flex-wrap: wrap;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(27rem, 1fr));
    align-items: start;
    gap: 0.8rem;
  }

  .tall {
    display: flex;
    height: 20rem;
  }

  .form {
    display: grid;
    grid-template-columns: 8rem minmax(0, 1fr);
    align-items: center;
    gap: 0.35rem 0.6rem;
  }

  .place {
    padding: 0.6rem;
    border: 1px dashed var(--kit-line);
  }

  .narrow {
    display: flex;
    width: 9rem;
  }

  .pad {
    padding: 0.5rem;
  }

  ul {
    display: flex;
    gap: 0.4rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    padding: 0.15rem 0.5rem;
    border: 1px solid var(--kit-line);
  }

  .icons {
    display: grid;
    grid-template-columns: repeat(auto-fill, 2rem);
    height: 10rem;
    overflow: auto;
    font-size: 1.1rem;
  }
</style>
