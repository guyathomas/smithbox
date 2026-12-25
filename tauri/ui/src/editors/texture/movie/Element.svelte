<!-- The selected instance and the character that it shows (`MovieView.Panels.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Checkbox, EmptyState, ErrorPanel, Menu, RangeField, Section, Select, t, TextArea, TextField } from '$lib/kit'
  import type { MovieCharacterFields, MovieEdit } from '../../../bindings/ed-texture/movies'
  import { isChanged } from '../ui/shared.svelte'
  import Field from './Field.svelte'
  import { useFound } from './found.svelte'
  import Frames from './Frames.svelte'
  import Labels from './Labels.svelte'
  import MovieAnswer from './MovieAnswer.svelte'
  import type { SceneNode } from './scene'
  import { useMovie } from './shared.svelte'

  type Of<K extends MovieCharacterFields['kind']> = Extract<MovieCharacterFields, { kind: K }>

  const movie = useMovie()
  const { api, look } = movie
  const node = $derived(movie.selected)
  const title = $derived(t('TEXVIEW_Movie_Properties_Header'))

  const details = resource(
    async () => {
      const [selected, doc, frames] = [node, movie.doc, look.frames]
      if (!selected || doc === undefined) return undefined
      const args = { movie: doc, frames, instance: selected.path }
      const found = await api.call('texture/movie/instance', args)
      return found && { ...found, key: selected.key, doc }
    },
    { outdated: (event, value) => isChanged(event, api.id, value ? [value.doc] : []) },
  )
  const about = $derived(details.value && details.value.key === node?.key ? details.value : undefined)
  const character = $derived(about?.character ?? undefined)
  const file = $derived(character?.kind === 'Image' ? character.file : undefined)
  const found = useFound(() => (file ? [file] : []))

  let hasColor = $state(false)
  let hasShape = $state(false)

  const FREE = { min: -1e6, max: 1e6 }
  const CHANNELS = ['Red', 'Green', 'Blue', 'Alpha']
  const ALIGNS = ['Left', 'Right', 'Center', 'Justify']

  const notesOf = (node: SceneNode) =>
    !about
      ? []
      : [
          node.clipDepth !== null && t('TEXVIEW_Movie_Note_Mask', node.clipDepth),
          node.hidden && t('TEXVIEW_Movie_Note_Hidden'),
          about.filters.length > 0 && t('TEXVIEW_Movie_Note_Filters', about.filters.join(', ')),
          about.blendMode !== null && t('TEXVIEW_Movie_Note_Blend', about.blendMode),
          about.className !== null && t('TEXVIEW_Movie_Note_Class', about.className),
        ].filter((note) => note !== false)
  const boundsOf = ({ worldBounds }: SceneNode) => {
    if (!worldBounds) return '-'
    const [left, top, right, bottom] = worldBounds
    const short = (value: number) => Math.round(value * 10) / 10
    return `${short(left)}, ${short(top)}  ${short(right - left)} x ${short(bottom - top)}`
  }
  const round = (value: number, by: number) => Math.round(value * by) / by
</script>

{#snippet number(
  node: SceneNode,
  label: string,
  tip: string | undefined,
  value: number,
  digits: number,
  toEdit: (value: number) => MovieEdit,
  range: { min: number; max: number } = FREE,
)}
  <Field {label} {tip}>
    <RangeField
      value={round(value, 10 ** digits)}
      range={{ ...range, perUnit: 10 ** digits, step: digits > 2 ? 0.01 : 1 }}
      bare
      {label}
      onchange={(value) => movie.edit(node, toEdit(value))}
    />
  </Field>
{/snippet}

{#snippet textFields(node: SceneNode, text: Of<'Text'>)}
  {const tip = $derived(t('TEXVIEW_Movie_Field_Text_Bounds_TT'))}
  {const alignLabel = $derived(t('TEXVIEW_Movie_Field_Align'))}
  {const colorLabel = $derived(t('TEXVIEW_Movie_Field_Text_Color'))}
  {const textLabel = $derived(t('TEXVIEW_Movie_Field_Initial_Text'))}
  <Section title={t('TEXVIEW_Movie_Section_Text')}>
    <p>{t('TEXVIEW_Movie_Text_Info')}</p>
    <div class="fields">
      {@render number(node, t('TEXVIEW_Movie_Field_Left'), tip, text.left, 2, (value) => ({ kind: 'TextLeft', value }))}
      {@render number(node, t('TEXVIEW_Movie_Field_Top'), tip, text.top, 2, (value) => ({ kind: 'TextTop', value }))}
      {@render number(
        node,
        t('TEXVIEW_Movie_Field_Width'),
        tip,
        text.width,
        2,
        (value) => ({ kind: 'TextWidth', value }),
        { min: 0, max: 1e6 },
      )}
      {@render number(
        node,
        t('TEXVIEW_Movie_Field_Height'),
        tip,
        text.height,
        2,
        (value) => ({ kind: 'TextHeight', value }),
        { min: 0, max: 1e6 },
      )}
      {#if text.fontHeight !== null}
        {@render number(
          node,
          t('TEXVIEW_Movie_Field_Font_Height'),
          t('TEXVIEW_Movie_Field_Font_Height_TT'),
          text.fontHeight,
          2,
          (value) => ({ kind: 'FontHeight', value }),
          { min: 0, max: 3276 },
        )}
      {/if}
      {#if text.align !== null}
        <Field label={alignLabel}>
          <Select
            value={`${text.align}`}
            label={alignLabel}
            options={ALIGNS.map((align, index) => ({ value: `${index}`, label: t(`TEXVIEW_Movie_Align_${align}`) }))}
            onselect={(value) => movie.edit(node, { kind: 'Align', value: Number(value) })}
          />
        </Field>
      {/if}
      {#if text.color !== null}
        <Field label={colorLabel} tip={t('TEXVIEW_Movie_Field_Text_Color_TT')}>
          <TextField
            value={text.color}
            target={{ path: node.path }}
            label={colorLabel}
            oncommit={(value, node) => movie.edit(node, { kind: 'TextColor', value })}
          />
        </Field>
      {/if}
      <Field label={textLabel} tip={t('TEXVIEW_Movie_Field_Initial_Text_TT')}>
        <TextArea
          value={text.text}
          target={{ path: node.path }}
          label={textLabel}
          oncommit={(value, node) => movie.edit(node, { kind: 'InitialText', value })}
        />
      </Field>
      <Field label={t('TEXVIEW_Movie_Field_Font')}>{text.font ?? '-'}</Field>
    </div>
  </Section>
{/snippet}

{#snippet imageFields(node: SceneNode, image: Of<'Image'>)}
  {const label = $derived(t('TEXVIEW_Movie_Field_File_Name'))}
  {const info = $derived(found.get(image.file))}
  <Section title={t('TEXVIEW_Movie_Section_Image')}>
    <p>{t('TEXVIEW_Movie_Image_Info')}</p>
    <div class="fields">
      <Field {label} tip={t('TEXVIEW_Movie_Field_File_Name_TT')}>
        <TextField
          value={image.file}
          target={{ path: node.path }}
          {label}
          oncommit={(value, node) => movie.edit(node, { kind: 'ImageFile', value })}
        />
      </Field>
      <Field label={t('TEXVIEW_Movie_Field_Size')}>{image.width} x {image.height}</Field>
      <Field label={t('TEXVIEW_Movie_Field_Source')}>
        {info?.source ?? t(info === null ? 'TEXVIEW_Movie_Image_Missing' : 'TEXVIEW_Movie_Image_Loading')}
      </Field>
    </div>
  </Section>
{/snippet}

{#snippet spriteFields({ id, frames, uses, labels }: Of<'Sprite'>)}
  <Section title={t('TEXVIEW_Movie_Section_Sprite')}>
    <p>{t('TEXVIEW_Movie_Sprite_Info', id, frames, uses)}</p>
    {#if frames > 1}
      <Frames
        frame={look.frames.sprites[id] ?? 0}
        count={frames}
        {labels}
        tip={t('TEXVIEW_Movie_Sprite_Frame_TT')}
        onshow={(frame) => look.setSprite(id, frame)}
      />
    {/if}
  </Section>
  <Labels {movie} {labels} />
{/snippet}

<div class="page">
  <MovieAnswer {movie}>
    {#snippet children(scene)}
      <div class="top">
        <Menu
          icon="Cogs"
          label={t('TEXVIEW_List_Options', title)}
          items={() => [
            {
              label: t('TEXVIEW_Movie_Allow_Rename'),
              tip: t('TEXVIEW_Movie_Allow_Rename_TT'),
              checked: look.allowRename,
              onselect: () => void (look.allowRename = !look.allowRename),
            },
          ]}
        />
        {#if look.allowRename}<span class="warning">{t('TEXVIEW_Movie_Allow_Rename_Warning')}</span>{/if}
      </div>
      {#if !node}
        <EmptyState title={t('TEXVIEW_Movie_No_Selection')} />
        <Labels {movie} labels={scene.labels} />
      {:else if about}
        {const nameLabel = $derived(t('TEXVIEW_Movie_Field_Name'))}
        {const notes = $derived(notesOf(node))}
        {const tip = $derived(t('TEXVIEW_Movie_Field_Keyframe_TT'))}
        {#key node.key}
          <Section title={t('TEXVIEW_Movie_Section_Instance')}>
            <div class="fields">
              <Field label={nameLabel} tip={t('TEXVIEW_Movie_Field_Name_TT')}>
                {#if look.allowRename}
                  <TextField
                    value={node.name ?? ''}
                    target={{ path: node.path }}
                    label={nameLabel}
                    oncommit={(value, node) => movie.edit(node, { kind: 'Name', value })}
                  />
                {:else}{node.name || t('TEXVIEW_Movie_Unnamed')}{/if}
              </Field>
              <Field label={t('TEXVIEW_Movie_Field_Path')} tip={t('TEXVIEW_Movie_Path_TT')}>
                <span class="path">{about.path}</span>
              </Field>
              <Field label={t('TEXVIEW_Movie_Field_Depth')}>{node.depth}</Field>
              <Field label={t('TEXVIEW_Movie_Field_Character')}>
                {about.shows ?? t('TEXVIEW_Movie_Missing_Character')} ({node.character})
              </Field>
              <Field label={t('TEXVIEW_Movie_Field_Timeline')} tip={t('TEXVIEW_Movie_Field_Timeline_TT')}>
                {#if about.sprite === 0}{t('TEXVIEW_Movie_Root_Timeline')}{:else if about.spriteUses > 1}<span
                    class="warning"
                  >
                    {t('TEXVIEW_Movie_Shared_Timeline', about.sprite, about.spriteUses)}
                  </span>{:else}{t('TEXVIEW_Movie_Sprite_Timeline', about.sprite)}{/if}
              </Field>
              {#if notes.length}
                <Field label={t('TEXVIEW_Movie_Field_Notes')} tip={t('TEXVIEW_Movie_Field_Notes_TT')}>
                  {notes.join('\n')}
                </Field>
              {/if}
            </div>
          </Section>
          <Section title={t('TEXVIEW_Movie_Section_Transform')}>
            {#if node.keyframes > 1}
              <p>{t('TEXVIEW_Movie_Track_Info', node.keyframes)}</p>
              <Checkbox
                checked={look.wholeTrack}
                tip={t('TEXVIEW_Movie_Move_Whole_Track_TT')}
                onchange={(on) => void (look.wholeTrack = on)}
              >
                {t('TEXVIEW_Movie_Move_Whole_Track')}
              </Checkbox>
            {/if}
            <div class="fields">
              {@render number(
                node,
                t('TEXVIEW_Movie_Field_X'),
                t('TEXVIEW_Movie_Field_XY_TT'),
                node.local[4],
                2,
                (value) => ({ kind: 'X', value, whole: look.wholeTrack }),
              )}
              {@render number(
                node,
                t('TEXVIEW_Movie_Field_Y'),
                t('TEXVIEW_Movie_Field_XY_TT'),
                node.local[5],
                2,
                (value) => ({ kind: 'Y', value, whole: look.wholeTrack }),
              )}
              {@render number(node, t('TEXVIEW_Movie_Field_Scale_X'), tip, about.scale[0], 4, (value) => ({
                kind: 'ScaleX',
                value,
              }))}
              {@render number(node, t('TEXVIEW_Movie_Field_Scale_Y'), tip, about.scale[1], 4, (value) => ({
                kind: 'ScaleY',
                value,
              }))}
              {@render number(node, t('TEXVIEW_Movie_Field_Rotation'), tip, about.rotation, 2, (value) => ({
                kind: 'Rotation',
                value,
              }))}
              <Field label={t('TEXVIEW_Movie_Field_World')} tip={t('TEXVIEW_Movie_Field_World_TT')}>
                {boundsOf(node)}
              </Field>
            </div>
          </Section>
          <Section title={t('TEXVIEW_Movie_Section_Color')} bind:open={hasColor}>
            {#if hasColor}
              <p>{t('TEXVIEW_Movie_Color_Info')}</p>
              <div class="fields">
                {#each CHANNELS as name, channel (name)}
                  {@render number(
                    node,
                    t(`TEXVIEW_Movie_Field_${name}_Mult`),
                    undefined,
                    about.multiply[channel]!,
                    0,
                    (value) => ({ kind: 'Multiply', channel, value }),
                    { min: -4096, max: 4096 },
                  )}
                {/each}
                {#each CHANNELS as name, channel (name)}
                  {@render number(
                    node,
                    t(`TEXVIEW_Movie_Field_${name}_Add`),
                    undefined,
                    about.add[channel]!,
                    0,
                    (value) => ({ kind: 'Add', channel, value }),
                    { min: -255, max: 255 },
                  )}
                {/each}
              </div>{/if}
          </Section>
          {#if character?.kind === 'Sprite'}
            {@render spriteFields(character)}
          {:else if character?.kind === 'Text'}
            {@render textFields(node, character)}
          {:else if character?.kind === 'Image'}
            {@render imageFields(node, character)}
          {:else if character?.kind === 'Shape'}
            <Section title={t('TEXVIEW_Movie_Section_Shape')} bind:open={hasShape}>
              {#if hasShape}
                <p>
                  {t('TEXVIEW_Movie_Shape_Info', character.version, character.fill ?? '-', character.file ?? '')}
                </p>{/if}
            </Section>
          {/if}
        {/key}
      {:else if details.error}
        <ErrorPanel error={details.error} onretry={details.refresh} />
      {/if}
    {/snippet}
  </MovieAnswer>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    height: 100%;
    padding: 0.3rem;
    overflow: auto;
  }

  .top {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .fields {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem 0.6rem;
  }

  .path {
    user-select: text;
  }

  p {
    margin: 0;
  }
</style>
