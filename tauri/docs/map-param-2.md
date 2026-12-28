# Param Editor port map (2 of 2): the compatibility contract

Part 1: [map-param.md](map-param.md). `P` = project folder, `A` = the app's `Assets`, `D` = `AppDataFolder.Root`, `<GAME>` = `ProjectUtils.GetGameDirectory`: DES, DS1, DS1R, DS2, DS2S, DS3, BB, SDT, ER, AC6, NR, DB_NT, DB.
C# paths are relative to `src/Smithbox.Program/Editors/Param Editor/`.

## 1. Loading and saving game files (`Data/ParamBank.cs`)

**Loading rules, all games.** The bank reads through its `TargetFS` (project over game for Primary, game only for Vanilla). The param key is the binder entry's file name without extension; only `.param` entries count; the first entry with a name wins. A param without a paramdef, or one that fails to load, is skipped with a warning and the rest load; **its original bytes stay in the binder on save**. `ParamVersion` is the binder's version string as an unsigned 64-bit number (0 when not a number). It is passed to `apply_paramdef`.
**Tentative types** (AC6, SDT, DS3): when the PARAM has no type, an unknown type, or a type in `Exceptions`, take it from `Param Type Info.json` `Mapping[name]`; keep the file's own type and write it back on save.

| Game | Read | Notes |
|---|---|---|
| DES | First of `param/gameparam/` `gameparamna.parambnd.dcx`, `gameparamna.parambnd`, `gameparam.parambnd.dcx`, `gameparam.parambnd` (BND3); `param/drawparam/*.parambnd.dcx` | Save writes every variant: DCX_EDGE `gameparam.parambnd.dcx` (and `gameparamna` if it exists), then the uncompressed ones. Drawparams each when dirty |
| DS1 | `param/GameParam/GameParam.parambnd`, else `.dcx` (BND3); `param/DrawParam` | Always saved to `.parambnd`. Skips `m99_ToneCorrectBank`, `m99_ToneMapBank`, `default_ToneCorrectBank` (DS1R too) |
| DS1R | `param/GameParam/GameParam.parambnd.dcx`; `param/DrawParam/*.parambnd.dcx` | |
| DS2, DS2S | `enc_regulation.bnd.dcx` (BND4; when it does not read as BND4, decrypt first) and loose `Param/*.param` | See below |
| DS3 | `Data0.bdt` (encrypted), or `param/gameparam/gameparam_dlc2.parambnd.dcx` when loose mode is on and the file exists; `param/drawparam/*.parambnd.dcx` (not `.gparambnd.dcx`) | The 5 `.stayparam` files always come from and go to `Data0.bdt` |
| BB | `param/gameparam/gameparam.parambnd.dcx` | |
| SDT | As BB; optional `param/graphicsconfig/graphicsconfig.parambnd.dcx`; `map/<mapId>/<mapId>_farmodel.param.dcx` | Far model params are loose files; name → path is kept |
| ER | `regulation.bin`; `param/systemparam/systemparam.parambnd.dcx` (required) | Row size fixes below |
| AC6 | `regulation.bin`; systemparam, graphicsconfig, `param/eventparam/eventparam.parambnd.dcx` (all required) | |
| NR | `regulation.bin`; systemparam; eventparam (optional) | |
| DB_NT | `param/gameparam/gameparam_nt.parambnd.dcx`; systemparam; graphicsconfig | |
| DB | `param/gameparam/gameparam.parambnd.dcx`; the same two | `regulation.bin` cannot be read: key unknown |

**DS2.** EnemyParam is kept apart (loose file wins over the regulation) and serves `GetChrIDForEnemy`. Type `GENERATOR_DBG_LOCATION_PARAM` is skipped. With `ParamEditor_Loose_Param_Mode_DS2`, loose files win over the regulation, and a save strips `.PARAM` entries from the regulation and writes every param loose. Without it, a param is written into the regulation when it has an entry there, else to `Param/<name>.param`. The result is never encrypted: an encrypted source is first saved as `.bak` (with backups on). `ParamEditor_Repack_Loose_Params_DS2` starts from the vanilla regulation when the project's holds no params.
**DS3 loose save** builds a new BND4: little endian, DCX_DFLT_10000_44_9, `Extended` 0x04, `Unk04` and `Unk05` false, format Compression, Flag6, LongOffsets, Names1, Unicode, `.param` files only.
**ER row sizes** (`expand_row_size` before applying the paramdef). Version ≥ 10601000: `CHR_MODEL_PARAM_ST` 12 → 16. Version ≥ 11101000: `GAME_SYSTEM_COMMON_PARAM_ST` 880 → 1024, `POSTURE_CONTROL_PARAM_WEP_RIGHT_ST` 112 → 144, `SIGN_PUDDLE_PARAM_ST` 32 → 48. The upgrader has its own copy (`RegulationParamLoader.ApplyFixups`); share one.

**Save rules.**
1. Nothing is written unless something is dirty, or `ParamEditor_Allow_Unmodified_Save` is on. A binder is written only when it holds a dirty param; with unmodified save, system, graphics and event binders are written only when they differ from vanilla (`ParamUtils.Is*ParamTouched`).
2. The binder is re-read from the project (else the game), its entries' bytes replaced, all else kept.
3. After an upgrade (ER, AC6, NR) the save starts from the game's vanilla regulation instead.
4. Smithbox encrypts regulations again with a zero IV (DS3, ER, NR, AC6) and uses the source compression unless `ParamEditor_CompressionOverride` specifies a supported codec. Dark Souls projects ignore ZSTD, KRAK and KRAK_MAX overrides. ER and SDT ignore KRAK_MAX.
5. Writes go through `ProjectUtils.WriteWithBackup`: write `<path>.temp`, copy the old file to `.prev` (or `.bak` when writing into the game folder), move the temp over. Full backups go to `P/.backup/yyyy-MM-dd_HH-mm-ss/`. A crash save redirects the same writes to a recovery folder.
6. The save returns false when a required secondary binder is missing, even after the regulation was written: keep the params of the missing one dirty and say which.

**Diff.** Sort both sides by ID (stable). A row is unchanged when any row with its ID in the other bank has the same type, data version and bytes. Rows are tracked one by one, never by ID. A param missing in the other bank gives an empty set.

## 2. Asset folders and overrides (`Data/ParamData.cs`, `META/`, `JSON/`)

Order of setup: defs, META, annotations, enums, row name languages, graph annotations, row FMG annotations, icon configs, table params, table names, reloader offsets, categories, commutativity groups, field reference groups, field layouts, Primary, Vanilla, regulation snapshot, stripped names.

| Folder or file in `A/PARAM/<GAME>/` | Shape | Games |
|---|---|---|
| `Defs/*.xml` | PARAMDEF, keyed by ParamType | all |
| `Param Type Info.json` | `{Mapping:{param:type}, Exceptions:[]}` | all |
| `Param Meta/*.xml` | §4, named as the file in `Defs`, in any case | all but DB |
| `Param Annotations/<lang>/*.json` | `{Param,Type,Name,Description,Fields:[{Field,Name,Description}]}`, found by Type | all but DB, DB_NT |
| `Param Row Names/<lang>/<Param>.json` | §5 | all but DB |
| `Param Enums/*.json` | `{Key,Names:[{Language,Text}],Options:[{Key,Names,Descriptions?}]}` | all but DB |
| `Param Categories/*.json` | `{Key,ForceBottom,ForceTop,DisplayNames:[{Language,Name}],Params:[]}` | all but BB, DB, DB_NT |
| `Param Commutativity Groups/*.json` | `{Name,Params:[]}` | all but DS2, DS2S, DB, DB_NT |
| `Field Layouts/*.json` | `{Name,Groups:[{Key,Names:[{Language,Name}],Fields:[],ChanceLot:{TargetField,ChanceSet:[]}}],TotalChanceLot}` | all but DB, DB_NT |
| `Field Reference Groups/*.json` | `{Name,Instances:[{Param,DisplayName}]}` | DS2, DS2S |
| `Row FMG Annotations/Annotations.json` | `{Entries:[{Param,FmgName_Base,FmgName_DLC1,FmgName_DLC2}]}` | all but DB |
| `Graph Annotations/Annotations.json` | `{Groups:[{Param,RowID:"string",X,Y}]}` | ER, NR |
| `Icon Configurations/*.json` | `{Name,File,SubTexturePrefix,InternalFiles:[],RestrictToInternalFiles?}` | AC6, BB, DS3, ER, NR, SDT |
| `Table Params.json` | `{Params:[]}` | AC6, DB, DB_NT, ER, NR |
| `Param Table Names/<lang>/*.json` | `{Param,Entries:[{ID,Name}]}` | NR |
| `Param Reloader/<exe version, _ for .>.json` | §8 | AC6, DS1, DS1R, DS2S, DS3, ER, NR, SDT |
| `Upgrader Diffs/<from>-<to>.json` | §6 | AC6, ER, NR |
| `Row Import Languages.json`; `A/PARAM/Annotation Languages.json` | `{Options or Languages:[{Key,Name,Folder}]}` | all |
| `Icon Layouts/*.layout` | Read by the icon preview (texture area) | BB, DS2, DS2S, DS3 |
| `Tdfs/*.tdf` | Only AC6's are read, by the Behavior Editor | |

Every game missing from the list has no such folder; DB has only defs, type info, languages and table params. Treat a missing folder as empty.

**Project copies.** `P/.smithbox/Assets/PARAM/<GAME>/<same folder>/` for enums, categories, commutativity groups, field reference groups, field layouts, icon configs, graph annotations and row FMG annotations. Two settings each: `Param_Editor_Enable_*_Addition` (default on: project entries load first, the first Key or Name wins) and `Param_Editor_Enable_*_Override` (default off: skip the base folder).
META has only the override: with it the project's files are used, without it the app's.
`P/.smithbox/Project/Table Params.json` replaces the base file. `P/.smithbox/Project/Param Table Names/<lang>/*.json` merges over the base: same ID replaced, others added. The C# category editor writes to the wrong place, see §9 item 11.
Asset text files are keyed by names, so compare names ordinally and look files up without regard to case on Linux.

## 3. Files this area writes

| File | Shape and rules |
|---|---|
| The project descriptor, `ProjectUtils.GetProjectsFolder()/<GUID>.json` (project area; the `project.json` in the mod folder is only a legacy copy) | This area uses `PinnedParams: []`, `PinnedRows: {param:[id]}`, `PinnedFields: {param:[name]}`, `ImportedParamRowNames`, `DirectMergeSources: []`, `DirectMergeOutputPath` |
| `P/.smithbox/Workflow/Pin Groups/{Params,Rows,Fields}/<name>.json` | `{Name,Pins}`; `Pins` is a list, or a map of param to IDs or to field names |
| `P/.smithbox/Workflow/Modified Filter/Modified Filter.json` | `{Enabled,MatchMode:0 any \| 1 all,Rules:[{Enabled,ParamSelector,RowSelector}]}`. Selectors are mass edit syntax; empty matches all |
| `P/.smithbox/Workflow/Weapon Generator/Weapon Generator.json` | `WeaponGeneratorStore`: **enums as strings** (`Set`, `Add`, `Multiply`, `ScaleFrom`, `Skip`, `Overwrite`); defaults in `WeaponGeneratorStore.cs` |
| `P/.smithbox/Project/Stripped Row Names/<Param>.json` | §5 |
| `P/.smithbox/Assets/Scripts/<name>.txt` | Mass edit script, UTF-8, §7 |
| `D/Data/Param Deltas/<name>.json` | §6 |
| `D/Param Upgrader/<GAME>/Diffs/<from>-<to>.json`, `…/Snapshots/<version>/regulation.bin` | Diffs made by the user; copies of game regulations with no newer diff yet (`ParamEditor_Upgrader_Keep_Regulation_Snapshots`) |
| `P/regulation.bin.prev` | The regulation from before an upgrade |
| `P/param/*.param` | Raw param export from the list's context menu |
| `<folder>/Row Name Export/<Param>.json` or `.txt` | §5 |
| `<folder>/<Param>.csv` | §6 |

JSON options (System.Text.Json): indented by two spaces, PascalCase property names, fields included, enums as numbers unless noted. Row name files are written with relaxed escaping (non-ASCII text stays readable); the others use the default encoder, which writes non-ASCII as `\uXXXX`. Read both. Accept unknown properties and missing ones.

## 4. META XML (`META/ParamMeta.cs`, `ParamFieldMeta.cs`)

Root `PARAMMETA XmlVersion="0"`.
`Self` attributes: `Wiki`, `BlockSize`, `BlockStart`, `ConsecutiveIDs`, `OffsetSize`, `FixedOffset`, `Row0Dummy`, `AlternativeOrder` (comma list), `CalcCorrectDef` (comma list; 11 parts means the FCS form), `SoulCostDef`, `FieldLayout`, `Notice`.
Other children: `Enums/Enum`; `ColorEdit/ColorEditor` (`Name`, `Fields`, `PlacedField`); `DisplayNames/NameEntry`; `AlternateRowOrders`; `Field/<field name>`.
**Field element name** (`FixName`): drop every character outside `[A-Za-z0-9_]`, put `_` before a leading digit. When fields share a name, the n-th field takes the n-th element.

| Field attribute | Meaning |
|---|---|
| `Refs` | Param references, comma list of `Param`, `Param+offset`, `Param(cond=value)` |
| `VRef` | Virtual reference: a shared name to search by |
| `FmgRef`, `FmgRefRoleOverride`, `MapFmgRef` | Text references with the same condition form; `MapFmgRef` is DS2 with a fixed list of 25 maps |
| `ExtRefs` | External files: `;` between references, `,` between name and paths |
| `RefGroup` | Name of a field reference group (DS2) |
| `Enum`, `ProjectEnum`, `IsBool` | Value lists |
| `TileRef` | NR map tile |
| `IconConfig` | Icon configuration name, with its field and row filter |
| `ParticleAlias`, `SoundAlias`, `CutsceneAlias`, `CharacterAlias` | Alias lists |
| `FlagAlias`, `MovieAlias` | Alias lists with an optional `field=value` condition |
| `DefaultValue`, `IsInvertedPercentage`, `Padding`, `Separator`, `Obsolete` | Display |
| `ParamFieldOffset` | Index for the ParamFieldOffset hint |
| `DeepCopyTarget` | Which reference a deep duplicate offsets |

Row lookup for references applies `OffsetSize`, `FixedOffset` and `Row0Dummy` of the *target* param (`Utils/ParamReferenceResolver.cs`). `ParamMeta` also serialises edits back; it belongs to the metadata editors of the project area, so keep unknown attributes and comments when that is ported.

## 5. Row names (`Tools/RowNameHelper.cs`)

- Store: `{Name, Entries:[{ID, Entries:["name of 1st row with the ID", "2nd", …]}]}`, one file per param.
- Import modes include "only unnamed rows". A changed name marks the param dirty; import is not an undo step.
- Text export: `\n##<Param>`, then per ID `\n<ID>;` followed by `;<name>` for each row.
- Language folder from `Row Import Languages.json`; import source is an app folder, or a file or folder the user picks.
- **Stripping.** `ParamEditor_Row_Name_Strip_<game>` (default on for DS2 only). On save: write all names to `Stripped Row Names/`, then clear them in memory, save, and restore from memory even when the save fails. A row renamed during the save keeps the new name. On load, `ParamEditor_Stripped_Row_Name_Load_<game>` (default on for DS2 only) puts them back without marking anything dirty.
- Older single file `P/.smithbox/Project/Stripped Row Names.json`: `{Params:[{Name,Entries:[{ID,Index,Name}]}]}`. Read it when the folder has no file.

## 6. CSV, delta patches, version diffs

**CSV** (`Tools/ParamIO.cs`).
- Header `ID<sep>Name<sep><field internal names…>`, `\n` line ends, separator from `CFG…Param_Export_Delimiter` (the text `\t` means a tab).
- A field is quoted when it holds the separator, a quote or a line break, or starts or ends with a space. Quotes double.
- An unnamed row exports an empty name; a row really named `null` is quoted. On read an unquoted `null` is unnamed (old files).
- Unquoted fields are trimmed of spaces and tabs (unless the separator); blank lines are skipped.
- The n-th record with an ID goes to the n-th row with that ID. A record beyond the rows of a known ID updates the **first** of them; only an unknown ID adds a row. Columns match by name, in any order.
- Single field form: `ID<sep><field>`. `Param_CSV_Ignore_Existing_Rows` skips rows that exist.
- Byte arrays are `[1|2|3]` (`Dummy8Write`) and need the exact length. Values use `ToParamEditorString`: .NET shortest float text. The C# formats in the user's culture in places: write invariant, and test a comma-decimal file on read.

**Delta patch** (`JSON/ParamDeltaPatch.cs`).
`{ProjectType, ParamVersion, Tag, Params:[{Name, Rows:[{ID,Index,Name,Fields:[{Field,Value}],State}], Groups:[{ID,State,Rows}]}]}`, `State` 0 added, 1 modified, 2 deleted.
- `ProjectType` is the numeric enum value; take the numbers from `ProjectType` in the C#.
- `Index` is the position among equal IDs, counted as if the row before the first had ID 0. So a param that *starts* with ID 0 numbers those rows from 1. Keep this, or old patches hit the wrong row.
- Table params use `Groups`: every row of the ID with every field. Patches from before groups existed convert on read.
- Match all keys to rows before changing anything, so an insert or delete cannot shift a later one.
- Import honours the `ParamEditor_DeltaPatcher_Import_*` settings; merges ignore them and apply everything. Values that do not parse for the field are skipped.

**Version diff** (`Tools/Upgrader/RegulationDiff.cs`). `{Format:1, Game, FromVersion, ToVersion, Generator, Params, AddedParams, RemovedParams, UnloadedParams}`. It rebuilds the *older* version from the newer.
- Each param: `Name, ParamType, FromRowSize, ToRowSize, ToHash, AddedRows, RemovedRows, ChangedRows, Order?, FieldMoves, FieldDefaults, ValueRemaps`. Rows are `{ID,Index}` with a **0-based occurrence** (not the delta's position rule). Empty lists are left out of the file.
- `ToHash` covers IDs, names, order and row bytes, and is checked before rebuilding. Port `RegulationFields.Hash` with a fixture first.
- A row whose fields cannot reproduce its bytes is stored whole as hex in `Data`; removed params are whole `.param` files in base64.
- Bundled diffs win over the user's for the same step.
- **Step merge.** Per row: match, modify, delete, add, name change. A field the mod left at the old vanilla value takes the new one; a field the mod changed keeps the mod's; when both changed, the mod's is kept and listed as a conflict. Moved fields follow `FieldMoves`. Rows the mod added take `FieldDefaults` for new fields and `ValueRemaps` for old "none" values.

## 7. Mass edit language (`Mass Edit/`)

**Text.** Commands end with `;`. Stages are split by `:`. `##` starts a comment line. `\;` and `\:` are literal. `$name` is a variable. `"…"` groups an argument. Any failure undoes the whole run and names the failing command. Preview runs the commands, records the result, then undoes them and restores dirty marks, clipboard and variables.

| Form | |
|---|---|
| Global | `clear`, `newvar <name>:<value>`, `clearvars` |
| Variables | `vars <regex>: <op> <arg>` |
| Rows given | `selection [&& <row filter>]: …`, `clipboard [&& <row filter>]: …` |
| Params | `<param filter>: <row filter>: <cell filter>: <op> <args>` |
| Row operation | `<param filter>: <row filter>: copy \| copyN \| paste` |

| Set | Names |
|---|---|
| Param filters | `param`, `auxparam`, `paramtype`, `modified` |
| Row filters | `all modified auxmodified modifiedfilter named selected added mergeable conflicts id idrange name prop proprange positive negative propref propwhere fmg vanillaprop vanillaproprange auxprop auxproprange semijoin unique` |
| Cell filters | `field_value field_range modified auxmodified sftype default_value`, else field name |
| Operations | `= + - * / % scale replace replacex max min round ceil floor prepend` |
| Arguments | `self field vanilla aux vanillafield auxfield paramlookup average median mode min max random randint randFrom paramIndex rowIndex fieldIndex`, else a literal |

- `!` before a filter negates it; `&&` chains filters.
- **Strict** (mass edit): a regex matches the whole text, `^…$`. **Lenient** (search bars): case-insensitive, anywhere in the text; the default row filter then searches name, ID and FMG title, and the default cell filter also the annotated name.
- Field cells include the pseudo fields ID and Name.
- **Numbers.** Arithmetic runs in double and converts to the field's type; integers round half away from zero. Out of range or a wrong type fails the command. Byte arrays use the `[1|2]` form.
- .NET regex syntax, 250 ms per match. A time-out is an error.
- `semijoin`, `propref`, `mergeable` and `conflicts` need care: see their own code in `RowSearchEngine.cs`.
- Help text for each filter and operation is in the `Param-Editor-MassEdit-*.json` localisation files; autofill shows the same.

**Scripts.** `A/Scripts/Common`, `A/Scripts/<GAME>` (only DS2, DS2S and ER have any), then `P/.smithbox/Assets/Scripts`. Leading `##` lines are the preamble (the bundled ones use `##@@<title>` and `##@@<flag>`). `newvar name:value;` lines right after it become editable inputs; the first other line ends the header. Names must be safe file names and unique.
**Quick commands** are in `Configuration.json`: `ParamEditor_MassEdit_QuickCommands`, `ParamEditor_MassEdit_QuickCommands_PageCount`.

## 8. Running game (`Tools/Memory/`, Windows)

Reload: DS1, DS1R, DS2S, DS3, SDT, ER, NR, AC6. The offsets file is picked by setting, or the last one when "use latest" is on. `{exeName, exeVersion, bases:[…]}`; every number is a hex or decimal string:
- Finding params: `paramBaseAob` with `paramBaseAobRelativeOffset`, or `paramBase`; `paramOuterPath`, `paramInnerPath` (`"0x280/0x308"`), `paramOffsets` (`"<offset>:<Param>"` entries), `paramCountOffset`, `paramDataOffset`, `rowPointerOffset`, `rowHeaderSize`. `mapIdOffset` and `mapParamOffsets` handle per-map params: written only when that map is loaded.
- Writing: walk the game's rows; for each ID take the next editor row with that ID; stop when the game has a row the editor lacks. **Values only: rows cannot be added or removed at run time.** Bitfields are packed before writing. The row count is 32-bit on DS3, SDT, ER, NR and AC6, else 16-bit. DS1 and DS1R find ThrowParam 0x10 / 0x1E0 further on.
- Give item (`itemGive*`): layouts `Durability` (DS3), `Gem` (ER), `Source` (SDT), `Descriptor` (NR, with prepare calls and relic slots). Give SpEffect (`spEffectGive`). Both allocate memory in the game, write a call stub and start a remote thread.
- `RequestReloadChr` in `SoulsMemoryHandler` reloads a character for the model tools.

This writes into another process and can crash the game: only on a user action, never in tests.

## 9. C# bugs and oddities: do not copy

1. DB: the save writes `gameparam_nt.parambnd.dcx`, but the load reads `gameparam.parambnd.dcx`, so edits seem lost. Write what was read.
2. SDT, DB, DB_NT: names can be stripped on save but are never restored on load. Restore them.
3. `GetParammetaDir` returns `Meta`, the folder is `Param Meta`: creating project META from the base fails.
4. META file names are cut at `\` only, so loading breaks off Windows.
5. Graph and row FMG annotations: the base file replaces the project's unless Override is on. Follow the rule of §2.
6. DS1: only `.parambnd.dcx` drawparams load, while the save looks for `.parambnd`. PTDE's uncompressed drawparams never appear. Load both, save to the file read.
7. AC6: the check that graphicsconfig exists tests the systemparam path.
8. The row name language loader's pass and fail messages are swapped.
9. Diff: past the last ID of the other bank, a repeated ID is compared against the previous ID's rows. Compare against none.
10. `Is*ParamTouched` can fail on a param with no diff set (no null check except for SDT). Treat as untouched.
11. Categories: the editor writes one file, `P/.smithbox/Assets/PARAM/<GAME>/Param Categories.json`, that nothing reads; the loader reads the `Param Categories/` folder. Restore Default deletes the project's files, then lists the now empty project folder instead of the app's. Write one file per category to the folder, and move the project's old files aside instead of deleting them. On load, offer to import a stray single file.
