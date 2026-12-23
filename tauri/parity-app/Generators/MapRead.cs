using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MapEditor;
using StudioCore.Interface;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;

namespace Smithbox.Parity.MapReadFixtures;

/// <summary>
/// What the adapter of every game makes of a map: the one a save starts from, the models it makes from names, and the file that
/// is written after an edit. And where every type of entry keeps its entity id.
/// </summary>
public sealed class MapRead : IFixtureGenerator
{
    public string Crate => "sb-maps";

    private const BindingFlags All = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

    private const string MapName = "m24_01_00_00";

    /// <summary>Prefixes of every game in any case, names that are too short for their path, and some that only culture order puts
    /// where they are.</summary>
    private static readonly string[] Names =
    [
        "m000001", "M000001", "m000002", "m000010", "m-1", "m_1", "m 1", "m1", "M", "m", "m火1", "m000001 {2}", "h000000", "H1", "h", "o000000", "O000000",
        "o00_0000", "o12", "o1", "O", "n0000B1", "N0000B1", "n", "c0000", "C0000", "c0000 {2}", "c1000", "c", "aeg001_002", "AEG001_002", "AEG001_002 {2}",
        "aEg099_001", "AEG12", "aeg123", "aeg", "ae", "aep001_002", "AEP001_002", "Aep12", "aep", "x1234", "l000001", "", " m1", "_m", "1m", "mf1", "mé1", "me1", "m'1",
        // The same as m1 in culture order, so they stay in the order they are given in
        "m\u00AD1", "m1\u200B",
    ];

    private sealed record Game(ProjectType Type, string Map, string Name);

    /// <summary>Maps that MsbFixtures made, with every kind of entry and a value in every property.</summary>
    private static readonly Game[] Games =
    [
        new(ProjectType.DES, "des/full", "des"), new(ProjectType.DS1, "ds1/full", "ds1"), new(ProjectType.DS1R, "ds1/full-be", "ds1r"),
        new(ProjectType.DS2, "ds2/le/full", "ds2"), new(ProjectType.DS2S, "ds2/scholar/full", "ds2s"), new(ProjectType.BB, "bb/full", "bb"),
        new(ProjectType.DS3, "ds3/full", "ds3"), new(ProjectType.SDT, "sdt/full", "sdt"), new(ProjectType.ER, "er/full", "er"), new(ProjectType.NR, "nr/full", "nr"),
        new(ProjectType.AC6, "ac6/full", "ac6"), new(ProjectType.AC6, "ac6/v45", "ac6_v45"), new(ProjectType.DB_NT, "db_nt/full", "db_nt"),
    ];

    private Fixtures _fixtures;

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(MapRead).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(b => b.AddProvider(new Log()));
        LOC.Setup();
        LOC.Load();

        Write("entity_ids", EntityIds());
        Write("models", Games.DistinctBy(g => g.Type).Select(Models));
        var maps = Path.GetFullPath(Path.Join(root, "..", "crates", "sb-msb", "tests", "fixtures"));
        Write("saves", Games.Select(game => Save(game, File.ReadAllBytes(Path.Join(maps, game.Map + ".msb")))).ToArray());
        Write("messages", Messages());
    }

    private void Write(string name, object value) => _fixtures.Json($"read/{name}.json", value);

    /// <summary>Compressed only to be small.</summary>
    private void Write(string name, byte[] map) => _fixtures.Bytes($"read/{name}.msb.dcx", DCX.Compress(map, DCX.Type.DCX_DFLT_10000_44_9));

    ///------------------------------------------------------------
    /// Entity ids
    ///------------------------------------------------------------
    private static readonly long[] Ids = [0, 1, -1, 1234, int.MaxValue, int.MinValue, uint.MaxValue, uint.MaxValue + 1L, 5_000_000_000, -5_000_000_000, long.MaxValue, long.MinValue];

    private static object EntityIds()
    {
        static IEnumerable<Type> Nested(Type type) => type.GetNestedTypes().SelectMany(t => Nested(t).Prepend(t));
        var maps = new[] { typeof(MSBD), typeof(MSB1), typeof(MSB2), typeof(MSBB), typeof(MSB3), typeof(MSBS), typeof(MSBE), typeof(MSB_NR), typeof(MSB_AC6), typeof(MSB_DB_NT) };
        var types = maps.SelectMany(Nested).Where(t => !t.IsAbstract && t.IsAssignableTo(typeof(IMsbEntry)));
        return types.GroupBy(type =>
        {
            var entry = Activator.CreateInstance(type, true);
            var values = Ids.Select(id => MsbEntityIds.Set(entry, id) ? $"{id}: {MsbEntityIds.Get(entry)} {MsbEntityIds.GetUInt(entry)}" : "none");
            return (Path: MsbEntityIds.GetFieldPath(type), Type: MsbEntityIds.GetValueType(entry)?.Name, Values: string.Join("\n", values.Distinct()));
        }).Select(g => new { g.Key.Path, g.Key.Type, Values = g.Key.Values.Split('\n'), Types = g.Select(t => t.FullName).ToArray() });
    }

    ///------------------------------------------------------------
    /// Models
    ///------------------------------------------------------------
    private static string SourceProperty(object model) => model.GetType().GetProperty("SibPath") != null ? "SibPath" : model.GetType().GetProperty("SourcePath") != null ? "SourcePath" : null;

    /// <summary>The kind, name and path.</summary>
    private static string Describe(IMsbModel model) => $"{model.GetType().Name}|{model.Name}|{(SourceProperty(model) is { } p ? model.GetType().GetProperty(p).GetValue(model) : null)}";

    private static IMsb NewMap(ProjectType game) => (IMsb)Activator.CreateInstance(MapType(game));

    private static Type MapType(ProjectType game) => game switch
    {
        ProjectType.DES => typeof(MSBD), ProjectType.DS1 or ProjectType.DS1R => typeof(MSB1), ProjectType.DS2 or ProjectType.DS2S => typeof(MSB2), ProjectType.BB => typeof(MSBB),
        ProjectType.DS3 => typeof(MSB3), ProjectType.SDT => typeof(MSBS), ProjectType.ER => typeof(MSBE), ProjectType.NR => typeof(MSB_NR), ProjectType.AC6 => typeof(MSB_AC6),
        ProjectType.DB_NT => typeof(MSB_DB_NT), _ => throw new ArgumentOutOfRangeException(nameof(game))
    };

    private static object Models(Game game)
    {
        var adapter = MsbGameAdapter.For(game.Type);
        string[] Add(string map, IEnumerable<string> names, Func<string, IMsbModel> loaded)
        {
            var msb = NewMap(game.Type);
            adapter.AddModels(msb, map, names.ToDictionary(n => n, loaded));
            return msb.Models.GetEntries().Select(Describe).ToArray();
        }
        bool Throws(string map, string name)
        {
            try
            {
                Add(map, [name], _ => null);
                return false;
            }
            catch (ArgumentOutOfRangeException)
            {
                return true;
            }
        }
        return new
        {
            Game = game.Type.ToString(),
            Cases = new[] { MapName, "m1" }.Select(map =>
            {
                var names = Names.Where(n => !Throws(map, n)).ToArray();
                var made = Add(map, names, _ => null);
                // Every third one that the C# doesn't drop is already there, as another kind of model than it would make
                var known = made.Where((_, i) => i % 3 == 0).Select(m => m.Split('|')[1]).ToHashSet();
                var loaded = new List<string>();
                var added = Add(map, names, name =>
                {
                    if (!known.Contains(name))
                        return null;
                    var model = (IMsbModel)Activator.CreateInstance(MapType(game.Type).GetNestedType("Model").GetNestedType("Collision"), true);
                    model.Name = name;
                    if (SourceProperty(model) is { } source)
                        model.GetType().GetProperty(source).SetValue(model, "kept as it is");
                    loaded.Add(Describe(model));
                    return model;
                });
                return new { Map = map, Names = string.Join('|', names), Throws = Names.Except(names), Made = made, Loaded = loaded, Added = added };
            }).ToArray()
        };
    }

    ///------------------------------------------------------------
    /// Saving
    ///------------------------------------------------------------
    private static string NameOf(string kind, int index) => kind switch
    {
        "MapPiece" => $"m90000{index}", "Collision" => $"h90000{index}", "Navmesh" => $"n90000{index}", "Asset" or "DummyAsset" or "UniqueAsset" => $"AEG900_{kind[0]}{index}",
        "PrefabAsset" => $"AEP900_{index}", "Object" or "DummyObject" => $"o90_{kind[0]}{index}", "Other" => $"m91000{index}", "Player" => index == 1 ? "c0000" : "c9000",
        _ => $"c90{kind[0]}{index}"
    };

    private object Save(Game game, byte[] source)
    {
        var adapter = MsbGameAdapter.For(game.Type);
        var original = adapter.Read(source);

        // The models of the map get names that its adapter doesn't drop. The last ones come first, to be sorted again
        var parts = original.Parts.GetEntries();
        foreach (var kind in original.Models.GetEntries().GroupBy(m => m.GetType()))
            foreach (var (model, index) in kind.Select((m, i) => (m, i)))
            {
                var name = NameOf(kind.Key.Name, 9 - index * 8);
                foreach (var part in parts.Where(p => p.ModelName == model.Name))
                    part.ModelName = name;
                model.Name = name;
            }
        original.Parts.Add((IMsbPart)Activator.CreateInstance(MapType(game.Type).GetNestedType("Part").GetNestedType("MapPiece"), true));
        parts = original.Parts.GetEntries();
        var removed = parts.First(p => !parts.Any(o => o != p && o.Name == p.Name) && p.Name.StartsWith("mXX", StringComparison.Ordinal) || p.Name == "");
        removed.Name = "removed";
        if (removed.GetType().GetProperty("SibPath") is { } path && path.GetValue(removed) == null)
            path.SetValue(removed, "");
        var bytes = original.Write(DCX.Type.None);
        Write($"{game.Name}_original", bytes);

        Write($"{game.Name}_empty", adapter.CreateForWrite(bytes).Write(DCX.Type.None));

        // Every other part gets another model
        var edited = adapter.Read(bytes);
        var names = Names.Where(n => n.Length > 5 && MakesModel(adapter, game.Type, n)).ToArray();
        var renamed = new Dictionary<string, string>();
        foreach (var (part, index) in edited.Parts.GetEntries().Select((p, i) => (p, i)).Where(p => p.i % 2 == 0))
            part.ModelName = renamed[part.Name] = names[index / 2 * 11 % names.Length];
        var excluded = new HashSet<object>(ReferenceEqualityComparer.Instance) { edited.Parts.GetEntries().First(p => p.Name == "removed") };

        var saved = SaveInEditor(adapter, game.Type, bytes, edited, excluded);
        Write($"{game.Name}_saved", saved);
        if (game.Type != ProjectType.AC6) // Oodle can't be distributed
            SaveDirectly(adapter, game.Type, bytes, edited, excluded, saved);
        return new { Game = game.Type.ToString(), game.Name, Compression = adapter.Compression.ToString(), Renamed = renamed };
    }

    private static bool MakesModel(MsbGameAdapter adapter, ProjectType game, string name)
    {
        var msb = NewMap(game);
        adapter.AddModels(msb, MapName, new Dictionary<string, IMsbModel> { [name] = null });
        // The C# can't read a model of a prefab
        return msb.Models.GetEntries().Any(m => m.GetType().Name != "PrefabAsset");
    }

    /// <summary>MapUniverse.SaveMSB, with a container that has only what it uses.</summary>
    private static byte[] SaveInEditor(MsbGameAdapter adapter, ProjectType game, byte[] original, IMsb edited, HashSet<object> excluded)
    {
        var map = (MapContainer)RuntimeHelpers.GetUninitializedObject(typeof(MapContainer));
        map.Name = MapName;
        map.Objects = [];
        typeof(MapContainer).GetField("LoadedModels", All).SetValue(map, edited.Models.GetEntries().ToDictionary(m => m.Name));
        IEnumerable<object> objects = [.. edited.Parts.GetEntries(), .. edited.Regions.GetEntries(), .. edited.Events.GetEntries(),
            .. (edited as MSB2)?.PartPoses ?? [], .. (edited as MSB3)?.PartsPoses ?? []];
        foreach (var entry in objects.Where(o => !excluded.Contains(o)))
        {
            var entity = (MsbEntity)RuntimeHelpers.GetUninitializedObject(typeof(MsbEntity));
            // That needs what the constructor makes
            GC.SuppressFinalize(entity);
            entity.WrappedObject = entry;
            map.Objects.Add(entity);
        }
        var msb = adapter.CreateForWrite(original);
        map.SerializeToMSB(msb, game);
        return msb.Write(DCX.Type.None);
    }

    /// <summary>MsbDirectWriter writes the same, in the compression of the game.</summary>
    private static void SaveDirectly(MsbGameAdapter adapter, ProjectType game, byte[] original, IMsb edited, HashSet<object> excluded, byte[] saved)
    {
        var temp = Directory.CreateTempSubdirectory("MapRead").FullName;
        try
        {
            var (entry, file) = Open(temp, game);
            entry.VFS.ProjectFS.WriteFile(file.Path, original);
            MsbDirectWriter.Write(entry, file, edited, excluded);
            var data = File.ReadAllBytes(Path.Join(temp, "project", file.Path));
            var compression = DCX.Type.None;
            if (DCX.Is(data))
                data = DCX.Decompress(data, out compression);
            if (compression != adapter.Compression || !data.AsSpan().SequenceEqual(saved))
                throw new InvalidDataException($"{game}: the two ways to save a map differ");
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private static (ProjectEntry, FileDictionaryEntry) Open(string temp, ProjectType game)
    {
        foreach (var folder in new[] { "project", "game" })
            Directory.CreateDirectory(Path.Join(temp, folder));
        var entry = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game") }
        };
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        entry.Handler = new ProjectEditorHandler(entry) { MapData = new MapData(entry) { PrimaryBank = new("Primary", entry, entry.VFS.FS) } };
        return (entry, new FileDictionaryEntry { Filename = MapName, Folder = "/map/mapstudio", Path = $"/map/mapstudio/{MapName}.msb.dcx", Extension = "msb" });
    }

    ///------------------------------------------------------------
    /// Messages
    ///------------------------------------------------------------
    private static object Messages()
    {
        var temp = Directory.CreateTempSubdirectory("MapRead").FullName;
        try
        {
            var (entry, file) = Open(temp, ProjectType.ER);
            string Load()
            {
                Log.Errors.Clear();
                new MapWrapper(entry, file, entry.VFS.FS).Load().Wait();
                return Log.Errors.Single();
            }
            var missing = Load();
            entry.VFS.ProjectFS.WriteFile(file.Path, "not a map"u8.ToArray());
            var damaged = Load();
            using var locked = File.Open(Path.Join(temp, "project", file.Path), FileMode.Open, FileAccess.ReadWrite, FileShare.None);
            return new { Missing = missing, Damaged = damaged, Unreadable = Load() };
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private sealed class Log : ILoggerProvider, ILogger
    {
        public static readonly List<string> Errors = [];

        public ILogger CreateLogger(string name) => this;
        public void Dispose() { }
        public IDisposable BeginScope<TState>(TState state) => null;
        public bool IsEnabled(LogLevel level) => level >= LogLevel.Error;

        void ILogger.Log<TState>(LogLevel level, EventId id, TState state, Exception exception, Func<TState, Exception, string> formatter)
        {
            if (IsEnabled(level))
                Errors.Add(formatter(state, exception));
        }
    }
}
