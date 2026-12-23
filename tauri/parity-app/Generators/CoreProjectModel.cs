using System.Globalization;
using System.Reflection;
using System.Text;
using System.Text.Json;
using Microsoft.Extensions.Logging;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MetadataEditor;

namespace Smithbox.Parity.CoreProjectModelFixtures;

/// <summary>
/// The project files, the file lists of every game with its real dictionary, the aliases, and what each game has.
/// Long lists are written as their length and a hash.
/// </summary>
public sealed class CoreProjectModel : IFixtureGenerator
{
    public string Crate => "sb-project";

    private static readonly JsonSerializerOptions Json = (JsonSerializerOptions)typeof(CFG).Assembly
        .GetType("StudioCore.Application.ProjectJsonSerializerContext")
        .GetProperty("Options").GetValue(typeof(CFG).Assembly
            .GetType("StudioCore.Application.ProjectJsonSerializerContext")
            .GetProperty("Default", BindingFlags.Public | BindingFlags.Static).GetValue(null));

    private Fixtures _fixtures;

    private static ProjectType[] Games => Enum.GetValues<ProjectType>();

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        _fixtures = fixtures;

        // The application reads its assets beside the program
        var project = typeof(CoreProjectModel).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(project, "..", "..", "src", "Smithbox.Data"));
        var assets = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(assets))
            Directory.CreateSymbolicLink(assets, Path.Join(data, "Assets"));
        Environment.CurrentDirectory = data;
        Startup.Current ??= new Startup();
        CFG.Current = new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });

        Profiles();
        Editors();
        Orders();
        Descriptors();

        var temp = Directory.CreateTempSubdirectory("CoreProjectModel").FullName;
        try
        {
            Locators(temp);
            Aliases(temp);
            Profile(temp);
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private void Write(string name, object value) => _fixtures.Json($"project_model/{name}.json", value);

    private void Text(string name, string text) => _fixtures.Bytes($"project_model/{name}", Encoding.UTF8.GetBytes(text));

    private void Profiles() => Write("profiles", Games.Select(game =>
    {
        var profile = GameProfile.For(game);
        return new
        {
            Game = ProjectUtils.GetGameDirectory(game), FileDictionary = profile.FileDictionaryName ?? "", profile.Ds2Layout, profile.LowDetailArchives,
            profile.LooseMapPieces, profile.MapAreaFolders, MapCollision = profile.MapCollision.ToString(), Navmesh = profile.Navmesh.ToString(),
            AssetLayout = profile.AssetLayout.ToString(), profile.AssetsPerMap
        };
    }));

    private void Editors()
    {
        var editors = new (string Id, Func<ProjectType, bool> Supports)[]
        {
            ("file", EditorConditions.SupportsFileBrowser), ("map", EditorConditions.SupportsMapEditor),
            ("model", EditorConditions.SupportsModelEditor), ("material", EditorConditions.SupportsMaterialEditor),
            ("texture", EditorConditions.SupportsTextureViewer), ("fx", EditorConditions.SupportsFxEditor),
            ("hkx", EditorConditions.SupportsHavokEditor), ("tae", EditorConditions.SupportsTimeActEditor),
            ("cutscene", EditorConditions.SupportsCutsceneEditor), ("animation", EditorConditions.SupportsAnimationEditor),
            ("behavior", EditorConditions.SupportsBehaviorEditor), ("param", EditorConditions.SupportsParamEditor),
            ("projectile", EditorConditions.SupportsProjectileEditor), ("facegen", EditorConditions.SupportsFaceGenEditor),
            ("text", EditorConditions.SupportsTextEditor), ("gparam", EditorConditions.SupportsGraphicsParamEditor),
            ("emevd", EditorConditions.SupportsEmevdEditor), ("esd", EditorConditions.SupportsEsdEditor),
            ("lua", EditorConditions.SupportsLuaEditor), ("sound", EditorConditions.SupportsSoundEditor),
            ("fx playback", EditorConditions.SupportsFxPlayback), ("bhv", EditorConditions.UsesBhvBehaviors),
            ("wwise", EditorConditions.UsesWwise),
        };
        Write("editors", editors.ToDictionary(e => e.Id, e => Games.Where(g => e.Supports(g)).Select(ProjectUtils.GetGameDirectory)));
    }

    private void Orders()
    {
        string[] names =
        [
            "", " ", "a", "A", "b", "B", "a b", "a-b", "a_b", "ab", "aB", "Ab", "AB", "a.b", "a1", "a10", "a2", "a02", "a002", "_a", "-a", "1", "10", "2", "02",
            "c0000", "c0000_a00_hi", "c0000-a00", "C0000_A00", "m10_00_00_00", "m10_00_00_00_000000", "m10_00_00_01", "item", "item_dlc01", "item_dlc02",
            "é", "e", "f", "É", "ß", "ss", "日本", "ひらがな", "カタカナ", "한국", "中文", "Ω", "я", "a+b", "a~b", "a!b", "a(b", "a'b", "a#b", "a@b", "a$b", "a%b",
            "file:2147483647", "file:99999999999999999999", "file:00099999999999999999999", "file:3", "\u00e9clair", "e\u0301clair", "eclair", "x\u200by", "xy"
        ];
        Write("orders", new
        {
            Culture = names.OrderBy(n => n),
            Natural = names.Select(n => new AliasEntry { ID = n }).OrderBy(e => e, Comparer<AliasEntry>.Create((a, b) => a.CompareTo(b))).Select(e => e.ID)
        });
    }

    ///------------------------------------------------------------
    /// Project files
    ///------------------------------------------------------------
    private void Descriptors()
    {
        var id = Guid.Parse("0f8fad5b-d9cb-469f-a165-70867728950e");
        Text("descriptors/default.json", JsonSerializer.Serialize(new ProjectDescriptor { ProjectGUID = id }, Json));

        var full = new ProjectDescriptor
        {
            ProjectGUID = id, ProjectName = "Zoë's \"mod\" <1> & 日本 \U0001F600", ProjectPath = @"D:\Mods\Zoë", DataPath = "/games/ELDEN RING/Game",
            ProjectType = ProjectType.ER, AutoSelect = true, ImportedParamRowNames = true, FolderTag = "a+b",
            PinnedParams = ["NpcParam", "Bullet"], PinnedRows = new() { ["NpcParam"] = [100, -1], ["Bullet"] = [] },
            PinnedFields = new() { ["NpcParam"] = ["nameId"] }, DirectMergeSources = ["a", "b"], DirectMergeOutputPath = "c",
        };
        full.EnableAllEditors();
        full.EnableSoundEditor = false;
        Text("descriptors/full.json", JsonSerializer.Serialize(full, Json));

        foreach (var (name, type) in new[] { ("er", ProjectType.ER), ("ds2s", ProjectType.DS2S), ("ds3", ProjectType.DS3) })
        {
            var entry = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Zoë", DataPath = "/game", ProjectType = type } };
            Text($"descriptors/project-{name}.json", JsonSerializer.Serialize(new LegacyProjectDescriptor(entry), Json));
        }

        const string head = "{\"ProjectName\":\"Old\",\"GameRoot\":\"C:\\\\Game\",\"GameType\":5,\"UseLooseParams\":true,\"LastFmgLanguageUsed\":null,\"PinnedParams\":[\"NpcParam\"],";
        var pairs = head + "\"PinnedRows\":{\"NpcParam\":[1,2],\"Bullet\":null},\"PinnedFields\":{\"NpcParam\":[\"hp\"]}}";
        var lists = head + "\"PinnedRows\":[1,2],\"PinnedFields\":[\"hp\"]}";
        Text("descriptors/import-pairs.json", pairs);
        Text("descriptors/import-lists.json", lists);
        // The id and the folder are set by the test
        var withPairs = new ProjectDescriptor(JsonSerializer.Deserialize<LegacyProjectDescriptor>(pairs, Json), "/x/project.json") { ProjectGUID = id, ProjectPath = "" };
        var withLists = new ProjectDescriptor(JsonSerializer.Deserialize<LegacyProjectDescriptorAlt>(lists, Json), "/x/project.json") { ProjectGUID = id, ProjectPath = "" };
        Text("descriptors/imported-pairs.json", JsonSerializer.Serialize(withPairs, Json));
        Text("descriptors/imported-lists.json", JsonSerializer.Serialize(withLists, Json));
    }

    ///------------------------------------------------------------
    /// Files
    ///------------------------------------------------------------
    // The same as in tests/project_model.rs
    private static readonly string[] ProjectFiles =
    [
        "regulation.bin", "loose.txt", "map/m99_00_00_00/m99_00_00_00.mapbnd.dcx", "map/mapstudio/m99_00_00_00.msb.dcx", "map/mapstudio/m99_00_00_00.msb.dcx.bak",
        "map/mapstudio/m99_00_00_00.msb.dcx.prev", "map/mapstudio/m99_00_00_00.msb.dcx.temp", "chr/c9999.chrbnd.dcx", "chr/c9999.anibnd.dcx", "chr/c9999.CHRBND",
        "chr/new/c9998.chrbnd.dcx", "asset/aeg/aeg999/aeg999_001.geombnd.dcx", "other/notes", "other/x.dcx", "other/.hidden", "msg/engus/item_dlc01.msgbnd.dcx",
        "msg/engus/zz_dlc02.msgbnd.dcx", "msg/zztest/menu.msgbnd.dcx", ".smithbox/Project/x.json", ".git/objects/a.bin", "obj/.cache/o9999.objbnd",
        "parts/zz_m_9999.partsbnd.dcx", "sfx/zz.ffxbnd.dcx", "event/zz.emevd.dcx",
    ];

    private static readonly string[] GameFiles =
        ["chr/c1000.chrbnd", "chr/c1200.chrbnd.dcx", "chr/c1200.chrbnd", "map/MapStudio/m10_00_00_00.msb", "param/GameParam/GameParam.parambnd", "menu/menu.drb"];

    private static void Put(string root, IEnumerable<string> files)
    {
        Directory.CreateDirectory(root);
        foreach (var file in files)
        {
            var path = Path.Join(root, file);
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            File.WriteAllText(path, "");
        }
    }

    /// <summary>FNV-1a over the lines, and how many there are</summary>
    private static string Digest(IEnumerable<string> lines)
    {
        ulong hash = 0xcbf29ce484222325;
        var count = 0;
        foreach (var line in lines)
        {
            count++;
            foreach (var b in Encoding.UTF8.GetBytes(line + "\n"))
                hash = unchecked((hash ^ b) * 0x100000001b3);
        }
        return $"{count} {hash:x16}";
    }

    // Files of the same name are in the order the disk gives them, so that isn't compared
    private static string Digests(ICollection<FileDictionaryEntry> files) => Digest(files.Select(e => e.Filename)) + " "
        + Digest(files.Select(e => $"{e.Archive}|{e.Path}|{e.Filename}|{e.Extension}").Order(StringComparer.Ordinal));

    private static readonly FieldInfo[] Lists = typeof(ProjectFileLocator).GetFields(BindingFlags.Public | BindingFlags.Instance)
        .Where(f => f.FieldType == typeof(FileDictionary)).ToArray();

    private void Locators(string temp)
    {
        // The name of the folder is the "archive" of its files
        var root = Path.Join(temp, "project");
        Put(root, ProjectFiles);
        var game = Path.Join(temp, "game");
        Put(game, GameFiles);

        var result = new Dictionary<string, object>();
        foreach (var type in Games.Where(g => g is not ProjectType.Undefined))
        {
            foreach (var mode in new[] { "off", "scan", "strict" })
            {
                CFG.Current.Project.Project_Scan_Directory_For_Additions = mode != "off";
                CFG.Current.Project.Project_Scan_Directory_Strict_Mode = mode == "strict";
                var entry = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = type, ProjectPath = root, DataPath = game } };
                entry.VFS = new ProjectVFS(entry);
                entry.VFS.Initialize();
                var locator = new ProjectFileLocator(entry);
                locator.Initialize(null, true).Wait();
                result[$"{ProjectUtils.GetGameDirectory(type)} {mode}"] = Lists.ToDictionary(l => l.Name,
                    l => Digests(((FileDictionary)l.GetValue(locator)).Entries));
                entry.VFS.Dispose();
            }
        }
        CFG.Current = new CFG();
        Write("lists", result);
    }

    ///------------------------------------------------------------
    /// Aliases
    ///------------------------------------------------------------
    private void Aliases(string temp)
    {
        var root = Path.Join(temp, "aliases");
        var folder = Path.Join(root, ".smithbox", "Assets", "Aliases");
        Directory.CreateDirectory(folder);
        const string characters = "[{\"ID\":\"c0000\",\"Name\":\"Mine\",\"Tags\":null},{\"ID\":\"c9999\",\"Name\":\"New\",\"Description\":\"d\",\"Tags\":[\"x\"]},{\"ID\":\"C0000\",\"Name\":\"Upper\"}]";
        File.WriteAllText(Path.Join(folder, "Characters.json"), characters);
        File.WriteAllText(Path.Join(folder, "Movies.json"), "null");
        Text("aliases/Characters.json", characters);

        var result = new Dictionary<string, object>();
        foreach (var type in Games.Where(g => g is not ProjectType.Undefined))
        {
            var entry = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = type, ProjectPath = root } };
            var data = new ProjectData(entry);
            data.SetupAliases().Wait();
            result[ProjectUtils.GetGameDirectory(type)] = data.Aliases.ToDictionary(a => a.Key.ToString(),
                a => Digest(a.Value.Select(e => $"{e.ID}|{e.Name}|{e.Description}|{string.Join(",", e.Tags ?? [])}")));

            if (type is not (ProjectType.ER or ProjectType.DS2S))
                continue;

            entry.Handler = new ProjectEditorHandler(entry) { ProjectData = data };
            var lookups = new Dictionary<string, string>();
            foreach (var name in new[] { "c2040", "C2040", "c0000", "nothing", "" })
                lookups[$"character {name}"] = AliasHelper.GetCharacterAlias(entry, name);
            foreach (var name in new[] { "m10_00_00_00", "M10_00_00_00", "m60_42_36_00" })
                lookups[$"map {name}"] = AliasHelper.GetMapNameAlias(entry, name);
            foreach (var name in new[] { "m10_00_0000", "s10_00_0000", "m10_00", "filter_m10_02_00_00", "s10", "default", "nothing at all" })
                lookups[$"gparam {name}"] = AliasHelper.GetGparamAliasName(entry, name);
            foreach (var (character, name) in new[] { ("c0000", "a000_000000"), ("c2041", "a000_003000"), ("c2030", "a000_003000"), ("c2040", "a000_003000"), (null, "a000_000000"), ("c9999", "a000_000000") })
                lookups[$"animation {character} {name}"] = AliasHelper.GetAnimationAlias(entry, character, name);
            result[$"{ProjectUtils.GetGameDirectory(type)} lookups"] = lookups;
        }
        Write("aliases", result);
    }

    private void Profile(string temp)
    {
        var folder = Path.Join(temp, "me3");
        Directory.CreateDirectory(folder);
        CFG.Current.Project.Project_ME3_Profile_Directory = folder;
        var result = new Dictionary<string, string>();
        foreach (var type in new[] { ProjectType.ER, ProjectType.AC6, ProjectType.DS3, ProjectType.SDT, ProjectType.NR })
        {
            var entry = new ProjectEntry
            {
                Descriptor = new ProjectDescriptor
                {
                    ProjectGUID = Guid.Parse("0f8fad5b-d9cb-469f-a165-70867728950e"), ProjectName = $" My/{type} mod ", ProjectPath = @"D:\Mods\Zoë", ProjectType = type
                }
            };
            ModEngineHandler.CreateME3Profile(entry);
            var file = Directory.GetFiles(folder).Single();
            result[Path.GetFileName(file)] = File.ReadAllText(file);
            File.Delete(file);
        }
        CFG.Current = new CFG();
        Write("me3", result);
    }
}
