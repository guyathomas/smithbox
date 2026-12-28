<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Combo, EmptyState, ErrorPanel, NumberField, Section, TextField, t } from '$lib/kit'
  import type { ListKind, ListPage, Revision } from '../../../bindings/ed-maptools/lists'
  import { run, useMaps } from '../../map/ui/shared.svelte'
  import { confirm, integer, l } from './actions'
  import Content from './Content.svelte'

  let { kind }: { kind: ListKind } = $props()
  const { api } = useMaps()
  const result = resource(() => api.call('map/lists/files', { kind }), {
    outdated: (e) => (e.kind === 'files-changed' || e.kind === 'doc-changed') && e.project === api.id,
  })
  const files = $derived(result.value ?? [])
  const options = $derived(
    files.map((f) => ({
      value: f.path,
      label:
        (kind === 'Load' ? f.path : f.name) +
        (f.mission_name ? ' · ' + f.mission_name : '') +
        (f.dirty ? ' *' : '') +
        (f.map ? ' · ' + f.map : ''),
    })),
  )
  const revisions = $derived(
    files.flatMap((f) => (f.dirty && f.doc !== null && f.version !== null ? [{ doc: f.doc, version: f.version }] : [])),
  )
  let current = $state('')
  let doc = $state<number | null>(null)
  let revision = $state.raw<ListPage | null>(null)
  let newName = $state('')
  let busy = $state(false)
  let raw = $state(false)
  const target = $derived(revision && revision.doc === doc ? { doc: revision.doc, version: revision.version } : null)
  let child = $state<ReturnType<typeof Content>>()

  async function open(path: string) {
    if (busy || raw) return
    busy = true
    try {
      const id = await api.startTask('map/lists/open', { kind, path }).done
      current = path
      doc = id
      newName = ''
      result.refresh()
    } finally {
      busy = false
    }
  }
  async function create(from: Revision | null) {
    if (busy || raw) return
    busy = true
    try {
      const newDoc = await api.call(
        'map/lists/create',
        kind === 'Entry' && from
          ? { Entry: { source: from, name: newName.trim() } }
          : { Threads: { mission: integer(newName, 0, 9999), template: doc } },
      )
      const entries = await api.call('map/lists/files', { kind })
      current = entries.find((f) => f.doc === newDoc)?.path ?? ''
      doc = newDoc
      newName = ''
      result.refresh()
    } finally {
      busy = false
    }
  }
  async function save(snapshot: Revision) {
    busy = true
    try {
      const report = await api.startTask('map/lists/save', snapshot).done
      if (report.failed.length) throw new Error(report.failed.map((f) => f.error.message).join('\n'))
      child?.refresh()
      result.refresh()
    } finally {
      busy = false
    }
  }
  async function group(discard: boolean) {
    const args = { kind, revisions }
    const selected = doc
    const close = discard && revision?.new && revisions.some((r) => r.doc === selected)
    if (busy || raw || !revisions.length) return
    busy = true
    try {
      if (discard) {
        if (!(await confirm(t('MAPLST_Revert_All', revisions.length), t('MAPLST_Revert_All_TT')))) return
        await api.call('map/lists/revert-kind', args)
      } else {
        const report = await api.startTask('map/lists/save-kind', args).done
        if (report.failed.length) throw new Error(report.failed.map((f) => f.error.message).join('\n'))
      }
      if (close && doc === selected) {
        doc = null
        current = ''
        revision = null
      } else child?.refresh()
    } finally {
      result.refresh()
      busy = false
    }
  }
  async function revert(snapshot: Revision) {
    const discard = revision?.new
    const path = current
    if (!(await confirm(l('Revert'), l('RevertDetail', path)))) return
    await api.call('map/lists/revert', snapshot)
    if (doc === snapshot.doc && discard) {
      doc = null
      current = ''
      revision = null
    } else child?.refresh()
    result.refresh()
  }
</script>

<div class="file-tool">
  <Section title={l(kind)}>
    {#if result.error}
      <ErrorPanel error={result.error} onretry={result.refresh} />
    {:else if files.length}
      <Combo
        label={l('File')}
        value={current}
        {options}
        onselect={open}
        disabled={busy || raw}
        placeholder={l('Choose')}
      />
      {#if revisions.length}
        <div class="bar">
          <Button disabled={busy || raw} onclick={() => run(group(false))}>
            {t('MAPLST_Save_All', revisions.length)}
          </Button>
          <Button disabled={busy || raw} onclick={() => run(group(true))}>
            {t('MAPLST_Revert_All', revisions.length)}
          </Button>
        </div>
      {/if}
      {#if current}
        <small>{current}</small>
        <div class="bar">
          <Button
            primary
            disabled={!target || !revision?.dirty || busy || raw}
            onclick={() => target && run(save(target))}
          >
            {l('Save')}
          </Button>
          <Button disabled={!target || !revision?.dirty || busy || raw} onclick={() => target && run(revert(target))}>
            {l('Revert')}
          </Button>
        </div>
      {/if}
    {:else if !result.loading}<EmptyState title={l('NoFiles')} />{/if}
    {#if kind === 'Entry' && target}
      <div class="bar">
        <TextField
          label={l('ListName')}
          value={newName}
          disabled={busy}
          oncommit={(v) => (newName = v)}
          placeholder="e3002960"
        />
        <Button disabled={busy} onclick={() => run(create(target))}>{l('Copy')}</Button>
      </div>
    {:else if kind === 'Threads'}
      <div class="bar">
        <NumberField
          label={l('Mission')}
          value={newName}
          disabled={busy}
          oncommit={(v) => (newName = v)}
          placeholder="0000"
        />
        <Button disabled={busy} onclick={() => run(create(null))}>{l('NewMission')}</Button>
      </div>
    {/if}
  </Section>
  {#if doc !== null}
    {#key doc}
      <Content {doc} {kind} bind:this={child} bind:raw update={(page) => (revision = page)} />
    {/key}
  {/if}
</div>

<style>
  .file-tool {
    display: grid;
    gap: 6px;
    min-width: 0;
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-block: 5px;
    align-items: center;
  }
  small {
    display: block;
    color: var(--kit-muted);
    overflow-wrap: anywhere;
    padding-block: 4px;
  }
</style>
