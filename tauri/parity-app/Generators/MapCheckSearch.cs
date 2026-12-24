using Andre.Formats;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MapEditor;
using StudioCore.Editors.ParamEditor;
using StudioCore.Editors.Viewport;
using StudioCore.Interface;
using StudioCore.Renderer;
using System.Collections;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;

namespace Smithbox.Parity.MapCheckSearchFixtures;

/// <summary>
/// What C# finds wrong with maps, how it compares them with those of the game, and what its search finds. The maps are the
/// made-up ones of sb-msb and map-placement-rules, with edits that are written down for the test to do the same.
/// </summary>
public sealed class MapCheckSearch : IFixtureGenerator
{
    private const BindingFlags All =
        BindingFlags.Instance | BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;

    private static readonly int[] Rows = [0, 1, 2, 1000, 1001, 61001, 100, 101, 102];

    private static readonly (string Name, ProjectType Game, string File, string Map)[] Cases =
    [
        ("des", ProjectType.DES, "sb-msb/tests/fixtures/des/full.msb", "m24_01_00_00"),
        ("ds1r", ProjectType.DS1R, "sb-msb/tests/fixtures/ds1/full-be.msb", "m24_01_00_00"),
        ("ds2s", ProjectType.DS2S, "sb-msb/tests/fixtures/ds2/scholar/full.msb", "m24_01_00_00"),
        ("bb", ProjectType.BB, "sb-msb/tests/fixtures/bb/full.msb", "m24_01_00_00"),
        ("ds3", ProjectType.DS3, "sb-msb/tests/fixtures/ds3/full.msb", "m24_01_00_00"),
        ("sdt", ProjectType.SDT, "sb-msb/tests/fixtures/sdt/full.msb", "m24_01_00_00"),
        ("er", ProjectType.ER, "sb-msb/tests/fixtures/er/full.msb", "m24_01_00_00"),
        ("er_connects", ProjectType.ER, "ed-map/tests/fixtures/placement_rules/connected.msb.dcx", "m60_40_40_00"),
        ("nr", ProjectType.NR, "sb-msb/tests/fixtures/nr/full.msb", "m24_01_00_00"),
        ("nr_session", ProjectType.NR, "ed-map/tests/fixtures/placement_rules/session.msb.dcx", "m16_00_00_00"),
        ("nr_fixed", ProjectType.NR, "ed-map/tests/fixtures/placement_rules/session.msb.dcx", "m20_10_00_00"),
        ("ac6", ProjectType.AC6, "sb-msb/tests/fixtures/ac6/full.msb", "m24_01_00_00"),
        ("db_nt", ProjectType.DB_NT, "sb-msb/tests/fixtures/db_nt/full.msb", "m24_01_00_00"),
    ];

    private static readonly string[] KnownMaps = ["m10_00_00_00", "m12_10_00_00", "m60_30_38_00", "m60_31_38_00", "m60_40_40_00", "m60_44_38_00"];

    private static readonly string[] Searches =
    [
        "a", "part", "name: EVENT", "part + 1", "part ; 1 | region", "!part", "! part", "!", "nothing", " | ", "+", "1 + !2 + !3",
        "type:part", "type:Enemy", "type: enemy", "type:", "TYPE:MapPiece | type:region", "!type:part + !type:event", "modified", "added", "!modified + type:part", "Modified | Added",
        "prop:EntityID > 0", "prop:entityid>=1000 + prop:EntityID<2000", "prop:EntityID = 1000", "prop:EntityID != 1000", "prop:EntityID=1000.0", "prop: EntityID <= 0", "!prop:EntityID > 0",
        "prop:EntityGroupIDs[1] > 0", "prop:EntityGroupIDs = 0", "prop:EntityGroupIDs != 0", "prop:EntityGroupIDs[x] = 0", "prop:EntityGroupIDs[99] = 0", "prop:EntityGroupIDs[-2] = 0",
        "prop:EntityData.EntityID > 0", "prop:EntityData.Nothing > 0", "prop:Name = part 1", "prop:ModelName != m000000", "prop:Position > 0,0,0", "prop:Position < 1,5", "prop:Position >= 0 , 0 , 0",
        "prop:Scale = 1", "prop:Variation > 1,5", "prop:InstanceID < x", "prop:InstanceID >", "prop:InstanceID", "prop:=1", "prop:Nothing = 1", "prop:IsShadowOnly = 1", "prop:IsShadowOnly = true",
        "prop:IsShadowOnly != False", "prop:MapStudioLayer = 4294967295", "prop:DrawGroups != 0", "prop:EventID >= -1", "prop:EventID>==1", "prop:EntityID = one", "prop:RegionID < 1e3", "prop:Shape = Box", "prop:Unk08 = NaN",
    ];

    public string Crate => "ed-map";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(MapCheckSearch).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>()
            .First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        LOC.Setup();
        LOC.Load();
        // Without a renderer the objects make no meshes
        var app = Blank<StudioCore.Smithbox>();
        app.CurrentBackend = RenderingBackend.OpenGL;
        StudioCore.Smithbox.Instance = app;

        var crates = Path.GetFullPath(Path.Join(root, "..", "crates"));
        var seed = 1;
        foreach (var (name, game, file, mapName) in Cases)
            fixtures.Json($"check_search/{name}.json", Run(game, file, File.ReadAllBytes(Path.Join(crates, file)), mapName, seed++));
        fixtures.Json("check_search/texts.json", Texts());
    }

    private static T Blank<T>() where T : class
    {
        var made = (T)RuntimeHelpers.GetUninitializedObject(typeof(T));
        GC.SuppressFinalize(made);
        return made;
    }

    ///------------------------------------------------------------
    /// A project
    ///------------------------------------------------------------
    private static MapEditorView NewView(ProjectType game)
    {
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } };
        project.Locator = new ProjectFileLocator(project);
        project.Locator.MapFiles.Entries = KnownMaps.Select(name => new FileDictionaryEntry { Filename = name, Path = $"/map/mapstudio/{name}.msb.dcx", Extension = "msb", Folder = "/map/mapstudio" }).ToHashSet();
        project.Handler = Blank<ProjectEditorHandler>();
        project.Handler.ParamEditor = Blank<ParamEditorScreen>();
        project.Handler.MapData = Blank<MapData>();
        project.Handler.ParamData = Blank<ParamData>();
        var bank = project.Handler.ParamData.PrimaryBank = Blank<ParamBank>();
        var tables = new[] { "NpcThinkParam", "NpcParam", "CharaInitParam", "MapMimicryEstablishmentParam", "RandomAppearParam" };
        typeof(ParamBank).GetField("_params", All).SetValue(bank, tables.ToDictionary(t => t, _ => NewParam()));

        var view = Blank<MapEditorView>();
        view.Project = project;
        view.ViewportActionManager = new ViewportActionManager();
        view.Editor = Blank<MapEditorScreen>();
        view.Editor.VanillaCompare = new MapVanillaCompare(project);
        return view;
    }

    /// <summary>The fields only matter for RandomAppearParam: the first rows have a slot.</summary>
    private static Param NewParam()
    {
        var param = new Param(PARAMDEF.XmlDeserialize(Path.Join("Assets", "PARAM", "NR", "Defs", "RandomAppearParam.xml"), true), false, ulong.MaxValue);
        foreach (var id in Rows)
        {
            var row = new Param.Row(id, null, param);
            row.SetRawData(new byte[param.RowSize]);
            var cell = row.Cells.First(c => c.Def.InternalName == "slot3");
            cell.Value = Convert.ChangeType(id == 101 ? 0 : 1, cell.Value.GetType());
            param.AddRow(row);
        }
        return param;
    }

    ///------------------------------------------------------------
    /// Edits
    ///------------------------------------------------------------
    /// <summary>Of an object by its place in the unchanged map. Without a path it is removed.</summary>
    private sealed record Edit(int Object, string Path, string Value);

    private static bool CanSet(Type type) => type == typeof(int) || type == typeof(uint) || type == typeof(short) || type == typeof(ushort)
        || type == typeof(byte) || type == typeof(sbyte) || type == typeof(float) || type == typeof(bool) || type == typeof(string) || type == typeof(Vector3);

    /// <summary>All values of an entry that can be set, by their paths.</summary>
    private static IEnumerable<(string Path, Type Type, Action<object> Set)> Fields(object owner, string before = "")
    {
        foreach (var property in owner.GetType().GetProperties(BindingFlags.Instance | BindingFlags.Public).Where(p => p.GetIndexParameters().Length == 0))
        {
            var type = property.PropertyType;
            var value = property.GetValue(owner);
            if (CanSet(type) && property.GetSetMethod() != null && property.Name != "Name")
                yield return (before + property.Name, type, v => property.SetValue(owner, v));
            else if (value is IList list && type.IsArray && CanSet(type.GetElementType()))
                for (var i = 0; i < list.Count; i++)
                {
                    var index = i;
                    yield return ($"{before}{property.Name}[{i}]", type.GetElementType(), v => list[index] = v);
                }
            else if (value != null && type.IsClass && type.IsNested && type.FullName.StartsWith("SoulsFormats.", StringComparison.Ordinal))
                foreach (var inner in Fields(value, $"{before}{property.Name}."))
                    yield return inner;
        }
    }

    private static string RandomText(Random dice, Type type, IReadOnlyList<string> names) => type switch
    {
        _ when type == typeof(string) => dice.Next(4) switch { 0 => "nobody", 1 => "", _ => names[dice.Next(names.Count)] },
        _ when type == typeof(bool) => dice.Next(2) == 0 ? "False" : "True",
        _ when type == typeof(float) => (dice.Next(-4000, 4000) / 16f).ToString(CultureInfo.InvariantCulture),
        _ when type == typeof(Vector3) => $"{dice.Next(-9, 9)},{dice.Next(-900, 900) / 8f},{dice.Next(-9, 9)}",
        _ => new[] { "0", "1", "2", "5", "60", "100", "101" }[dice.Next(7)],
    };

    private static object Parse(string text, Type type)
    {
        if (type == typeof(Vector3))
        {
            var parts = text.Split(',').Select(p => float.Parse(p, CultureInfo.InvariantCulture)).ToArray();
            return new Vector3(parts[0], parts[1], parts[2]);
        }
        return Convert.ChangeType(text, type, CultureInfo.InvariantCulture);
    }

    private static object Run(ProjectType game, string file, byte[] bytes, string mapName, int seed)
    {
        var view = NewView(game);
        var adapter = MsbGameAdapter.For(game);
        var map = new MapContainer(view, mapName);
        map.LoadMSB(adapter.Read(bytes));
        map.LoadState = MapListType.Loaded;
        var vanilla = adapter.Read(bytes);
        var stateType = typeof(MapVanillaCompare).GetNestedType("MapState", All);
        var state = Activator.CreateInstance(stateType, true);
        stateType.GetField("HasVanilla").SetValue(state, true);
        stateType.GetField("VanillaEntries").SetValue(state, vanilla.Parts.GetEntries().Cast<IMsbEntry>().Concat(vanilla.Regions.GetEntries()).Concat(vanilla.Events.GetEntries()).ToList());
        var compare = view.Editor.VanillaCompare;
        ((IDictionary)typeof(MapVanillaCompare).GetField("States", All).GetValue(compare)).Add(map, state);

        var objects = map.Objects.ToArray();
        foreach (var entity in objects)
        {
            GC.SuppressFinalize(entity);
            entity.CachedAliasName = "";
        }
        var dice = new Random(seed);
        var entries = Enumerable.Range(0, objects.Length).Where(i => MsbDiff.ListOf(objects[i].WrappedObject) != null).ToArray();
        var names = entries.Select(i => objects[i].Name).Where(n => !string.IsNullOrEmpty(n)).ToArray();
        var edits = new List<Edit>();
        void Set(int index, string path, string text)
        {
            var field = Fields(objects[index].WrappedObject).FirstOrDefault(f => f.Path == path);
            if (field.Path == null)
                return;
            field.Set(Parse(text, field.Type));
            edits.Add(new(index, path, text));
        }
        for (var i = 0; i < 40; i++)
        {
            var index = entries[dice.Next(entries.Length)];
            var fields = Fields(objects[index].WrappedObject).ToArray();
            var field = fields[dice.Next(fields.Length)];
            Set(index, field.Path, RandomText(dice, field.Type, names));
        }
        foreach (var index in entries.Where(_ => dice.Next(3) == 0))
        {
            var ids = new[] { "EntityID", "EntityData.EntityID", "Common_EntityID" };
            foreach (var path in ids)
                Set(index, path, (1000 + dice.Next(entries.Length)).ToString());
            foreach (var path in new[] { "ThinkParamID", "NPCParamID", "CharaInitID", "ChameleonParamID" })
                Set(index, path, new[] { "-1", "1000", "1002", "61001" }[dice.Next(4)]);
            foreach (var path in new[] { "EntityData.VariationAlsoPlus10", "EntityData.Variation", "UnkA8Data.ScenarioPlacementKey0", "UnkA8Data.ScenarioPlacementKey1" })
                Set(index, path, dice.Next(3).ToString());
            Set(index, "EntityData.RandomAppearParamID", dice.Next(99, 104).ToString());
        }
        foreach (var index in entries.Where(i => objects[i].WrappedObject is MSBE.Part.ConnectCollision))
        {
            if (dice.Next(2) == 0)
                Set(index, "MapID[0]", dice.Next(4) == 0 ? "255" : dice.Next(8, 14).ToString());
            Set(index, "MapID[1]", dice.Next(0, 90).ToString());
            Set(index, "UnkT08", dice.Next(0, 31).ToString());
            Set(index, "UnkT0A", dice.Next(9, 13).ToString());
            if (dice.Next(4) == 0)
                Set(index, "CollisionName", "");
        }
        // Names that others have, and new ones
        for (var i = 0; i < 6; i++)
        {
            var index = entries[dice.Next(entries.Length)];
            var name = i < 2 ? $"new {i}" : names[dice.Next(names.Length)];
            objects[index].Name = name;
            edits.Add(new(index, "Name", name));
        }
        foreach (var index in Enumerable.Range(0, 3).Select(_ => entries[dice.Next(entries.Length)]).Distinct())
        {
            map.Objects.Remove(objects[index]);
            edits.Add(new(index, null, null));
        }

        int At(Entity entity) => Array.IndexOf(objects, entity);
        return new
        {
            Game = game.ToString(), File = file, Map = mapName, Edits = edits,
            Issues = MapCheck.Run(view.Project, [map]).Select(i => $"{At(i.Entity)} {i.Kind} {i.Severity} {i.Describe()}").ToArray(),
            Statuses = map.Objects.Where(o => o is MsbEntity).ToDictionary(o => At(o).ToString(), o => compare.GetStatus(o).ToString()),
            Differences = map.Objects.Where(o => compare.GetDiffs(o).Count > 0).ToDictionary(o => At(o).ToString(), o => compare.GetDiffs(o)
                .Select(d => $"{d.Path}|{MapVanillaCompare.Format(d.Current)}|{MapVanillaCompare.Format(d.Vanilla)}|{MapVanillaCompare.CanRevert(d)}").ToArray()),
            Removed = compare.GetRemoved(map).Select(e => $"{e.GetType().Name} {e.Name}").ToArray(),
            Searches = Searches.SelectMany(text => new[] { false, true }.Select(exact => Search(view, map, text, exact, At))).ToArray(),
        };
    }

    private static object Search(MapEditorView view, MapContainer map, string text, bool exact, Func<Entity, int> at)
    {
        var search = new MapContentTreeSearch(view) { SearchInput = text, ExactMatch = exact };
        search.BeginFrame(map);
        typeof(MapContentTreeSearch).GetMethod("UpdateProblems", All).Invoke(search, [map]);
        var problems = (List<string>)typeof(MapContentTreeSearch).GetField("_problems", All).GetValue(search);
        return new { Text = text, Exact = exact, Found = map.Objects.Where(o => search.ContentFilter(map, o)).Select(at).ToArray(), Problems = problems.Select(p => p.Split('\n')[0]).ToArray() };
    }

    /// <summary>Floats as they are shown, by their bits.</summary>
    private static object Texts()
    {
        var dice = new Random(3);
        float[] special = [0, -0f, 1, 0.00005f, 0.00004999f, -0.00001f, 1234.56789f, 99999.996f, 1e9f, 1.5e-7f, 0.1f, 16777216, float.NaN, float.PositiveInfinity];
        var floats = special.Concat(Enumerable.Range(0, 400).Select(i => (float)((dice.NextDouble() - 0.5) * Math.Pow(10, dice.Next(-5, 9)))));
        return floats.Select(f => $"{BitConverter.SingleToUInt32Bits(f)}={MapVanillaCompare.Format(f)}").ToArray();
    }
}
