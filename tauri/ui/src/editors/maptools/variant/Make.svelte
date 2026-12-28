<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity'
  import { resource, useProject } from '$lib/api'
  import { Button, Checkbox, Dialog, ErrorPanel, Section, t, TextField } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type { Report, Texture } from '../../../bindings/ed-maptools/variant'

  let {
    open = $bindable(),
    asset,
    view,
    created,
  }: {
    open: boolean
    asset: string
    view: number | null
    created: (report: Report, rows: boolean, source: string) => void
  } = $props()
  const api = useProject()
  const l = (key: string, ...args: unknown[]) => t('MAP_AssetVariant_' + key, ...args)
  const prefs = settingsOf([
    'MapEditor_AssetVariant_Swap_Parts',
    'MapEditor_AssetVariant_Copy_Param_Rows',
    'MapEditor_AssetVariant_Use_Project_Group',
    'MapEditor_AssetVariant_Project_Group',
  ])
  const settings = $derived(prefs.values)
  const canGroup = $derived(asset.length !== 5)
  const group = $derived(
    canGroup && settings.MapEditor_AssetVariant_Use_Project_Group
      ? (settings.MapEditor_AssetVariant_Project_Group ?? 900)
      : null,
  )
  let requested = $state<string | null>(null)
  const initialized = $derived(settings.MapEditor_AssetVariant_Copy_Param_Rows !== undefined)
  const survey = resource(async () => {
    if (!open || !initialized) return null
    return api.startTask('map/variant/plan', { source: asset, target: requested, view, group }).done
  })
  const plan = $derived(!survey.error && !survey.loading ? survey.value : null)
  const object = $derived(plan?.layout === 'Object')
  const materials = new SvelteSet<string>()
  const textures = new SvelteSet<string>()
  const parts = $derived(plan?.parts.reduce((count, g) => count + g.objects.length, 0) ?? 0)
  const rows = $derived(plan?.rows?.filter((r) => r.count > 0) ?? [])
  const copy = $derived(!!rows.length && !!settings.MapEditor_AssetVariant_Copy_Param_Rows)
  const swap = $derived(!!parts && !!settings.MapEditor_AssetVariant_Swap_Parts)
  function toggle(set: SvelteSet<string>, name: string, checked: boolean) {
    if (checked) set.add(name)
    else set.delete(name)
  }
  const selected = $derived(plan?.materials.filter((m) => m.target && materials.has(m.name)) ?? [])
  const used = $derived(
    new Set(selected.flatMap((m) => (object ? m.material_textures : m.containers)).map((name) => name.toLowerCase())),
  )
  function allowed(t: Texture) {
    return !!t.target && (t.in_model || used.has(t.name.toLowerCase()))
  }
  const picked = $derived(
    plan?.textures.filter((t) => allowed(t) && (textures.has(t.name) || (t.own && t.in_model))) ?? [],
  )
  const filenames = $derived([
    ...(plan?.files.map((pair) => pair[1]) ?? []),
    ...(!object
      ? picked.flatMap((t) =>
          t.sources.map((path) =>
            path
              .replace(t.name.slice(0, 6) + '/', t.target!.slice(0, 6) + '/')
              .replace(t.name + '.tpf', t.target! + '.tpf')
              .replace(t.name + '_l.tpf', t.target! + '_l.tpf'),
          ),
        )
      : []),
  ])
  async function apply() {
    if (
      !plan ||
      plan.request.source !== asset.toLowerCase() ||
      plan.request.group !== group ||
      (requested && requested.trim().toLowerCase() !== plan.target)
    )
      return false
    const source = asset
    const rowsCopied = copy
    const result = await api.startTask('map/variant/create', {
      plan,
      materials: selected.map((m) => m.name),
      textures: picked.map((t) => t.name),
      copy_rows: copy,
      swap_parts: swap,
    }).done
    created(result, rowsCopied, source)
    return true
  }
</script>

<Dialog
  bind:open
  title={l('Prompt_Title')}
  apply={l('Confirm')}
  onapply={apply}
  width={45}
  blocked={plan ? false : t('MAP_Variant_Wait')}
>
  <p>{l(/^o/i.test(asset) ? 'Prompt_Object' : 'Prompt', asset)}</p>
  <div class="row">
    <TextField
      label={l('Name_Header')}
      value={requested ?? survey.value?.target ?? ''}
      oncommit={(v) => (requested = v.trim() || null)}
    />
    <Button
      onclick={() => {
        requested = null
        survey.refresh()
      }}
    >
      {l('Suggest')}
    </Button>
  </div>
  {#if canGroup}
    <div class="row">
      <Checkbox
        checked={group !== null}
        onchange={(v) => {
          requested = null
          prefs.set({ MapEditor_AssetVariant_Use_Project_Group: v })
        }}
      >
        {l('Use_Project_Group')}
      </Checkbox>
      {#if group !== null}
        <TextField
          label={t('MAP_Variant_Group')}
          value={String(group)}
          oncommit={(text) => {
            if (!/^\d{1,3}$/.test(text)) throw new Error(t('MAP_Variant_Group_Range'))
            requested = null
            prefs.set({ MapEditor_AssetVariant_Project_Group: Number(text) })
          }}
        />
      {/if}
    </div>
  {/if}
  {#if survey.error}
    <ErrorPanel error={survey.error} onretry={survey.refresh} />
  {:else if plan}
    {#each plan.warnings as warning (warning)}<p role="alert">{warning}</p>{/each}
    {#if plan.materials.length}
      <Section title={l('Materials_Header')}>
        <div class="row">
          <Button
            onclick={() => {
              for (const m of plan.materials) if (m.target) materials.add(m.name)
            }}
          >
            {l('Fork_All')}
          </Button>
          <Button onclick={() => materials.clear()}>{l('Share_All')}</Button>
        </div>
        {#each plan.materials as m (m.name)}
          {#if m.target}
            <Checkbox checked={materials.has(m.name)} onchange={(v) => toggle(materials, m.name, v)}>
              {m.name}
              {materials.has(m.name) ? l('Material_Fork_To', m.target) : l('Material_Shared_Short')}
            </Checkbox>
            <div class="detail">
              {m.shader} · {m.other_users === null ? l('Material_Users_Unknown') : l('Material_Users', m.other_users)}
            </div>
          {:else}
            <div class="detail">{l(object ? 'Material_No_Matbin_Object' : 'Material_No_Matbin', m.name)}</div>
          {/if}
        {/each}
      </Section>
    {/if}
    {#if plan.textures.length}
      <Section title={t('MAP_Variant_Textures')}>
        <div class="row">
          <Button
            onclick={() => {
              for (const t of plan.textures) if (allowed(t)) textures.add(t.name)
            }}
          >
            {l('Fork_Textures')}
          </Button>
          <Button onclick={() => textures.clear()}>{l('Share_Textures')}</Button>
        </div>
        {#each plan.textures as tex (tex.name)}
          {#if tex.own && tex.in_model}
            <div>{l('Texture_Own', tex.name, tex.target)}</div>
          {:else}
            <Checkbox
              checked={allowed(tex) && textures.has(tex.name)}
              disabled={!allowed(tex)}
              onchange={(v) => toggle(textures, tex.name, v)}
            >
              {tex.name} → {tex.target ?? l('Texture_Group_Full')}
            </Checkbox>
          {/if}
          <div class="detail">{tex.names.join(', ')}</div>
        {/each}
      </Section>
    {/if}
    <Section title={l('Options_Header')}>
      <Checkbox
        checked={copy}
        disabled={!rows.length}
        onchange={(v) => prefs.set({ MapEditor_AssetVariant_Copy_Param_Rows: v })}
      >
        {l('Copy_Param_Rows')}
      </Checkbox>
      {#if rows.length}<div class="detail">{rows.map((r) => r.name + ' × ' + r.count).join(', ')}</div>{/if}
      {#if parts}
        <Checkbox checked={swap} onchange={(v) => prefs.set({ MapEditor_AssetVariant_Swap_Parts: v })}>
          {l('Swap_Parts', parts)}
        </Checkbox>
      {/if}
    </Section>
    <Section title={l('Files_Header')}>
      {#each filenames as filename (filename)}<div><code>{filename}</code></div>{/each}
      <p>{l('Files_Note')}</p>
    </Section>
  {:else}
    <p>{t('MAP_Variant_Wait')}</p>
  {/if}
</Dialog>

<style>
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
    margin: 0.35rem 0;
  }
  .detail {
    color: var(--kit-muted);
    font-size: 0.9em;
    margin: 0.2rem 0 0.5rem 0.6rem;
    overflow-wrap: anywhere;
  }
  code {
    overflow-wrap: anywhere;
  }
</style>
