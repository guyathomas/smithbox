using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.MapEditor;
using StudioCore.Editors.ParamEditor;
using System.Reflection;
using System.Text;
using System.Text.Json;

namespace Smithbox.Parity.MapMetaFixtures;

/// <summary>
/// What the Map Editor knows about the fields of map entries, the lists in Assets/MSB, and the lists a project keeps. The
/// shipped files are too large to repeat, so there is a hash of each.
/// </summary>
public sealed class MapMeta : IFixtureGenerator
{
    public string Crate => "sb-maps";

    private static readonly (ProjectType Game, Type Map)[] Games =
    [
        (ProjectType.DES, typeof(MSBD)), (ProjectType.DS1, typeof(MSB1)), (ProjectType.DS1R, typeof(MSB1)), (ProjectType.DS2, typeof(MSB2)),
        (ProjectType.DS2S, typeof(MSB2)), (ProjectType.BB, typeof(MSBB)), (ProjectType.DS3, typeof(MSB3)), (ProjectType.SDT, typeof(MSBS)),
        (ProjectType.ER, typeof(MSBE)), (ProjectType.AC6, typeof(MSB_AC6)), (ProjectType.NR, typeof(MSB_NR)), (ProjectType.DB_NT, typeof(MSB_DB_NT)),
        (ProjectType.DB, null)
    ];

    // The same as in tests/meta.rs
    private const string Odd = "Zoë's \"q\" <a> & b+c \\ / \t\n\u0001\u007f` 日本 \U0001F600 \u2028\u00a0 é";

    private Fixtures _fixtures;
    private string _temp;
    private int _projects;

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        var root = typeof(MapMeta).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data", "Assets")));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        CFG.Current.Developer.Developer_Enable_Tools = false;
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });

        _temp = Directory.CreateTempSubdirectory("MapMeta").FullName;
        try
        {
            Metas();
            _fixtures.Json("meta/cases.json", Cases());
            Lists();
            Names();
            Groups();
            Presets();
            Pins();
            Filters();
        }
        finally
        {
            Directory.Delete(_temp, true);
        }
    }

    private ProjectEntry Open(ProjectType game, params (string Path, string Text)[] files)
    {
        var folder = Path.Join(_temp, $"{_projects++}");
        Directory.CreateDirectory(folder);
        foreach (var (path, text) in files)
        {
            Directory.CreateDirectory(Path.GetDirectoryName(Path.Join(folder, path)));
            File.WriteAllText(Path.Join(folder, path), text);
        }
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game, ProjectPath = folder, DataPath = folder } };
        project.Handler = new ProjectEditorHandler(project) { MapData = new MapData(project) };
        return project;
    }

    private static string Text(ProjectEntry project, string path) => File.ReadAllText(Path.Join(project.Descriptor.ProjectPath, path));

    private static string Hash(IEnumerable<string> lines)
    {
        var hash = 0xcbf29ce484222325UL;
        foreach (var b in lines.SelectMany(line => Encoding.UTF8.GetBytes(line + "\n")))
            hash = (hash ^ b) * 0x100000001b3UL;
        return hash.ToString("x16");
    }

    ///------------------------------------------------------------
    /// META
    ///------------------------------------------------------------
    private void Metas()
    {
        var files = new Dictionary<string, object>();
        var types = new Dictionary<string, object>();
        var samples = new List<object>();
        foreach (var (game, map) in Games)
        {
            var meta = new MsbMeta(Open(game));
            meta.Setup().Wait();
            files[game.ToString()] = meta._MsbMetas.OrderBy(m => m.Key, StringComparer.Ordinal).ToDictionary(m => m.Key, m => Hash(Lines(m.Value)));
            types[game.ToString()] = EntryTypes(map).OrderBy(t => t.FullName, StringComparer.Ordinal).ToDictionary(t => $"{t}", t => TypeHash(meta, t));

            void Sample(Type type, string field) => samples.Add(new { Game = game.ToString(), Type = $"{type}", Field = field, Meta = Line(meta.GetFieldMeta(field, type)), Wiki = meta.GetMeta(type, false).Wiki });
            void Param(string type, string field) => samples.Add(new { Game = game.ToString(), Param = type, Field = field, Meta = Line(meta.GetParamFieldMeta(field, $"Param_{type}")), Wiki = meta.GetParamMeta($"Param_{type}").Wiki });
            switch (game)
            {
                case ProjectType.ER:
                    Sample(typeof(MSBE.Part.Asset), "EntityID");
                    Sample(typeof(MSBE.Part.Enemy), "NPCParamID");
                    Sample(typeof(MSBE.Part.Enemy), "TalkID");
                    Sample(typeof(MSBE.Part.Enemy), "nothing");
                    Sample(typeof(MSBE.Part.GparamConfigStruct), "LightSetID");
                    Sample(typeof(MSBE.Part), "EntityID");
                    Sample(typeof(MSBE.Event.Generator), "GenType");
                    Sample(typeof(MSB.Shape.Box), "Width");
                    Sample(typeof(BTL.Light), "Position");
                    Sample(typeof(BTL), "Position");
                    Sample(typeof(int), "Position");
                    break;
                case ProjectType.DS1:
                    Sample(typeof(MSB1.Part.Collision), "LightID");
                    break;
                case ProjectType.DS2:
                    Param("GENERATOR_MERGED_PARAM", "GeneratorRegistParam");
                    Param("GENERATOR_REGIST_PARAM", "SpawnState");
                    break;
                case ProjectType.DS2S:
                    Sample(typeof(BTAB.Entry), "PartName");
                    Sample(typeof(MSB2.Part.Object), "ObjectInstanceID");
                    Param("GENERATOR_MERGED_PARAM", "GeneratorRegistParam");
                    Param("nothing", "SpawnState");
                    break;
            }
        }
        _fixtures.Json("meta/files.json", files);
        _fixtures.Json("meta/types.json", types);
        _fixtures.Json("meta/samples.json", samples);
    }

    private static IEnumerable<string> Lines(MapEntityPropertyMeta meta) => meta.Fields.OrderBy(f => f.Key, StringComparer.Ordinal)
        .Select(f => $"{f.Key}|{Line(f.Value)}").Prepend(meta.Wiki);

    private static string TypeHash(MsbMeta meta, Type type)
    {
        var fields = new MapPropertyCache().GetCachedProperties(type).Select(p => $"{p.Name}|{Line(meta.GetFieldMeta(p.Name, type))}");
        return Hash(fields.Prepend(meta.GetMeta(type, false).Wiki));
    }

    /// <summary>Everything the C# keeps of a field but MapRef, which nothing uses. "-" when there is nothing about it.</summary>
    private static string Line(MapEntityPropertyFieldMeta field)
    {
        if (field.IsEmpty)
            return "-";
        static string Reference(string name, int offset, string condition, int value) => $"{name}+{offset}" + (condition == null ? "" : $"({condition}={value})");
        bool[] flags =
        [
            field.IsBool, field.IsPadding, field.IsUnknown, field.IsObsolete, field.IsHidden, field.ArrayProperty, field.IndexProperty, field.PositionProperty,
            field.RotationProperty, field.ScaleProperty, field.EntityIdentifierProperty, field.ShowParticleList, field.ShowSoundList, field.ShowEventFlagList,
            field.ShowTalkList, field.ShowSpawnStateList, field.ShowModelLinkButton
        ];
        var own = field.EnumType != null && field._parent.EnumList.TryGetValue(field.EnumType, out var found) ? string.Concat(found.Values.Select(v => $"{v.Key}={v.Value};")) : "";
        return string.Join("|",
            field.AltName, field.Wiki, string.Join(",", field.ParamRef.Select(r => Reference(r.ParamName, r.Offset, r.ConditionField, r.ConditionValue))), field.SpecialHandling,
            string.Join(",", field.FmgRef.Select(r => Reference(r.fmg, r.offset, r.conditionField, r.conditionValue))), field.EnumType ?? "", own,
            string.Concat(flags.Select(f => f ? '1' : '0')), field.EsdRef);
    }

    /// <summary>The classes of the entries, and of the objects in them.</summary>
    private static HashSet<Type> EntryTypes(Type map)
    {
        var types = new HashSet<Type>();
        if (map == null)
            return types;
        void Add(Type type)
        {
            if (type.IsArray)
                type = type.GetElementType();
            else if (type.IsGenericType)
                type = type.GetGenericArguments()[0];
            if (!type.IsClass || type.Assembly != typeof(MSB).Assembly)
                return;
            if (type.IsAbstract)
            {
                foreach (var kind in type.Assembly.GetTypes().Where(t => t.IsSubclassOf(type) && !t.IsAbstract))
                    Add(kind);
            }
            else if (types.Add(type))
            {
                foreach (var property in new MapPropertyCache().GetCachedProperties(type))
                    Add(property.PropertyType);
            }
        }
        static IEnumerable<Type> Nested(Type type) => type.GetNestedTypes().SelectMany(t => Nested(t).Prepend(t));
        foreach (var type in Nested(map).Where(t => t.IsAssignableTo(typeof(IMsbEntry)) && t.IsClass && !t.IsAbstract))
            Add(type);
        // The poses and trees, which are no IMsbEntry
        foreach (var property in map.GetProperties().Where(p => p.PropertyType.IsGenericType && p.PropertyType.GetGenericTypeDefinition() == typeof(List<>)))
            Add(property.PropertyType);
        return types;
    }

    private object Cases()
    {
        string[] attributes =
        [
            "AltName=\"A\" Wiki=\"a\\nb\n c\r\n\td&#10;e &amp;\"", "AltName=\"\"", "ParamRef=\"NpcParam,Bullet(kind=1),ItemLot+100, Spaced + 5 ( kind = -2 ) \"", "ParamRef=\"\"", "ParamRef=\"A,,B\"",
            "ParamRef=\"A(kind)\"", "ParamRef=\"A(kind=x)\"", "ParamRef=\"A(kind=1\"", "ParamRef=\"A+x\"", "ParamRef=\"A+1+2\"", "ParamRef=\"A(b=1=2)\"", "ParamRef=\"A+99999999999\"", "ParamRef=\"A+-7\"", "ParamRef=\"A( kind =\u00A05\u2003)\"",
            "ParamRef=\"A,\n    B,\r\n\tC\"", "FmgRef=\"Title,Text+1(kind=3)\"", "FmgRef=\"A(kind)\"", "Enum=\"E\"", "Enum=\"F\"", "Enum=\"\"", "MapRef=\"Part-Part\"",
            "TalkAlias=\"\"", "TalkAlias=\"\" EsdRef=\"MapGimmickParam\"", "TalkAlias=\"\" EsdRef=\"\"", "EsdRef=\"Talk\"",
            "ParamRef=\"A\" SpecialHandling=\"BankParam\"", "ParamRef=\"A\" SpecialHandling=\"MapParam\"", "ParamRef=\"A\" SpecialHandling=\"ObjectInstanceParam\"", "isbool=\"\" altname=\"x\""
        ];
        // Each alone, so that none is taken for another
        string[] flags =
        [
            "IsBool", "Padding", "Unknown", "Obsolete", "Hidden", "ArrayProperty", "IndexProperty", "PositionProperty", "RotationProperty", "ScaleProperty", "EntityIdentifier", "ParticleAlias", "SoundAlias",
            "FlagAlias", "SpawnStates", "ModelNameLink"
        ];
        const string enums = "<Enums><!-- c --><Enum Name=\"E\"><Option Value=\"1\" Name=\"One\"/><Option Value=\"2\" Name=\"Two\"/><Option Value=\"1\" Name=\"Uno\"/><Option Name=\"no value\"/><Other/></Enum><Odd Name=\"G\"/></Enums>";
        var texts = attributes.Concat(flags.Select(f => $"{f}=\"false\"")).Select(a => $"<MSBMETA XmlVersion=\"0\">{enums}<Field><a {a} /></Field></MSBMETA>").Concat(
        [
            "<MSBMETA XmlVersion=\"1\" />", "<MSBMETA />", "<OTHER XmlVersion=\"0\" />", "", "<MSBMETA XmlVersion=\"0\">", "<MSBMETA XmlVersion=\" 0\"/>", "<MSBMETA XmlVersion=\"x\"/>",
            "<MSBMETA XmlVersion=\"0\"><Self Wiki=\"1\\n2\"/><Self Wiki=\"3\"/><Field><a AltName=\"1\"/></Field><Field><b AltName=\"2\"/></Field></MSBMETA>",
            "<MSBMETA XmlVersion=\"0\"><Field><!-- c --><a AltName=\"1\"/>text<a AltName=\"2\"/></Field></MSBMETA>",
            "<MSBMETA XmlVersion=\"0\"><Enums><Enum Name=\"E\"/><Enum Name=\"E\"/></Enums><Field><a Enum=\"E\"/></Field></MSBMETA>",
            "<MSBMETA XmlVersion=\"0\"><Enums><Enum><Option Value=\"1\" Name=\"One\"/></Enum></Enums><Field><a Enum=\"\"/></Field></MSBMETA>",
            "<MSBMETA XmlVersion=\"0\"><Enums><Enum Name=\"E\"><Option Value=\"1\"/></Enum></Enums><Field><a Enum=\"E\"/></Field></MSBMETA>",
            "<MSBMETA XmlVersion=\"0\"><Field><a><AltName>x</AltName></a></Field></MSBMETA>"
        ]);
        return texts.Select(text =>
        {
            var file = Path.Join(_temp, "meta.xml");
            File.WriteAllText(file, text);
            try
            {
                return new { Text = text, Lines = Lines(new MapEntityPropertyMeta(file)).ToArray() };
            }
            catch (Exception)
            {
                return new { Text = text, Lines = (string[])null };
            }
        }).ToArray();
    }

    ///------------------------------------------------------------
    /// Lists
    ///------------------------------------------------------------
    private void Lists()
    {
        const string states = "{\"id\":\"100\",\"name\":\"Mine\",\"states\":[{\"value\":\"7\",\"name\":\"Seven\"}]}";
        const string newer = "{\"id\":\"999\",\"id\":\"998\",\"new\":1,\"states\":[]}";
        const string mask = "{\"model\":\"AEG099_600\",\"section_one\":[{\"mask\":\"00\",\"name\":\"" + "日本" + "\"}],\"section_two\":[],\"section_three\":[]}";
        var files = new List<(string Path, string Text)>
        {
            (".smithbox/Assets/MSB/DS2S/Spawn States/a.json", states), (".smithbox/Assets/MSB/DS2S/Spawn States/b.json", newer), (".smithbox/Assets/MSB/DS2S/Spawn States/c.json", "{\"id\":"),
            (".smithbox/Assets/MSB/ER/Asset Masks/a.json", mask), (".smithbox/Project/Map Object Names/m10_00_00_00.json", "{\"Name\":\"m10_00_00_00\",\"Entries\":[{\"ID\":\"a\",\"Name\":\"A\"}]}")
        };
        var result = new Dictionary<string, object>();
        foreach (var (game, _) in Games)
        {
            result[game.ToString()] = ListsOf(Open(game));
            if (game is ProjectType.DS2S or ProjectType.ER)
                result[$"{game} project"] = ListsOf(Open(game, [.. files]));
        }
        _fixtures.Json("meta/lists.json", new { Files = files.ToDictionary(f => f.Path, f => f.Text), Lists = result });
    }

    private static object ListsOf(ProjectEntry project)
    {
        var data = project.Handler.MapData;
        Task.WaitAll(data.SetupAssetMasks(), data.SetupSpawnStates(), data.SetupSpeedTreeList(), data.SetupGrassList(), data.SetupMapObjectNames());
        static IEnumerable<string> Section(List<AssetMaskSection> section) => section.Select(s => $"{s.mask}={s.name}").Append("");
        return new
        {
            AssetMasks = Hash(data.AssetMasks.List.OrderBy(e => e.model, StringComparer.Ordinal)
                .SelectMany(e => Section(e.section_one).Prepend(e.model).Concat(Section(e.section_two)).Concat(Section(e.section_three)))),
            SpawnStates = Hash(data.SpawnStates.List.OrderBy(e => e.id, StringComparer.Ordinal).SelectMany(e => e.states.Select(s => $"{s.value}={s.name}").Prepend($"{e.id} {e.name}"))),
            SpeedTrees = data.SpeedTreeList.Entries.Count,
            Grass = data.GrassList.Entries.Count,
            Names = Hash(data.MapObjectNameLists.OrderBy(e => e.Key, StringComparer.Ordinal).SelectMany(e => e.Value.Entries.Select(n => $"{n.ID}={n.Name}").Prepend(e.Key)))
        };
    }

    private void Names()
    {
        const string folder = ".smithbox/Project/Map Object Names";
        void Save(string name, ProjectEntry project, string map) => _fixtures.Bytes($"meta/names/{name}.json", File.ReadAllBytes(Path.Join(project.Descriptor.ProjectPath, folder, $"{map}.json")));

        // Over the names that come with the program
        var project = Open(ProjectType.ER);
        var data = project.Handler.MapData;
        data.SetupMapObjectNames().Wait();
        data.UpdateMapObjectName("m10_01_00_00", "教会穴", Odd);
        data.UpdateMapObjectName("m10_01_00_00", Odd, "new");
        Save("shipped", project, "m10_01_00_00");
        data.UpdateMapObjectName("m99_00_00_00", "a", "A");
        Save("new_map", project, "m99_00_00_00");
        // As EntRenameAction.MoveCommunityName
        data.UpdateMapObjectName("m99_00_00_00", "b", data.GetMapObjectName("m99_00_00_00", "a"));
        data.UpdateMapObjectName("m99_00_00_00", "a", "");
        Save("renamed", project, "m99_00_00_00");

        const string twice = "{\"Entries\":[{\"Name\":\"1\",\"ID\":\"a\"},{\"ID\":\"b\",\"Name\":\"2\"},{\"ID\":\"a\",\"Name\":\"3\",\"Name\":\"4\"}],\"Name\":\"m10_00_00_00\"}";
        project = Open(ProjectType.ER, ($"{folder}/m10_00_00_00.json", twice));
        data = project.Handler.MapData;
        data.SetupMapObjectNames().Wait();
        var before = new[] { "a", "b", "c" }.ToDictionary(n => n, n => data.GetMapObjectName("m10_00_00_00", n));
        data.UpdateMapObjectName("m10_00_00_00", "a", "5");
        Save("twice", project, "m10_00_00_00");
        _fixtures.Json("meta/names.json", new { Text = twice, Names = before });
    }

    /// <summary>What the C# makes of odd files: the file it saves after reading them.</summary>
    private object Reread(string path, string[] texts, Func<ProjectEntry, string> save) => texts.Select(text => new { Text = text, Saved = save(Open(ProjectType.ER, (path, text))) }).ToArray();

    private void Groups()
    {
        const string path = ".smithbox/MSB/Map Groups.json";
        static SelectionGroupsTool Tool(ProjectEntry project)
        {
            project.Handler.MapData.SetupMapGroupsList().Wait();
            return new SelectionGroupsTool(null, project);
        }

        var project = Open(ProjectType.ER);
        Tool(project);
        _fixtures.Bytes("meta/groups/empty.json", Encoding.UTF8.GetBytes(Text(project, path)));
        var tool = Tool(project);
        var maps = project.Handler.MapData.MapGroupsList.List;
        maps["m10_00_00_00"] = new MapGroups { MapID = "m10_00_00_00", Groups = [new() { GUID = "1-2", Name = Odd, Objects = ["a", "b", "c"] }, new() { GUID = "3", Name = "Empty" }] };
        maps[Odd] = new MapGroups { MapID = Odd };
        tool.SaveMapGroups();
        _fixtures.Bytes("meta/groups/full.json", Encoding.UTF8.GetBytes(Text(project, path)));
        tool.UpdateMapGroupEntry("a", "z");
        _fixtures.Bytes("meta/groups/renamed.json", Encoding.UTF8.GetBytes(Text(project, path)));

        string[] texts =
        [
            "{}", "{\"List\":{\"b\":{\"Groups\":[]},\"a\":{\"MapID\":\"x\",\"MapID\":\"y\"},\"b\":{\"MapID\":\"twice\"}}}", "{\"List\":{\"a\":{\"MapID\":\"a\",\"Groups\":[{\"Name\":\"n\",\"Objects\":[\"\\u65e5\",\"\"]}]}}}",
            "[]", "{\"List\":[]}", "", "{\"list\":{\"a\":{}}}", "\uFEFF{\"List\":{}}", "{\"List\":{},}"
        ];
        _fixtures.Json("meta/groups.json", Reread(path, texts, p =>
        {
            Tool(p).SaveMapGroups();
            return WithoutNulls(Text(p, path));
        }));
    }

    /// <summary>Texts that the file doesn't have are null in C#, and empty in Rust.</summary>
    private static string WithoutNulls(string text) => text.Replace(": null", ": \"\"");

    private void Presets()
    {
        const string path = ".smithbox/MSB/Display Groups.json";
        var project = Open(ProjectType.ER);
        var store = new DisplayGroupPresetStore(project);
        store.Store("First", [1, 0, uint.MaxValue, 4]);
        store.Store(Odd, []);
        store.Store("FIRST", [5]);
        _fixtures.Bytes("meta/presets/stored.json", Encoding.UTF8.GetBytes(Text(project, path)));
        store.Remove(store.Find("first"));
        _fixtures.Bytes("meta/presets/removed.json", Encoding.UTF8.GetBytes(Text(project, path)));

        string[] texts =
        [
            "null", "{}", "{\"LastUsed\":null,\"Presets\":null}", "{\"Presets\":[null,{\"Name\":\"a\",\"Groups\":[1,2]},{\"Groups\":[3]}],\"LastUsed\":\"a\"}", "{\"Presets\":[{\"Name\":\"a\",\"Groups\":[-1]}]}",
            "{\"Presets\":[{\"Name\":\"a\",\"Groups\":[4294967296]}]}", "{\"Presets\":[{\"Name\":\"a\",\"Groups\":[1.5]}]}", "{\"Presets\":{}}", "{\"LastUsed\":5}", "x"
        ];
        _fixtures.Json("meta/presets.json", Reread(path, texts, p =>
        {
            var read = new DisplayGroupPresetStore(p);
            typeof(DisplayGroupPresetStore).GetMethod("Save", BindingFlags.Instance | BindingFlags.NonPublic).Invoke(read, null);
            return Text(p, path);
        }));
    }

    private void Pins()
    {
        const string path = ".smithbox/MSB/Pinned Maps.json";
        string[] texts =
        [
            "null", "{}", "{\"Maps\":null}", "{\"Maps\":[\"m20\",\"\",null,\"m10\",\"m20\",\"M10\",\"m10_00\",\"\uFF5E\",\"\U0001F600\",\"é\"]}", "{\"Maps\":[1]}", "{\"Maps\":\"m10\"}", "[\"m10\"]"
        ];
        _fixtures.Json("meta/pins.json", Reread(path, texts, p =>
        {
            PinnedMapStore.For(p).Pin([Odd]);
            return Text(p, path);
        }));
    }

    private void Filters()
    {
        const string path = ".smithbox/MSB/Map List Filters.json";
        var project = Open(ProjectType.ER);
        var tool = new MapListFilterTool(null, project);
        _fixtures.Bytes("meta/filters/empty.json", Encoding.UTF8.GetBytes(Text(project, path)));
        tool.QuickFilterCollection.Entries.Add(new MapListFilterSet { ID = Guid.Parse("0f8fad5b-d9cb-469f-a165-70867728950e"), Type = FilterType.OR, Name = Odd, Entries = ["m10.*", ""] });
        tool.QuickFilterCollection.Entries.Add(new MapListFilterSet { Name = "", Entries = [] });
        tool.SaveFilterListCollection();
        _fixtures.Bytes("meta/filters/full.json", Encoding.UTF8.GetBytes(Text(project, path)));

        string[] texts =
        [
            "{\"Entries\":[{\"Type\":7,\"Name\":\"n\",\"Entries\":[\"a\"]}]}", "{\"Entries\":[{\"Type\":\"OR\",\"Name\":\"n\",\"Entries\":[]}]}", "{\"Entries\":[{\"Type\":1,\"Type\":0,\"Name\":\"n\",\"Entries\":[]}]}", "{\"Entries\":[]} x"
        ];
        _fixtures.Json("meta/filters.json", Reread(path, texts, p =>
        {
            new MapListFilterTool(null, p).SaveFilterListCollection();
            return Text(p, path);
        }));
    }
}
