# Port map, part 2: Texture, FX, FaceGen, Projectile, utilities, formats

Continues [map-visual.md](map-visual.md) (shared rules in its §1, work packages in §4). Paths are relative to each editor's
folder in `src/Smithbox.Program/Editors`.

## 1. Texture Viewer

### 1.1 Data, saving, undo

`TextureBank` (Data/TextureBank.cs) holds `Entries` (binders and loose TPF), `PackedEntries` (tpfbhd + tpfbdt),
`ShoeboxEntries` (`Locator.ShoeboxFiles`; DS3 and BB have no layouts in the game, so bundled ones come from
`Assets/Shoebox`, "icon_preview") and `Movies` (.gfx). Match entries by **path**, never by name: the same name exists in
`/menu/hi` and `/menu/low`.

- Save rewrites only the edited TPFs in the re-read binder; loose TPF directly; BXF as a pair. After a save, scene textures
  and icon previews refresh.
- **Copy to Project**: the vanilla file into the mod folder. **Copy As**: same folder and extensions, inner files carrying
  the old stem are renamed; not for tpfbhd; names may not contain `\ / : * ? " < > | .`.
- Only PC TPFs are editable (`TextureFormats.IsEditable`); console textures are headerized for display and export.
- Undo per view: `TextureActions` (bytes, format, name, list), `TpfActions` (list), `LayoutActions` (XML text before/after),
  `MovieTagChangeAction` (tag bytes before/after). Cell edits write pixels into the sheet (`TextureCellPatcher`), and only
  the touched BC blocks may change.

**Format byte** of a new or re-encoded texture (`SuggestFormatByte`): that of a texture in the same TPF with the same DXGI
format, else:

| DXGI | Byte | | DXGI | Byte |
|---|---|---|---|---|
| BC1 (71, 72) | 0 | | BC6H (95, 96) | 100; DS1R 37 |
| BC2 (74, 75) | 3 | | BC7 (98, 99) | 102; DS1R 38 |
| BC3 (77, 78) | 5 | | RGBA8 (28, 29) | 105; DES, DS1, DS1R 10 |
| BC4 (80) | 103; DES, DS1, DS1R 24 | | BGRA8 (87, 91) | 9 |
| BC5 (83) | 104; DS1R 36 | | RGBA16F (10) | 22 |

Legacy headers must spell BC4/BC5 as `ATI1`/`ATI2` (DirectXTex writes `BC4U`/`BC5U`; the C# renames). A source DDS already in
the wanted form is passed through byte for byte.

### 1.2 Categories (GUI/TexContainerList.cs from line 598)

| Game | Tabs and folders (P = from PackedEntries) |
|---|---|
| DES | /chr /obj /parts /map /other /menu /sfx /font /facegen /item |
| DS1, DS1R | /chr /obj /parts /map /other /menu /sfx /font, Map Textures P |
| DS2, DS2S | /model/chr, /model/object, /model/parts (each with /model_lq/..), /menu, /sfx, Map Textures P (/model/map, /model_lq/map) |
| BB | /chr /obj /parts /menu /sfx, Map Textures P |
| DS3 | /chr /obj /parts /map /other /menu /sfx /font /adhoc, Map Textures P |
| SDT | /chr /obj /parts /map /menu /sfx /font, Map Textures P |
| ER | /chr /asset /parts /map /menu /other /sfx, HD Icons P (`solo`), Map Tiles P (`maptile`) |
| AC6 | as ER without tiles, plus Map Textures P and Terms of Service P (`_tos_`) |
| NR | /chr /asset /parts /map /menu /other /sfx, HD Icons P |
| DB, DB_NT | /chr /asset /parts /map /menugf /other /sfx |

### 1.3 Features by file

| Feature | File |
|---|---|
| Menus, panels (Properties, Layout), options | TextureViewerScreen.cs, GUI/TexEditorView.cs |
| Container list: categories, Movies tab, filter, aliases, vanilla status, Copy to Project, Copy As, Export (all TPFs, all textures), copy path/name/alias | GUI/TexContainerList.cs |
| TPF list: add from files, replace matching from a folder, paste, add/duplicate/rename/delete TPF | GUI/TexInternalFileList.cs, Framework/TpfCommands.cs |
| Texture list: export, replace, copy, paste, duplicate, rename, delete | GUI/TexTextureFileList.cs, TexNamePrompt.cs |
| Viewer: zoom, pan, reset zoom, cell pick | GUI/TexDisplayViewport.cs, Framework/TexViewerZoom.cs |
| Properties: size, format, mips, type, flags; cell info | GUI/TexProperties.cs |
| Tools: Export, Import, Scaleform Configuration, Item Icon Injector, Scaleform Reloader | GUI/TexToolView.cs, Tools/* |
| Export to DDS, PNG, BMP, TGA, TIFF, JPEG, WEBP; container folder option; confirmation | Tools/TextureExport.cs, TextureExportModal.cs, Utils/TexUtils.cs |
| Import: replace, add, match a folder, replace cells, insert images as cells, sync to the low twin, grow the sheet, resize; format, mips, header choice | Tools/TextureImport.cs, Utils/TextureEncoder.cs |
| Shortcuts: export, reset zoom, usual edit keys | Framework/TexShortcuts.cs |
| Vanilla comparison | Data/TextureVanillaCompare.cs |

### 1.4 Layout editor (shoebox atlases)

`Renderer/Texture Manager/Shoebox`: `LayoutDocument` edits the layout XML **as text**, so untouched text stays byte for
byte (do not go through an XML writer); `ShoeboxLayoutContainer` finds layouts and sheets; `IconIndex` maps
(prefix, id) to a cell for the Param Editor. GUI/LayoutEditor.Window.cs: create layout, cell table, snap, grid, Add Next
Slot, fill from selection, skip occupied, replace cell image, checks, Used By, copy to the low twin.
GUI/LayoutEditor.Overlay.cs: draw, drag, resize on the image. `Utils/LayoutGeometry.cs` is pure (free slot search, grid).
`Framework/IconUsage.cs`: param rows that show a cell, with the lookup order of the icon index (an earlier sheet with the
same id hides a later one; AC6 tries weapon prefixes in order). Low sheets are not indexed.

### 1.5 GFX mode (`/menu/*.gfx`)

`MovieScene` evaluates the display list (root frame, one frame per sprite id). SWF has no tweens: moving an animated element
moves every keyframe of its track ("Move whole track"). Units are twips (20 per pixel). `MovieImages` resolves
DefineExternalImage2 names: a layout cell with the same stem on the sheet named by `imagePath`, hi before low, else a
texture of that name in the menu TPFs (DS3, BB). Instance names and frame labels are read-only unless unlocked, because the
game looks them up. Panels: display list, images, stage, properties (Movie/MovieView*.cs).

- `<project>/.smithbox/Project/Scaleform Configuration.json`: `{"Version":1,"Placeholders":[{"Placeholder","Substitute"}]}`;
  `*` wildcard, exact beats pattern, then most literal characters wins.
- Item Icon Injector: an icon page is a 1000-frame sprite, icon = page * 1000 + frame. Adds a DefineExternalImage2
  `MENU_ItemIcon_NNNNN.tga` and shows it at the depth holding that frame's icon; can also add the cell and grow the sheet.
- Scaleform Reloader (ER, AC6): `Assets/Scaleform Reloader/<GAME>/<exe version>.json`. Ported from gfx-reloader (MIT,
  lugia19), keep the notice. Writes hooks into the game (x64 assembled with Iced, detours, thread suspension).

### 1.6 Verify

Codec: DDS decode against the C# pixels for each format, encode by PSNR (BC output will not match DirectXTex byte for
byte), and an exact check that cell patching leaves untouched blocks alone. Core: save a TPF binder with one edit against
the C# output. Layout: golden XML text from `LayoutDocument` edits, plus `LayoutGeometry` unit tests. GFX: MovieScene lists
as JSON from the C#, and `ItemIconPages` output bytes (it depends only on SoulsFormats). UI and reloader: manual.

## 2. FX Editor

### 2.1 Formats and the neutral model

| Games | Format class | Extension | Binder |
|---|---|---|---|
| DS3, SDT, ER, AC6, NR | FXR v4/v5 (`FXR`) | .fxr | BND4 |
| DES, DS2, DS2S | DLSE (`FFXDLSE`) | .ffx | BND3 (big-endian, DCX_EDGE) in DES, else BND4 |
| DS1, DS1R | FXR1 | .ffx | BND3 in DS1, else BND4 |
| BB | FXR v2, read by FXR1 | .fxr | BND4 |

`Model/FxModel.cs` is the interface all windows use: IFxEffect, IFxState, IFxTransition, IFxExpression, IFxNode, IFxAction,
IFxPacked, IFxSnapshot; node kinds Root, Proxy, LevelsOfDetail, Basic, NodeEmitter, Unknown, Container (BB 141-148), Roots
(FXR1 node 134). Adapters (`FxrModel`, `FfxModel`, `Fxr1Model`) keep one wrapper per file object so identity works for
selection and undo; in Rust use stable node ids in an arena instead. Names and types come from
`Assets/FXR/fxr_schema.json` and `ffx_schema.json` (1.3 MB each; load once in the backend, send per-action pieces).

### 2.2 Bank and saving

- `FxBank` indexes `Locator.SfxFiles` in the background on first focus. Effects are read lazily from kept packed copies. The
  id is the number in the file name (`f{id:D9}` in FXR3). DLSE binders can hold different versions of one id.
- Resources: textures `s<id>[_type].tpf`, models `s<id>.flver`, animations `s<id>.anibnd`.
- Saving an effect writes every binder that holds it, one save at a time (`SaveGuarded`). SDT also calls
  `RebuildReferences`.
- ER, AC6, NR: `.ffxreslist` gains `s{id:D5}_{type}.tif` and `s{id:D5}.sib` lines (CRLF); lines are only appended.
- DLSE resource sets gain missing ids at the end. DES and DS2: an uncompressed twin (`x.ffxbnd` beside `x.ffxbnd.dcx`) is
  written too. DS2: `.sfxparam` tables (sfxp v5, 64-byte records; sfxd v1, 8-byte; `sfx9999[_Append]`) stay in step.
- New files are numbered as the binder already does (`FfxBinders.IdScheme`: EffectId, Position, Ranges); FXR3 uses contiguous
  ids, with lists from 400000. Deleting closes the gap.
- Imported resources wait in memory and are written in the same pass.
- Undo is per view. FXR3 edits are object actions, DLSE/FXR1 *structure* edits are snapshots of the whole file's bytes
  (FxDlseStructureAction, FxFxr1StructureAction). `FxData.EditVersion` goes up on every edit; "Reload Effect" clears every
  view's undo. Live edits (`FxLiveEdit`) apply a value while dragging outside the undo stack and take it back before commit.

### 2.3 Features by file

| Feature | File |
|---|---|
| File: Save, Save All Modified, Reload Effect, autosave. Edit: undo, Duplicate/Delete Node. View: curve editor, tools | FxEditorScreen.cs |
| Effect List: ids, aliases, favourites, status and problem filters, scan, start, Copy ID, Duplicate, Binders, Delete, Change ID (and proxies pointing at it), Revert, Compare (vanilla, two selected, any), Used By, Edit Alias, Import | GUI/FxEffectList.cs, FxEffectListDialogs.cs |
| Project Check | Framework/FxProjectCheck.cs |
| Effect Tree FXR3: states, conditions, nodes, configs; copy, cut, paste after/as child, move, templates, Solo, Frame, notes, open/inline/extract proxies, preview a state | GUI/FxEffectTree.cs |
| Effect Tree DLSE and FXR1: states, exits, actions, calls | GUI/FxEffectTree.Dlse.cs, .Fxr1.cs |
| Inspector: typed fields, colours, properties, modifiers, conditions; resource browse and import | GUI/FxInspector.cs, .Resources.cs |
| Curve Editor: keys, interpolation, loop, colour curves | GUI/FxCurveEditor.cs, Curves/FxCurveOps.cs |
| Tools: Search (value, range, changed only), References, Resources | Tools/FxSearchTool.cs, FxReferencesTool.cs, FxResourcesTool.cs |
| Preview: play, loop, speed, motion, wind, display toggles, terminate | Tools/FxPreviewTool.cs, Framework/FxPlayback.cs |
| Viewport: particles, shapes, axes, lights, models, screen effects, lens flares | Viewport/*, Runtime/* |
| FX Merge: from project, mod folder, binder, loose files or a full mod; Mine/Theirs/New ID; removals; add binders | Tools/Merge/* |
| FX Reloader: loaded effects, playing count, reload, reload modified, restart weapon and SpEffect effects, reload world, quit out, history, vanilla | Tools/FxReloaderTool.cs, FxReloader.cs, FxRestart.cs |
| Playback for the Cutscene, Time Act, Projectile, Map and Lua editors | Display/FxCuePlayer.cs, FxDisplay.cs, FxPreload.cs, FxDisplayHost.cs |

FX Reloader games: DS3, SDT, ER, AC6, NR. FxRestart sets `EquipParamWeapon.residentSfxId_1..4` and `SpEffectParam.vfxId*` to
-1 in the running game for 200 ms and puts them back, found with the Param Reloader's offsets.

### 2.4 Project files

- `<project>/.smithbox/Project/FX/Favorites.json`: a sorted list of ids.
- `FX/Notes/<stem>.json`: child-index path (`"0/2/1"`) to note text. Written after a save; the old file moves to
  `.archive/{stem}_{yyyyMMdd_HHmmss}.json`.
- `FX/Templates/<game>/<name>.fxr` (with `.archive`): an effect whose root holds the node as its only child.
- `FX/References.json`: cache of the TAE and MSB scan.

### 2.5 Runtime

`FxEffectDef` is the runtime definition, built from FXR3 directly or by `FfxEffectDefBuilder` from the older formats (its header
comment lists the action map and marks provisional choices). `FxRuntime` simulates nodes, emitters, forces and states;
`FxAppearances`, `FxBillboard` (600, 603, 604, 607, 608), `FxGpuParticles`, `FxLensFlare`. Runtime has no Veldrid
dependency, so it can be a pure crate. Decide early where it runs: in Rust with instance buffers sent to the page, or as WASM
beside the renderer; WASM avoids per-frame IPC. Shaders: `Assets/Shaders/FxBillboard.{vert,frag}`.

The editor conditions comment saying the older formats have no structure editing or preview is out of date: the code has both.

### 2.6 Verify

- Model: C# generator that dumps each neutral model as JSON, applies structure edits, and writes the bytes.
- Core: `FfxBinders` and `FxBinderOps` are free of editor dependencies; compare saved binders exactly.
- Edits: `FxCurveOps`, `FxClone`, `FxCompare` fixtures; apply and undo gives the first bytes.
- Runtime: only needs SoulsFormats and FxModel, so a generator can link it. Random values come from its own `FxRandom` and
  seed hashes (no System.Random): port both exactly, then compare particle positions per fixed step within 1e-4.
- Merge: `FxMerge` is editor-free; compare plans and results.
- UI, viewport, reloader: manual.

## 3. FaceGen Editor

- No data of its own. It edits rows of the Param Editor's primary bank through the Param Editor's action manager and is
  saved with the params (Save Params).
- Params: `FaceParam` (BB onwards, 61 slider bytes) and `FaceGenParam` (DES, DS1, and an old copy in BB, DS3, SDT: 50 modes,
  coefficient = b * 20 / 255 - 10). The kind is decided by the number of `face(Geo|Tex)DataNN` fields: 50 or fewer means
  modes. Characters point to faces with `npcPlayerFaceGenId`. `FaceRangeParam` row 1 is the minimum, row 2 the maximum.
  Creator captions come from `CharMakeMenuTopParam`.
- Assets: `Assets/FACEGEN/{BB,DES,DS1,DS1R,DS3,ER,SDT}.json` (slider tables). Game file `/facegen/facegen.fgbnd[.dcx]` or
  `/facegen/FaceGen.fgbnd[.dcx]`: `si.ctl`, `face.egm`, `eye.egm`, `face.egt`, `face.bmp`. NR has no fgbnd, so no shape there.
- `FaceGenSolver` (642 lines, pure): Build (sliders to coefficients) and Fit (the reverse). Slider ids: 10 age, 20 gender, 30
  caricature, 1NN shape, 2NN texture. It follows FaceSouls (MIT, lexlayer93): keep the notice.
- Face files `*.face.json`: `{"Format":"Smithbox FaceGen Face","Version":1,Name,Game,Param,SourceId,Saved,GeometryBasis,
  Fields,Values,Shape,Texture}`, nulls left out. Shared library `<base>/Data/Faces`, project library
  `<project>/.smithbox/Faces`; a taken name becomes `stem (n).face.json`.

| Feature | File |
|---|---|
| Menus, frame face/body, camera angle, turntable | FaceGenEditorScreen.cs, Framework/FaceGenMenu.cs |
| Face list: usage filter, duplicate (with offset), delete, copy id | GUI/FaceListView.cs |
| Properties: sliders grouped like the creator, colours, parts, raw fields | GUI/FacePropertiesView.cs, Framework/FaceGenLayout.cs, FaceGenEdits.cs |
| References (who wears it), Assign to Characters | GUI/FaceReferencesView.cs, FaceAssignDialog.cs |
| Randomise: around current or from neutral, strength, parts, colours, locks, seed, variations | Tools/FaceGenRandomiseTool.cs, Framework/FaceRandomiser.cs |
| Library: save, export, shared/project, import shape, colours, parts, other; as a new face; converts between games by Fit | Tools/FaceGenLibraryTool.cs, Framework/FaceFile.cs, FaceImport.cs |
| Check: missing faces, parts without a model, odd hidden sliders, unused faces | Tools/FaceGenCheckTool.cs, Framework/FaceCheck.cs |
| Viewport: EGM + F2TR + TRI morph, hair/skin/eye tint, EGT texture, body, equipment | GUI/FaceViewportWindow.cs, Framework/FaceMorpher.cs, FaceTinter.cs, FaceTextureBuilder.cs |
| Character Preview, Animation, Viewport Filters tools | GUI/FaceGenToolWindow.cs, Tools/* |

`FaceMorpher` writes vertex buffers of the C# renderer directly (`VertexIndexBufferAllocator`); in the port compute the
morphed positions in the backend or a shader and update the mesh through S:view.

Verify: `FaceGenSolver` links into a generator (Build and Fit values to 1e-5, stored bytes exactly); `FaceImport` plans and
face JSON from the C#; EGT texture pixels exactly; the viewport by hand.

## 4. Projectile Editor

Also works on Param Editor rows and undo. Bullets `BULLET_PARAM_ST` / `BULLET_PARAM`, spells `MAGIC_PARAM_ST` / `SPELL_PARAM`,
attacks `AtkParam_Pc` or `AtkParam_Npc` ("Prefer Enemy Attacks", with fallback); spell bullets in "Bullet" or "BulletParam".

- `Simulation/BulletDefinition.cs` maps each game's field names to one definition (the per-game knowledge is here).
  `ProjectileSimulation.cs` (1,303 lines) steps launch, homing, gravity, range, hits, child bullets, with a seeded random. Its
  enums mirror game values (launchConditionType, sfxPostureType, EmittePosType, consumeType): keep the numbers.
- UI: list with bullets, spells and row actions (GUI/ProjectileListView.cs); properties, marking fields used by the simulation
  (ProjectilePropertiesView.cs); viewport with debug lines, effects and overlays (ProjectileViewportWindow.cs,
  ProjectileViewportControls.cs, Framework/ProjectileDebugLines.cs, ProjectileEffects.cs); playback: play, pause, stop, frame
  step, loop, auto-play on selection (Tools/ProjectilePlaybackTool.cs); Simulation Filters: Range Up effect, reroll,
  ground, wall, target (ProjectileSimulationFiltersTool.cs, ProjectileSimulationSettings.cs).
- Effects show only in the FXR3 games.

Verify: run the C# simulation over synthetic definitions and compare positions per tick. It uses `new Random(settings.Seed)`:
port .NET's seeded generator (the subtractive one that a seed selects) or record its values in the fixture.

## 5. Utilities

**Character** (used only by the Scale Character tool; DS3, BB, SDT, ER, AC6, NR). In place or as a new character id.

- `CharacterCopy`: chrbnd, anibnds, behbnd, `/action/script/{id}.hks`, sound and effect banks, renamed inside (binder names,
  Havok strings, TAE id and names; `.compendium` handled). ER Wwise banks store FNV-1 of `cs_cXXXX` at BKHD + 12; BB
  `.fev/.itl` names are replaced at equal length, `.fsb` files are copied unchanged. ER's TAE id is 200000 + the character number.
- `CharacterScale`: every FLVER, skeleton reference pose, clip translation and root motion (exactly by stored ranges where the
  compression allows, else re-encoded), ragdoll, cloth (`ClothFrame`), behavior character files, TAE distance fields.
  `HavokFieldScale` holds each Havok field's power of length. Mass scales with s^3, inertia with s^5, or inertia only s^2.
- `CharacterParamScale`: NpcParam body fields, attack radii, lock camera, AI spacing, through the Param Editor.
- Writes are per binder and can be cancelled between binders. Needs clip decode/encode (S:havok).
- Verify: plans (`CharacterScalePlan`, `CharacterCopyPlan`) and scaled files from the C# on a small synthetic character;
  FNV-1 and rename unit tests. Real characters by hand.

**Fbx**: own binary and ASCII reader and binary writer, scene layer, animation export and import, Euler conversions. Used by
the Animation Editor (`AnimationFbxTool`) and `Utilities/Havok/HavokInterchange`, not by the editors here. Verify: read what the
C# wrote and the reverse; compare node trees; binary writer bytes exactly.

## 6. Missing formats

In `src/Andre/SoulsFormats/SoulsFormats/Formats`. Not in any Rust crate.

| Format | Lines | Notes |
|---|---|---|
| FXR/ | 2,837 | v4 and v5; section tables with offsets, pools and shared references; SDT reference lists |
| FFXDLSE/ | 3,550 | class streams with a class-name table; many small classes |
| FXR1/ | 7,238 | pointer-linked nodes and a relocation table; 32- and 64-bit, BB v2; ActionData records by type |
| GFX/ | 1,680 | SWF tags; keep unknown tags as raw bytes; `Tag.SetBytes`; bit-packed RECT and MATRIX |
| FaceGen/ | 997 | CTL, EGM, EGT, TRI, helpers |
| F2TR.cs | 349 | flver2tri vertex map |
| CLM2, GRASS, EDGE, ACB, HKXPWV | 176, 305, 189, 682, 452 | EDGE, GRASS and ACB are also needed by the Map area |

GX lists are already in `sb-assets`; only decoding with `GX_Item_Descriptors.json` is left (`visual-model-ui-props`).

## 7. Depends on Windows, native libraries or a running game

| Part | C# | Port |
|---|---|---|
| Material, FX, Scaleform reloaders, FxRestart | GameLink (`src/Smithbox.Program/Memory`): process memory, AOB scan, remote threads, injected code. Hidden or marked unsupported without an offsets file for the exe version | `windows` crate behind `cfg(windows)`; keep the UI and show "not supported" elsewhere |
| BC6H/BC7 encoding | DirectXTex (native), D3D11 compute when present, CPU quick mode otherwise | pure Rust or ISPC encoder; same formats and headers, different block bytes |
| DDS decoding, image files | Pfim, DirectXTex, ImageSharp | a BC decoder crate and `image` |
| Oodle | DLL from the game | already handled in `sb-containers` |
| Viewport, snapshots, oracle | Veldrid/Vulkan and a GPU; OpenGL shows a "viewport blocked" text | web renderer; new baselines are needed, the old snapshots will not match |
| DS2 Havok collision | not readable | same limit |
| Folder and file dialogs, message boxes | `PlatformUtils` | Tauri dialog plugin |
