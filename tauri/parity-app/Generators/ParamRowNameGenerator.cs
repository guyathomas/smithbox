using Andre.Formats;
using Havok;
using Havok.Files;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.ParamEditor;
using StudioCore.Editors.TextEditor;
using StudioCore.Interface;
using StudioCore.Editors.MetadataEditor;
using StudioCore.Editors.Common;
using System.Collections.Concurrent;
using System.Globalization;
using System.IO.Compression;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text.Encodings.Web;
using System.Text.Json;

namespace Smithbox.Parity.ParamRowNameGeneratorFixtures;

/// <summary>
/// The Row Name Generator: made-up params of four games whose fields lead to rows, texts and aliases, and the names that the
/// generator finds for them with several settings. Time acts are given as lists, and the behavior file is one of ed-havok's.
/// </summary>
public sealed class ParamRowNameGenerator : IFixtureGenerator
{
    public string Crate => "ed-tools";

    private const BindingFlags Hidden = BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.Instance | BindingFlags.Static;

    /// <summary>The game, its text files, and one of its characters that has a behavior file.</summary>
    private static readonly (ProjectType Game, string Items, string Menus, string Graph)[] Games =
    [
        (ProjectType.ER, "item_dlc02", "menu_dlc02", "er"),
        (ProjectType.NR, "item_dlc01", "menu_dlc01", null),
        (ProjectType.SDT, "item", "menu", "sdt"),
        (ProjectType.BB, "item", "menu", null),
    ];

    /// <summary>Those with a rule, and some that lead to them or have only the general sources.</summary>
    private static readonly string[] Params =
    [
        "BehaviorParam", "BehaviorParam_PC", "AtkParam_Pc", "AtkParam_Npc", "Bullet", "SpEffectParam", "SpEffectVfxParam", "NpcParam", "NpcThinkParam",
        "EquipParamGoods", "EquipParamWeapon", "EquipParamProtector", "EquipParamAccessory", "EquipParamGem", "Magic", "EquipMtrlSetParam",
        "AttackElementCorrectParam", "GameAreaParam", "ResistCorrectParam", "ShopLineupParam", "SwordArtsParam", "CharaInitParam", "BaseChrSelectMenuParam",
        "AssetEnvironmentGeometryParam", "BuddyStoneParam", "CutsceneGparamTimeParam", "CutsceneMapIdParam", "MapDefaultInfoParam", "PlayRegionParam",
        "RollingObjLotParam", "MapGridCreateHeightDetailLimitInfo", "ChrModelParam", "MapNameTexParam", "RideParam", "ThrowParam", "ItemLotParam",
        "ItemLotParam_map", "ItemLotParam_enemy", "ActionButtonParam", "TalkParam", "BuddyParam", "ObjActParam", "HitEffectSfxParam", "LockCamParam",
        "ReinforceParamWeapon", "EquipParamAntique", "WorldMapPointParam"
    ];

    private static string DefOf(string param) => param switch
    {
        "BehaviorParam_PC" => "BehaviorParam",
        "AtkParam_Pc" or "AtkParam_Npc" => "AtkParam",
        "Bullet" => "BulletParam",
        "Magic" => "MagicParam",
        "SpEffectParam" => "SpEffect",
        "SpEffectVfxParam" => "SpEffectVfx",
        "ItemLotParam_map" or "ItemLotParam_enemy" => "ItemLotParam",
        _ => param
    };

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ParamRowNameGenerator).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current ??= new CFG();
        // With it a text of the base game that is no name hides that of a DLC
        CFG.Current.ParamEditor.ParamEditor_Row_List_Row_FMG_Prefer_Base = false;
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        LOC.Setup();
        LOC.Load();

        var temp = Directory.CreateTempSubdirectory("ParamRowNameGenerator").FullName;
        try
        {
            var graphs = Path.GetFullPath(Path.Join(root, "..", "crates", "ed-havok", "tests", "fixtures", "behavior"));
            var all = Games.Select(g => new Game(g, Path.Join(temp, g.Game.ToString()), graphs).Answer()).ToArray();
            var json = JsonSerializer.SerializeToUtf8Bytes(all, new JsonSerializerOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping });
            using var packed = new MemoryStream();
            using (var gzip = new GZipStream(packed, CompressionLevel.SmallestSize, true))
                gzip.Write(json);
            fixtures.Bytes("row_names.json.gz", packed.ToArray());
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private sealed record Attack(long Animation, int Type, int Judge);

    private sealed class Game
    {
        private readonly ProjectType _game;
        private readonly string _graph;
        private readonly string _graphs;
        private readonly Random _random;
        private readonly ProjectEntry _project;
        private readonly ParamEditorView _view;
        private readonly Dictionary<string, Param> _params = [];
        private readonly SortedDictionary<string, object> _texts = new(StringComparer.Ordinal);
        private readonly SortedDictionary<string, Attack[]> _timeActs = new(StringComparer.Ordinal);
        private readonly int[] _characters;
        private string[] _attackers;
        private readonly int[] _maps;

        private static readonly int[] Ids = [.. Enumerable.Range(1, 16).Select(i => i * 100)];
        private static readonly int[] Variations = [201, 202, 203, 300, 0];
        private static readonly int[] Judges = [0, 1, 5, 300, 301, 302];

        public Game((ProjectType Game, string Items, string Menus, string Graph) of, string temp, string graphs)
        {
            (_game, _graph, _graphs) = (of.Game, of.Graph, graphs);
            _random = new Random((int)of.Game * 31);
            _project = new ProjectEntry
            {
                Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = _game, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game") }
            };
            Directory.CreateDirectory(_project.Descriptor.ProjectPath);
            foreach (var file in new[] { of.Items, of.Menus })
                Text(temp, file);
            _project.Handler = new ProjectEditorHandler(_project);
            _project.VFS = new ProjectVFS(_project);
            _project.VFS.Initialize();
            _project.Handler.ProjectData = new ProjectData(_project);
            if (!_project.Handler.ProjectData.SetupAliases().Result)
                throw new InvalidOperationException("aliases");

            var aliases = _project.Handler.ProjectData.Aliases;
            _characters = [0, .. aliases[ProjectAliasType.Characters].Select(e => e.ID[1..]).Where(i => i.Length == 4 && i.All(char.IsAsciiDigit)).Select(int.Parse).Where(i => i >= 1000).Take(9), 4321];
            _maps = [.. aliases[ProjectAliasType.MapNames].Select(e => string.Concat(e.ID.Where(char.IsAsciiDigit))).Where(i => i.Length == 8).Select(int.Parse).OrderBy(_ => _random.Next()).Take(12), 99990000];

            Texts(of.Items, of.Menus);
            Locator();
            var data = _project.Handler.ParamData = new ParamData(_project);
            data.SetupParamDefs().Wait();
            // The META files are found by what is behind the last backslash, so only on Windows
            data.ParamDefsByFilename = data.ParamDefsByFilename.ToDictionary(d => d.Key.Replace('/', '\\'), d => d.Value);
            data.SetupParamMeta().Wait();
            data.SetupParamAnnotations().Wait();
            data.SetupRowFmgAnnotations().Wait();
            data.PrimaryBank = new("Primary", _project, _project.VFS.FS) { _params = _params };
            Rows(data);
            Animations();

            // The editor and the view would draw, so only the parts are made that the generator looks at
            _view = Bare<ParamEditorView>();
            _view.Project = _project;
            _view.Editor = Bare<ParamEditorScreen>();
            _view.Editor.Project = _project;
            _view.Selection = new ParamSelection(null, _project);
        }

        private static T Bare<T>() => (T)RuntimeHelpers.GetUninitializedObject(typeof(T));

        // ---- Texts ----

        private static string TextFolder(string temp) => Path.Join(temp, "game", "msg", "engus");

        /// <summary>Every ID that a FMG of the games has here. Not all of them are in an entry, and some texts can't be a name.</summary>
        private void Text(string temp, string file)
        {
            var menu = file.StartsWith("menu");
            var files = new List<BinderFile>();
            var written = new SortedDictionary<int, object[][]>();
            foreach (var id in menu ? Enumerable.Range(200, 10) : Enumerable.Range(10, 50).Concat([111, 310, 313, 316, 319, 322, 325, 331, 410, 413, 419, 422]))
            {
                var fmg = new FMG(FMG.FMGVersion.DarkSouls3);
                foreach (var entry in Ids.Where(_ => _random.Next(4) > 0))
                {
                    var text = _random.Next(14) switch
                    {
                        0 => "%null%",
                        1 => null,
                        2 => "  ",
                        3 => $"<img src='a'/>Text\n<b>{id}</b>  {entry} ",
                        4 => $"A&amp;B &lt;{entry}&gt;&#33;",
                        5 => $"[ERROR]",
                        6 => string.Concat(Enumerable.Repeat($"Long {id} ", 30)),
                        7 => $"道{id}\u3000of {entry}",
                        _ => $"Text {id} of {entry}"
                    };
                    fmg.Entries.Add(new FMG.Entry(fmg, entry, text));
                }
                written[id] = [.. fmg.Entries.Select(e => new object[] { e.ID, e.Text })];
                files.Add(new BinderFile(SoulsFormats.Binder.FileFlags.Flag1, id, $"{id}.fmg", fmg.Write()));
            }
            _texts[$"msg/engus/{file}.msgbnd.dcx"] = written;
            Directory.CreateDirectory(TextFolder(temp));
            new BND4 { Files = files, Version = "1" }.Write(Path.Join(TextFolder(temp), $"{file}.msgbnd.dcx"), DCX.Type.None);
        }

        private void Locator()
        {
            FileDictionaryEntry Entry(string name) => new() { Archive = "data0", Path = $"/chr/{name}.anibnd.dcx", Folder = "/chr", Filename = name, Extension = "anibnd" };
            // Those of the game are there too, without attacks
            var known = JsonDocument.Parse(File.ReadAllText(Path.Join("Assets", "File Dictionaries", $"{_game}-File-Dictionary.json"))).RootElement.GetProperty("Entries").EnumerateArray()
                .Select(e => e.GetProperty("Path").GetString()).Where(p => p.StartsWith("/chr/") && p.EndsWith(".anibnd.dcx")).Select(p => Path.GetFileName(p)[..^11]);
            _attackers = [.. _characters.Where(c => c != 4321).Take(7).Select(c => $"c{c:D4}")];
            _project.Locator.TimeActFiles = new FileDictionary { Entries = _attackers.Concat(known.Where(n => n.Length == 5)).Distinct().Select(Entry).ToHashSet() };
        }

        private void Texts(params string[] files)
        {
            _project.Locator = Bare<ProjectFileLocator>();
            _project.Locator.TextFiles = new FileDictionary
            {
                Entries = files.Select(f => new FileDictionaryEntry
                {
                    Archive = "data0", Path = $"/msg/engus/{f}.msgbnd.dcx", Folder = "/msg/engus", Filename = f, Extension = "msgbnd"
                }).ToHashSet()
            };
            var text = _project.Handler.TextData = new TextData(_project);
            text.Setup().Wait();
            foreach (var container in text.PrimaryBank.Containers.Values.Where(c => c.FmgWrappers.Count == 0))
                text.PrimaryBank.LoadFmgWrappers(container);
            if (text.PrimaryBank.Containers.Values.Any(c => c.FmgWrappers.Count == 0) || text.PrimaryBank.Containers.Count != files.Length)
                throw new InvalidOperationException("texts");
            // Params whose annotation has no FMG for a DLC would get their texts from each FMG without a known name
            foreach (var (file, container) in text.PrimaryBank.Containers)
            {
                var unknown = container.FmgWrappers.Where(w => TextUtils.GetFmgInternalName(_project, container, w.ID, w.Name) == "").ToArray();
                foreach (var wrapper in unknown)
                {
                    container.FmgWrappers.Remove(wrapper);
                    ((SortedDictionary<int, object[][]>)_texts[file.Path[1..]]).Remove(wrapper.ID);
                }
            }
            var screen = _project.Handler.TextEditor = Bare<TextEditorScreen>();
            screen.Project = _project;
            var view = Bare<TextEditorView>();
            view.Project = _project;
            var handler = Bare<TextViewHandler>();
            handler.ActiveView = view;
            screen.ViewHandler = handler;
        }

        // ---- Params ----

        private T Any<T>(IReadOnlyList<T> of) => of[_random.Next(of.Count)];

        private IEnumerable<int> RowIds(string param)
        {
            IEnumerable<int> Of(Func<int, int> id, int count = 14) => Enumerable.Range(0, count).Select(id);
            var map = _maps;
            return param switch
            {
                "NpcParam" or "NpcThinkParam" => _characters.SelectMany((c, i) => new[] { c * (i % 3 == 2 ? 1000 : 10000) + i % 2 * 10, c * 10000 + 500 }).Append(12),
                "BehaviorParam" => Variations.SelectMany(v => Judges.Select(j => 200000000 + v * 1000 + j)).Concat([5, 300, 777, 199999999, 1]),
                "BehaviorParam_PC" => new[] { 1, 2, 3, 12 }.SelectMany(c => Of(_ => c * 100000000 + Any(Variations) * 1000 + Any(Judges), 7)).Concat([5, 301, 302, 5000]),
                "ItemLotParam_map" => Of(i => i % 3 == 0 ? map[i % map.Length] / 10000 * 10 + i : map[i % map.Length] + i * 10),
                "MapDefaultInfoParam" or "PlayRegionParam" or "BuddyStoneParam" or "CutsceneGparamTimeParam" or "CutsceneMapIdParam" or "RollingObjLotParam" =>
                    Of(i => (i % 4) switch { 0 => map[i % map.Length], 1 => map[i % map.Length] / 10000, 2 => map[i % map.Length] / 100, _ => map[i % map.Length] / 10000 * 100000 + i }),
                "ChrModelParam" => _characters.SelectMany((c, i) => new[] { c, c * 10 + i, c + 1 }),
                "AssetEnvironmentGeometryParam" => (_project.Handler.ProjectData.Aliases.TryGetValue(ProjectAliasType.Assets, out var assets) ? assets : [])
                    .Select(a => a.ID).Where(a => a.Length == 10 && a.StartsWith("aeg")).Take(8).Select(a => int.Parse(a[3..6]) * 1000 + int.Parse(a[7..])).Append(999999).Append(-1),
                "MapNameTexParam" => Of(i => (i % 2 == 0 ? 1 : -1) * Ids[i]),
                _ => Ids.Take(14).Append(Ids[3]).Append(20000)
            };
        }

        private string RowName(string param, int id) => _random.Next(9) switch
        {
            0 or 1 or 2 => $"{param[..4]} {id % 700}",
            3 => " ",
            4 => $"<b>The</b> {param[..5]}",
            _ => _random.Next(2) == 0 ? "" : null
        };

        private void Rows(ParamData data)
        {
            var defs = data.ParamDefsByFilename.GroupBy(d => d.Key.Split('\\')[^1]).ToDictionary(g => g.Key, g => g.First().Value);
            foreach (var name in Params)
            {
                if (!defs.TryGetValue($"{DefOf(name)}.xml", out var def))
                    continue;
                var param = new Param(def, false, ulong.MaxValue)
                {
                    Format2D = Param.FormatFlags1.Flag01 | Param.FormatFlags1.LongDataOffset | Param.FormatFlags1.OffsetParamType,
                    Format2E = Param.FormatFlags2.UnicodeRowNames | Param.FormatFlags2.Flag02 | Param.FormatFlags2.Flag04,
                    ParamdefFormatVersion = 203
                };
                foreach (var id in RowIds(name))
                    param.AddRow(new Param.Row(id, RowName(name, id), param));
                _params[name] = param;
            }
            foreach (var (name, param) in _params)
                foreach (var row in param.Rows)
                    Fill(data, name, param, row);
        }

        private void Fill(ParamData data, string name, Param param, Param.Row row)
        {
            var meta = data.GetParamMeta(param.AppliedParamdef);
            var cells = param.Columns.ToDictionary(c => c.Def.InternalName, c => c);
            void Set(string field, long value)
            {
                if (field == null || !cells.TryGetValue(field, out var column))
                    return;
                try
                {
                    column.SetValue(row, Convert.ChangeType(value, column.ValueType, CultureInfo.InvariantCulture));
                }
                catch (OverflowException)
                {
                }
            }
            var aliases = _project.Handler.ProjectData.Aliases;
            long Alias(ProjectAliasType type) => aliases.TryGetValue(type, out var entries) && entries.Count > 0 && long.TryParse(Any(entries.Take(40).ToList()).ID.TrimStart('c'), out var id) ? id : 3;

            foreach (var column in param.Columns)
            {
                var field = column.Def.InternalName;
                if (_random.Next(7) == 0 && (field.StartsWith("is") && field.Contains("Correct_by")))
                    Set(field, 1);
                if (field.Contains("Num") && _random.Next(3) == 0)
                    Set(field, _random.Next(1, 4));
                if (field == "behaviorVariationId")
                    Set(field, Any(Variations));
                if (field.EndsWith("ChrId"))
                    Set(field, _random.Next(6) switch { 0 => -1, 1 => 7, 2 => Any(_characters) * 10 + 1, _ => Any(_characters) + _random.Next(3) });
                if (field == "currentGridBlockId")
                    Set(field, Any(_maps));
                if (field == "defeatBossFlagId")
                    Set(field, Alias(ProjectAliasType.EventFlags));
                if (meta == null || data.GetParamFieldMeta(meta, column.Def) is not { } link || _random.Next(5) == 0)
                    continue;
                // Later ones are left alone in some rows, or a row would always be named by its first fields
                if (link.RefTypes is { Count: > 0 } refs)
                {
                    var chosen = Any(refs);
                    if (chosen.ParamName != null && _params.TryGetValue(chosen.ParamName, out var target) && target.Rows.Count > 0)
                    {
                        Set(field, Any(target.Rows).ID - chosen.Offset + (_random.Next(5) == 0 ? _random.Next(1, 12) : 0));
                        if (_random.Next(4) > 0)
                            Set(chosen.ConditionField, chosen.ConditionValue);
                    }
                }
                else if (link.FmgRef is { Count: > 0 } texts)
                {
                    var chosen = Any(texts);
                    Set(field, (field == "mapNameId" && _random.Next(2) == 0 ? -1 : 1) * Any(Ids) - chosen.offset);
                    if (_random.Next(4) > 0)
                        Set(chosen.conditionField, chosen.conditionValue);
                }
                else if (link.ShowCharacterEnumList)
                    Set(field, Any(_characters));
                else if (link.ShowFlagEnumList)
                    Set(field, Alias(ProjectAliasType.EventFlags));
                else if (link.ShowCutsceneEnumList)
                    Set(field, Alias(ProjectAliasType.Cutscenes));
                else if (link.ShowParticleEnumList)
                    Set(field, Alias(ProjectAliasType.Particles));
                else if (link.ShowSoundEnumList)
                    Set(field, Alias(ProjectAliasType.Sounds));
                else if (link.ShowMovieEnumList)
                    Set(field, Alias(ProjectAliasType.Movies));
            }
        }

        // ---- Animations ----

        /// <summary>The attacks in the time act of a character. The generator gets them as `RowNameAnimationIndex.ReadCharacter` makes them.</summary>
        private void Animations()
        {
            var cache = (ConcurrentDictionary<string, CharacterAnimationInfo>)typeof(RowNameAnimationIndex).GetMethod("GetCache", Hidden).Invoke(null, [_project]);
            // Sekiro's templates don't say of an event that its ID is used as it is
            var common = _game == ProjectType.SDT ? 1 : 5;
            foreach (var (name, index) in _attackers.Select((name, index) => (name, index)))
            {
                var attacks = new List<Attack>();
                foreach (var animation in new long[] { 9, 3000, 3007, 3008, 9000 })
                    for (var n = _random.Next(3); n >= 0; n--)
                        attacks.Add(_random.Next(4) == 0 ? new(animation, common, Any([5, 300, 777, 1])) : new(animation, 1, Any([.. Judges, 1000, 3300, 2300])));
                _timeActs[name] = [.. attacks];

                var info = new CharacterAnimationInfo { Character = name, CategorySize = 1000000 };
                foreach (var attack in attacks)
                {
                    var target = attack.Type == 5 ? info.CommonJudges : info.VariationJudges;
                    if (!target.TryGetValue(attack.Judge, out var list))
                        target[attack.Judge] = list = [];
                    if (!list.Contains(attack.Animation))
                        list.Add(attack.Animation);
                }
                foreach (var list in info.VariationJudges.Values.Concat(info.CommonJudges.Values))
                    list.Sort();
                if (_graph != null && index % 2 == 0)
                {
                    var document = HavokFile.Read(File.ReadAllBytes(Path.Join(_graphs, $"{_graph}.hkx")), _game == ProjectType.ER ? HavokProfile.ER : HavokProfile.SDT);
                    info.States = (Dictionary<long, string>)typeof(RowNameAnimationIndex).GetMethod("ReadStates", Hidden).Invoke(null, [document]);
                    if (info.States.Count == 0)
                        throw new InvalidOperationException("states");
                    WithGraph.Add(name);
                }
                cache[name] = info;
            }
        }

        private List<string> WithGraph { get; } = [];

        // ---- Names ----

        private static readonly (string Name, Action<RowNameGenOptions> Change)[] Settings =
        [
            ("usual", _ => { }),
            ("named too", o => o.OnlyUnnamed = false),
            ("general", o => o.UseParamRules = false),
            ("outgoing first", o => (o.UseParamRules, o.PreferIncoming, o.IncludeSourceLabel) = (false, false, true)),
            ("no chain", o => (o.ChainGeneratedNames, o.IncludeAnimationId, o.ItemLotMapPrefix) = (false, true, true)),
            ("aliases", o => (o.UseParamRules, o.UseRowText, o.UseIncomingReferences, o.UseTextReferences, o.UseParamReferences, o.OnlyUnnamed) = (false, false, false, false, false, false)),
            ("texts", o => (o.UseParamRules, o.UseRowText, o.UseIncomingReferences, o.UseParamReferences, o.IncludeSourceLabel) = (false, false, false, false, true)),
            ("rules without animations", o => (o.UseAnimations, o.IncludeSourceLabel) = (false, true)),
            // With the rules it makes no difference for C# whether these are used
            ("not from others", o => (o.UseParamRules, o.UseIncomingReferences) = (false, false)),
        ];

        public object Answer()
        {
            var runs = new List<object>();
            foreach (var (name, change) in Settings)
            {
                var options = new RowNameGenOptions();
                change(options);
                var core = new RowNameGeneratorCore(_view, options);
                var found = core.Generate(RowNameGenScope.AllParams);
                runs.Add(new
                {
                    Name = name,
                    Options = new Dictionary<string, bool>
                    {
                        ["paramRules"] = options.UseParamRules, ["rowText"] = options.UseRowText, ["animations"] = options.UseAnimations,
                        ["incoming"] = options.UseIncomingReferences, ["textRefs"] = options.UseTextReferences, ["paramRefs"] = options.UseParamReferences,
                        ["aliases"] = options.UseAliases, ["onlyUnnamed"] = options.OnlyUnnamed, ["chain"] = options.ChainGeneratedNames,
                        ["preferIncoming"] = options.PreferIncoming, ["sourceLabel"] = options.IncludeSourceLabel, ["animationId"] = options.IncludeAnimationId,
                        ["itemLotMap"] = options.ItemLotMapPrefix
                    },
                    // Of rows with one ID the first and the last are different ones
                    Names = found.Select(f => new object[] { f.Param, _params[f.Param].IndexOfRow(f.Row), f.Row.ID, f.NewName, f.Source.ToString(), f.Detail })
                });
                Console.WriteLine($"{_game} {name}: {found.Count} names of {_params.Values.Sum(p => p.Rows.Count)} rows; {string.Join(", ", found.GroupBy(f => f.Source).Select(g => $"{g.Key} {g.Count()}"))}");
            }
            return new
            {
                Game = (int)_game,
                Params = _params.Select(p => new { Name = p.Key, Data = Convert.ToBase64String(p.Value.Write()) }),
                Texts = _texts,
                TimeActs = _timeActs.ToDictionary(t => t.Key, t => t.Value.Select(a => new[] { a.Animation, a.Type, a.Judge })),
                Graph = _graph,
                WithGraph,
                Runs = runs
            };
        }
    }
}
