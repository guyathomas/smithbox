using Microsoft.Extensions.Logging;
using Smithbox.Parity;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MapEditor;
using StudioCore.Formats;
using StudioCore.Interface;
using StudioCore.Utilities;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.ParityApp.BreakData;

/// <summary>
/// The break data that the application makes for small maps of all games that have any: what it writes, and what it says.
/// </summary>
/// <remarks>
/// It fails for files that aren't compressed, also for those that it has written itself. So those whose name doesn't say that
/// they are compressed are here too, and are only made once.
/// </remarks>
public sealed class BreakData : IFixtureGenerator
{
    private const BindingFlags All = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
    private static readonly Lines Log = new();

    public string Crate => "ed-map";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(BreakData).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(Environment.CurrentDirectory, "Assets"));
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory = LoggerFactory.Create(builder => builder.SetMinimumLevel(LogLevel.Trace).AddProvider(Log));
        LOC.Setup();
        LOC.Load();

        ProjectType[] games = [ProjectType.DES, ProjectType.DS1, ProjectType.DS1R, ProjectType.DS2, ProjectType.DS2S, ProjectType.BB, ProjectType.DS3, ProjectType.ER, ProjectType.NR];
        foreach (var game in games)
            fixtures.Json($"break_data/{game.ToString().ToLowerInvariant()}.json", new Case(game).Run());
    }

    /// <summary>A part: its name, its model and its ID.</summary>
    private sealed record Part(string Name, string Model, int Id);

    private sealed class Case(ProjectType game)
    {
        private readonly SortedDictionary<string, byte[]> Files = new(StringComparer.Ordinal);
        private readonly List<FileDictionaryEntry> Maps = [], Breaks = [];
        private int Next;

        private bool HasAssets => game is ProjectType.ER or ProjectType.NR;
        private bool IsDS2 => game is ProjectType.DS2 or ProjectType.DS2S;
        private bool IsPlainMap => IsDS2 || game is ProjectType.DES or ProjectType.DS1 or ProjectType.DS1R;
        private DCXType Compression => game is ProjectType.DS1 or ProjectType.DS2 or ProjectType.DS2S ? DCXType.None : game is ProjectType.DES ? DCXType.DCX_EDGE : DCXType.DCX_DFLT_10000_44_9;

        ///------------------------------------------------------------
        /// The files
        ///------------------------------------------------------------
        private string Model(int number) => HasAssets ? $"AEG{number:D3}_00{number}" : IsDS2 ? $"o0{number}_0000" : $"o{number:D4}";

        private Part At(int model, int id, string name = null) => new(name ?? $"{Model(model)}_{id:D4}", Model(model), id);

        private byte[] Msb(IEnumerable<Part> parts)
        {
            var type = game switch
            {
                ProjectType.DES => typeof(MSBD), ProjectType.DS1 or ProjectType.DS1R => typeof(MSB1), ProjectType.DS2 or ProjectType.DS2S => typeof(MSB2),
                ProjectType.BB => typeof(MSBB), ProjectType.DS3 => typeof(MSB3), ProjectType.ER => typeof(MSBE), _ => typeof(MSB_NR)
            };
            var kind = HasAssets ? "Asset" : "Object";
            dynamic msb = Activator.CreateInstance(type);
            dynamic models = HasAssets ? msb.Models.Assets : msb.Models.Objects;
            dynamic list = HasAssets ? msb.Parts.Assets : msb.Parts.Objects;
            foreach (var model in parts.Select(p => p.Model).Distinct())
            {
                dynamic made = Activator.CreateInstance(type.GetNestedType("Model").GetNestedType(kind), true);
                made.Name = model;
                models.Add(made);
            }
            foreach (var part in parts)
            {
                dynamic made = Activator.CreateInstance(type.GetNestedType("Part").GetNestedType(kind), true);
                made.Name = part.Name;
                made.ModelName = part.Model;
                if (IsDS2) made.ObjectInstanceID = (uint)part.Id;
                // Which the application doesn't look at in Bloodborne
                if (HasAssets || game is ProjectType.BB) made.InstanceID = part.Id;
                list.Add(made);
            }
            return msb.Write(IsPlainMap ? DCXType.None : Compression);
        }

        private void AddMap(string map, Part[] vanilla, Part[] edited)
        {
            var path = IsDS2 ? $"/map/{map}/{map}.msb" : $"/map/mapstudio/{map}.msb{(IsPlainMap ? "" : ".dcx")}";
            Maps.Add(new FileDictionaryEntry { Path = path, Folder = path[..path.LastIndexOf('/')], Filename = map, Extension = "msb" });
            if (vanilla != null) Files["game" + path] = Msb(vanilla);
            if (edited != null) Files["project" + path] = Msb(edited);
        }

        private BreakPieces Pieces()
        {
            Next++;
            return new BreakPieces { Type = (byte)(Next % 3), Pieces = [.. Enumerable.Range(0, Next % 4 + 1).Select(i => (ulong)(Next * 0x0123456789ABCDEF + i))] };
        }

        private string BreakPath(string map, int lod) => HasAssets ? $"/map/breakgeom/lod{lod}/{map}_lod{lod}.breakgeom.dcx"
            : IsDS2 ? $"/breakobj/{map}.breakobj" : $"/map/breakobj/{map}.breakobj{(Compression == DCXType.None ? "" : ".dcx")}";

        private void AddBreak(string folder, string map, int lod, byte[] data)
        {
            var path = BreakPath(map, lod);
            var name = HasAssets ? $"{map}_lod{lod}" : map;
            if (Breaks.All(e => e.Path != path))
                Breaks.Add(new FileDictionaryEntry { Path = path, Folder = path[..path.LastIndexOf('/')], Filename = name, Extension = HasAssets ? "breakgeom" : "breakobj" });
            Files[folder + path] = DCX.Compress(data, Compression == DCXType.None ? DCXType.DCX_DFLT_10000_24_9 : Compression);
        }

        /// <summary>The break data of the parts with these numbers.</summary>
        private byte[] Break(string map, Part[] parts, int[] broken, int extra = 0)
        {
            if (HasAssets)
            {
                var geom = new BREAKGEOM();
                geom.SetMapID(map);
                foreach (var part in broken.Select(i => parts[i]))
                {
                    BreakDataBuilder.TryGetAssetModelID(part.Model, out var id);
                    geom.Entries.Add(new BREAKGEOM.Entry { ModelID = id, InstanceID = part.Id, Pieces = Pieces(), Unk00 = (short)(1 + part.Id % 2) });
                }
                for (var i = 0; i < extra; i++)
                    geom.Entries.Add(new BREAKGEOM.Entry { ModelID = 10009009, InstanceID = 5000 - i, Pieces = Pieces() });
                return geom.Write();
            }

            if (IsDS2)
            {
                var file = new BREAKOBJ2();
                for (var i = 0; i < extra; i++)
                    file.Entries.Add(new BREAKOBJ2.Entry { ObjectInstanceID = i == 0 ? 0u : (uint)(7000 + i), Unk04 = Next, Pieces = Pieces().Pieces });
                foreach (var part in broken.Reverse().Select(i => parts[i]))
                    file.Entries.Add(new BREAKOBJ2.Entry { ObjectInstanceID = (uint)part.Id, Unk04 = Next, Unk08 = Next % 3, Pieces = Pieces().Pieces });
                return file.Write();
            }

            var isBig = game is ProjectType.DES;
            return new BREAKOBJ
            {
                BigEndian = isBig, BigEndianHeader = isBig || game is ProjectType.BB, Version = game is ProjectType.BB ? BREAKOBJ.VersionBB : BREAKOBJ.VersionDES,
                Objects = [.. parts.Select((_, i) => broken.Contains(i) ? Pieces() : null), .. Enumerable.Range(0, extra).Select(_ => Pieces())]
            }.Write();
        }

        public object Run()
        {
            string open = HasAssets ? "m60_10_10_00" : "m70_00_00_00", other = "m71_00_00_00", same = "m72_00_00_00", added = HasAssets ? "m61_01_02_00" : "m79_00_00_00",
                broken = "m74_00_00_00", missing = "m75_00_00_00", stale = "m76_00_00_00", misfit = "m77_00_00_00", tile = "m78_00_00_00";
            Part[] first = [At(1, 1), At(1, 2), At(2, 3), At(3, 4), At(4, 5), At(1, 6), At(1, 6, "twice"), At(5, 0)];
            Part[] edited =
            [
                At(4, 5), At(1, 1), first[1] with { Name = "renamed", Id = 20 }, first[2] with { Model = Model(3), Id = 21 }, first[5] with { Id = 22 }, At(2, 23), At(3, 24, "new"),
                At(1, 1), first[7], At(5, 25), new("strange", HasAssets ? "AEG01_0001" : "o9999", 26), At(6, 27)
            ];
            AddMap(open, first, edited);
            AddBreak("game", open, 0, Break(open, first, [0, 1, 3, 5], HasAssets || IsDS2 ? 2 : 0));
            if (HasAssets)
            {
                AddBreak("game", open, 1, Break(open, [At(3, 90), At(3, 91), At(3, 4), At(6, 1)], [0, 1, 2, 3]));
                AddBreak("game", open, 2, Break(open, [At(6, 2), At(6, 3)], [0, 1]));
            }

            // Bloodborne and the others with places for each object: a file for another number of them
            Part[] second = [At(2, 1), At(6, 2), At(7, 3), At(1, 4)];
            AddMap(other, second, [.. second, At(7, 8), At(2, 9), At(1, 10)]);
            AddBreak("game", other, 0, Break(other, second, [1, 3]));
            AddMap(misfit, second, [.. second, At(7, 8), At(6, 9)]);
            AddBreak("game", misfit, 0, Break(misfit, second, [0, 2], 1));

            // As in the game, but for a file of the project that is out of date
            AddMap(same, first, null);
            AddBreak("game", same, 0, Break(same, first, [2]));
            AddMap(stale, second, null);
            AddBreak("game", stale, 0, Break(stale, second, [0, 1]));
            AddBreak("project", stale, 0, Break(stale, second, [2]));

            AddMap(added, null, [At(1, 1), At(6, 2), At(4, 3), At(3, 4)]);
            AddMap(broken, second, edited);
            AddBreak("game", broken, 0, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]);
            AddMap(missing, null, null);
            // Nothing of it breaks, and the game has no break data of it
            AddMap(tile, [At(4, 1)], [At(4, 1), At(4, 2), At(3, 3)]);

            var temp = Directory.CreateTempSubdirectory("BreakData").FullName;
            try
            {
                foreach (var folder in new[] { "project", "game" }) Directory.CreateDirectory(Path.Join(temp, folder));
                foreach (var (path, data) in Files)
                {
                    Directory.CreateDirectory(Path.GetDirectoryName(Path.Join(temp, path)));
                    File.WriteAllBytes(Path.Join(temp, path), data);
                }

                var project = new ProjectEntry
                {
                    Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game") }
                };
                project.VFS = new ProjectVFS(project);
                project.VFS.Initialize();
                project.Locator = new ProjectFileLocator(project);
                project.Locator.MapFiles.Entries = [.. Maps];
                project.Locator.BreakFiles.Entries = [.. Breaks];
                project.Handler = (ProjectEditorHandler)RuntimeHelpers.GetUninitializedObject(typeof(ProjectEditorHandler));
                GC.SuppressFinalize(project.Handler);
                project.Handler.MapData = (MapData)RuntimeHelpers.GetUninitializedObject(typeof(MapData));
                GC.SuppressFinalize(project.Handler.MapData);
                project.Handler.MapData.PrimaryBank = new MapBank("Primary", project, project.VFS.FS);

                var generator = new BreakDataGenerator(project);
                if (!generator.CanUse()) throw new InvalidOperationException($"{game} has no break data");
                var maps = Maps.Select(e => e.Filename).ToList();
                object Generate()
                {
                    Log.Texts.Clear();
                    typeof(BreakDataGenerator).GetMethod("Generate", All, [typeof(IReadOnlyList<string>)]).Invoke(generator, [maps]);
                    return new { Log = Log.Texts.ToArray(), Files = Written(Path.Join(temp, "project")) };
                }

                return new { Game = game.ToString(), Maps = maps, Files = Files.ToDictionary(f => f.Key, f => Convert.ToBase64String(f.Value)), Runs = Compression == DCXType.None ? new[] { Generate() } : [Generate(), Generate()] };
            }
            finally
            {
                Directory.Delete(temp, true);
            }
        }

        private static Dictionary<string, string> Written(string project) => Directory.GetFiles(project, "*.break*", SearchOption.AllDirectories)
            .Where(path => !path.EndsWith(".prev")).Order(StringComparer.Ordinal).ToDictionary(path => path[project.Length..], Saved);

        private static string Saved(string file)
        {
            Memory<byte> data = File.ReadAllBytes(file);
            var type = DCXType.None;
            if (DCX.Is(data)) data = DCX.Decompress(data, out type);
            return $"{type} {Convert.ToBase64String(data.Span)}";
        }
    }

    /// <summary>What the application logs about break data. Why a file can't be read is said in other words in Rust.</summary>
    private sealed class Lines : ILoggerProvider, ILogger
    {
        public readonly List<string> Texts = [];

        public ILogger CreateLogger(string category) => this;

        public IDisposable BeginScope<T>(T state) => null;

        public bool IsEnabled(LogLevel level) => true;

        public void Log<T>(LogLevel level, EventId id, T state, Exception exception, Func<T, Exception, string> format)
        {
            var text = format(state, exception);
            Texts.Add(text.StartsWith("Skipped vanilla") ? text[..text.IndexOf(':')] : text);
        }

        public void Dispose() { }
    }
}
