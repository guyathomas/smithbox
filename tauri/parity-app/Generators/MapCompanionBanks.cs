using Microsoft.Extensions.Logging;
using Smithbox.Parity;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MapEditor;
using StudioCore.Interface;
using StudioCore.Renderer;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.ParityApp.MapCompanionBanks;

/// <summary>
/// What the Map Editor saves of the smaller files beside an MSB, in small projects. A case is a list of commands with what is
/// on the disk after each save, and what the map shows of its files after "list".
/// </summary>
public sealed class MapCompanionBanks : IFixtureGenerator
{
    private const string Map = "m10_00_00_00";

    private static string Crates;

    public string Crate => "ed-map";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(MapCompanionBanks).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(Environment.CurrentDirectory, "Assets"));
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(builder => builder.AddProvider(new Errors()));
        LOC.Setup();
        LOC.Load();
        Crates = Path.Join(root, "..", "crates");
        // Without a renderer, the objects of a map have no meshes to move
        var before = StudioCore.Smithbox.Instance;
        StudioCore.Smithbox.Instance = Blank<StudioCore.Smithbox>();
        StudioCore.Smithbox.Instance.CurrentBackend = RenderingBackend.OpenGL;
        try
        {
            foreach (var (name, game, files, commands) in Cases())
                fixtures.Json($"companion_banks/{name}.json", Run(game, files, commands));
        }
        finally
        {
            StudioCore.Smithbox.Instance = before;
        }
    }

    private static T Blank<T>() where T : class
    {
        var made = (T)RuntimeHelpers.GetUninitializedObject(typeof(T));
        GC.SuppressFinalize(made);
        return made;
    }

    ///------------------------------------------------------------
    /// The files
    ///------------------------------------------------------------
    private static byte[] Mapfile(string name) => File.ReadAllBytes(Path.Join(Crates, "sb-mapfiles", "tests", "fixtures", name + ".bin"));

    /// The C# app writes these two with the version it knows, whatever the file had. The port keeps the version.
    private static byte[] Walls(string name)
    {
        var file = MPW.Read(Mapfile(name));
        file.Version = new MPW().Version;
        return file.Write();
    }

    private static byte[] Limits(string name)
    {
        var file = MSLD.Read(Mapfile(name));
        file.Version = new MSLD().Version;
        return file.Write();
    }

    private static byte[] Nav(string name) => File.ReadAllBytes(Path.Join(Crates, "sb-nav", "tests", "fixtures", name + ".bin"));

    private static byte[] Btab(string name) => File.ReadAllBytes(Path.Join(Crates, "sb-assets", "tests", "fixtures", "btab", name + ".bin"));

    private static BinderFile Entry(int id, string name, byte[] data, DCXType compression = DCXType.None) =>
        new(Binder.FileFlags.Flag1, id, name, compression == DCXType.None ? data : DCX.Compress(data, compression));

    private static IEnumerable<(string, byte[])> Pair(string header, params BinderFile[] files)
    {
        new BXF4 { Files = [.. files], Version = "07D7R6" }.Write(out var head, out var data);
        return [(header, head), (header[..^3] + "bdt", data)];
    }

    private const DCXType Old = DCXType.DCX_DFLT_10000_24_9, New = DCXType.DCX_DFLT_10000_44_9;

    private static IEnumerable<(string, ProjectType, List<(string, byte[])>, string[])> Cases()
    {
        var folder = $"/map/m10/{Map}/{Map}";
        yield return ("aip", ProjectType.ER,
        [
            ("/other/autoinvadepoint.aipbnd.dcx", new BND4
            {
                Files = [Entry(0, "N:/other/m10_01_00_00.aip", Mapfile("aip/0")), Entry(1, $"N:/other/{Map}.aip", Mapfile("aip/5"))],
                Version = "07D7R6", Compression = New
            }.Write())
        ], ["list", "save", "set 0 1 Position 1 2 3", "save", "copy 0 0", "remove 0 2", "save", "list"]);

        yield return ("mpw", ProjectType.ER, [($"{folder}.mpw.dcx", DCX.Compress(Walls("mpw/full"), New)), ($"/map/m10/m10_01_00_00/m10_01_00_00.mpw", Mapfile("mpw/empty"))],
            ["list", "save", "remove 0 0", "save", "copy 0 0", "set 0 0 Position 4 5 6", "save", "list"]);

        yield return ("fvb", ProjectType.AC6,
        [
            ($"{folder}_0200.fvb.dcx", DCX.Compress(Mapfile("fvb/2"), New)), ($"{folder}_0100.fvb.dcx", DCX.Compress(Mapfile("fvb/1"), Old)),
            ($"{folder}_0300.fvb.dcx", DCX.Compress(Mapfile("fvb/1_empty"), Old)), ("/map/m10/m10_01_00_00/m10_01_00_00_0100.fvb", Mapfile("fvb/1"))
        ], ["list", "save", "set 0 0 FogID 77", "set 0 0 Name other fog", "copy 2 0 1", "save", "list"]);

        yield return ("msld", ProjectType.AC6, [("/map/msld/m10_00_00_00.msld.dcx", DCX.Compress(Limits("msld/full"), New))],
            ["list", "save", "set 0 0/0 End 900 -800 700", "save", "remove 0 0/1", "save", "copy 0 0", "save", "list"]);

        foreach (var (name, game, kind) in new[] { ("btab_ds3", ProjectType.DS3, "le64"), ("btab_bb", ProjectType.BB, "empty_le64") })
            yield return (name, game, [($"/map/{Map}/{Map}_0001.btab.dcx", DCX.Compress(Btab("le64"), New)), ($"/map/{Map}/{Map}_0000.btab.dcx", DCX.Compress(Btab(kind), Old))],
                ["list", "save", "set 1 0 AtlasID 5", "save", "copy 0 0 1", "remove 1 0", "save", "list"]);
        foreach (var (name, game, kind) in new[] { ("btpb_ds3", ProjectType.DS3, "DarkSouls3"), ("btpb_bb", ProjectType.BB, "Bloodborne") })
            yield return (name, game, [($"/map/{Map}/{Map}_0000.btpb.dcx", DCX.Compress(Mapfile($"btpb/{kind}"), New))],
                ["list", "save", "set 0 0 Unk28 1 2 3", "save", "copy 0 0", "remove 0 0", "save", "list"]);

        foreach (var (name, game, atlas, probes, assets) in new[] { ("ds2", ProjectType.DS2, "le32", "DarkSouls2LE", "le"), ("ds2s", ProjectType.DS2S, "le32", "DarkSouls2LE", "le") })
            yield return (name, game,
            [
                .. Pair("/model/map/g10_00_00_00.gibhd", Entry(0, "other", [1, 2, 3]), Entry(3, "a/atlasinfo.btab.dcx", Btab(atlas), Old), Entry(4, "a/pointcloud.btpb.dcx", Mapfile($"btpb/{probes}"), Old)),
                .. Pair("/model/map/g10_01_00_00.gibhd", Entry(0, "a/atlasinfo.btab.dcx", Btab(atlas), Old)),
                .. Pair("/model/map/t10_00_00_00.mapbhd", Entry(5, "piece.flv.dcx", [9, 9], Old), Entry(6, "map/m10.acb", Mapfile($"acb/{assets}")))
            ], ["list", "save", "set 0 0 AtlasID 9", "save", "remove 1 0", "save", "set 2 0 AbsolutePath N:/else.flv", "copy 2 0", "save", "list"]);

        yield return ("walls", ProjectType.SDT,
        [
            .. Pair($"/map/{Map}/{Map}.wallbhd", Entry(2, "a\\h000100.wall.dcx", Mapfile("wall/full"), Old), Entry(4, "a\\h000100.nojumpwall.dcx", Mapfile("nojumpwall/full"), New),
                Entry(9, "a\\h000200.wall.dcx", Mapfile("wall/empty"), Old),
                Entry(11, "a\\h000300.wall.dcx", Mapfile("wall/empty_no_tree"), New), Entry(12, "a\\h000300.nojumpwall.dcx", Mapfile("nojumpwall/empty"), Old)),
            .. Pair($"/map/{Map}/{Map}.edgebhd", Entry(1, $"b\\{Map}_000100.edge.dcx", Mapfile("edge/full"), New), Entry(6, $"b\\{Map}_000200.edge.dcx", Mapfile("edge/empty"), Old), Entry(7, $"b\\{Map}_000300.edge.dcx", Mapfile("edge/empty"), New))
        ],
        [
            "save", "wall h000200 7 Wall", "wall h000200 3 None", "wall h000200 9 Wall", "save", "wall h000200 3 -", "wall h000300 65535 Wall", "nojump h000300 5 +", "nojump h000300 2 +", "nojump h000300 5 -",
            "save", "remap h000300 65535:12,2:40,8:9", "save", "nojump h000300 40 -", "save", "edge h000100 pop", "save", "edge h000300 copy h000100", "save", "edge h000200 none", "save"
        ]);

        // The compression of new files needs a library of the games, so there are none here without an example in the binder
        yield return ("mfr", ProjectType.ER, [($"{folder}.mfr.dcx", DCX.Compress(Mapfile("mfr/depth_6"), New))], ["regions move 0 10 20 30", "save", "regions pop", "save", "regions copy 0", "save"]);

        foreach (var (name, game, kind, end) in new[] { ("nvm_des", ProjectType.DES, "be", ""), ("nvm_ds1", ProjectType.DS1, "le", ""), ("nvm_ds1r", ProjectType.DS1R, "le", ".dcx") })
        {
            byte[] Pack(BND3 binder)
            {
                binder.Compression = end == "" ? DCXType.None : Old;
                return binder.Write();
            }
            var files = new List<(string, byte[])>
            {
                ($"/map/{Map}/{Map}.nvmbnd{end}", Pack(new BND3
                {
                    Files = [Entry(3, $"N:\\a\\{Map}\\n0000B0A10.nvm", Nav($"nvm/{kind}")), Entry(4, $"N:\\a\\{Map}\\n0002B0A10.nvm", Nav($"nvm/{kind}_no_entities"))], Version = "07D7R6"
                })),
                ($"/map/{Map}/{Map}.mcp", Nav($"mcp/{kind}")), ($"/map/{Map}/{Map}.mcg", Nav($"mcg/{kind}"))
            };
            if (game == ProjectType.DES) files.Add(($"/map/{Map}/n0000B0A10.nvm", Nav($"nvm/{kind}")));
            yield return (name, game, files,
                ["save", "nvm n0002B0A10 pop", "save", "nvm n0000B0A10 pop", "nvm n0001B0A10 copy n0002B0A10", "save", "nvm n0002B0A10 none", "mcp pop", "save", "mcg pop", "save"]);
        }

        yield return ("ngp", ProjectType.DS2S, [($"/map/{Map}/{Map}.ngp", Nav("ngp/Scholar_le"))], ["save", "ngp move 0 1 2 3", "save"]);
    }

    ///------------------------------------------------------------
    /// The commands
    ///------------------------------------------------------------
    private static object Run(ProjectType game, List<(string Path, byte[] Data)> files, string[] commands)
    {
        var temp = Directory.CreateTempSubdirectory("MapCompanionBanks").FullName;
        try
        {
            foreach (var (path, data) in files)
            {
                Directory.CreateDirectory(Path.GetDirectoryName(Path.Join(temp, "project", path)));
                File.WriteAllBytes(Path.Join(temp, "project", path), data);
            }

            var session = new Session(temp, game, files.Select(f => f.Path));
            return new
            {
                Game = game.ToString(),
                Files = files.ToDictionary(f => f.Path, f => Convert.ToBase64String(f.Data)),
                Steps = commands.Select(command => new { Command = command, State = session.Do(command) }).ToArray()
            };
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private sealed class Session
    {
        private readonly string Folder;
        private readonly MapData Banks;
        private readonly MfrBank Regions;
        private readonly MapContainer Open;
        private readonly MapEditorView View = Blank<MapEditorView>();

        public Session(string folder, ProjectType game, IEnumerable<string> paths)
        {
            Folder = folder;
            Directory.CreateDirectory(Path.Join(folder, "game"));
            var project = new ProjectEntry
            {
                Descriptor = new ProjectDescriptor
                {
                    ProjectName = "Test", ProjectType = game, ProjectPath = Path.Join(folder, "project"), DataPath = Path.Join(folder, "game")
                }
            };
            project.VFS = new ProjectVFS(project);
            project.VFS.Initialize();
            project.VFS.ProjectFS.BeforeWrite = null;

            FileDictionary Of(string extension) => new()
            {
                Entries = [.. paths.Where(p => p.Contains($".{extension}")).Select(p => new FileDictionaryEntry
                {
                    Path = p, Folder = Path.GetDirectoryName(p), Filename = Path.GetFileName(p).Split('.')[0], Extension = extension
                }).OrderBy(e => e.Path, StringComparer.Ordinal)]
            };
            var isDs2 = game is ProjectType.DS2 or ProjectType.DS2S;
            project.Locator = new ProjectFileLocator(project)
            {
                AutoInvadeFiles = Of("aipbnd"), MultiPlayerWallFiles = Of("mpw"), FogVolumeFiles = Of("fvb"), MapLimitFiles = Of("msld"),
                LightAtlasFiles = Of(isDs2 ? "gibhd" : "btab"), LightProbeFiles = Of(isDs2 ? "gibhd" : "btpb"), MapPieceFiles = Of("mapbhd")
            };

            project.Handler = new ProjectEditorHandler(project);
            project.Handler.MapData = Banks = Blank<MapData>();
            Banks.PrimaryBank = new MapBank("Primary", project, project.VFS.FS);
            View.Project = project;
            Open = new MapContainer(View, Map);
            Open.LoadMSB((IMsb)Activator.CreateInstance(game switch
            {
                ProjectType.DES => typeof(MSBD), ProjectType.DS1 or ProjectType.DS1R => typeof(MSB1), ProjectType.DS2 or ProjectType.DS2S => typeof(MSB2),
                ProjectType.BB => typeof(MSBB), ProjectType.DS3 => typeof(MSB3), ProjectType.SDT => typeof(MSBS), ProjectType.AC6 => typeof(MSB_AC6), _ => typeof(MSBE)
            }));

            // In the order that MapUniverse has them
            (Banks.AutoInvadeBank = new AutoInvadeBank(project)).LoadAIP(Open);
            (Banks.MultiPlayerWallBank = new MultiPlayerWallBank(project)).LoadMPW(Open);
            (Banks.FogVolumeBank = new FogVolumeBank(project)).LoadFVB(Open);
            (Banks.MapLimitBank = new MapLimitBank(project)).LoadMSLD(Open);
            (Banks.LightAtlasBank = new LightAtlasBank(project)).LoadBTAB(Open);
            (Banks.LightProbeBank = new LightProbeBank(project)).LoadBTPB(Open);
            (Banks.AssetConfigurationBank = new AssetConfigurationBank(project)).LoadACB(Open);
            Banks.WallBank = new WallBank(project);
            Banks.EdgeBank = new EdgeBank(project);
            Regions = new MfrBank(project);
            Banks.NvmBank = new NvmBank(project);
            Banks.NgpBank = new NgpBank(project);
            if (game is ProjectType.SDT && !(Banks.WallBank.EnsureMapLoaded(Map) && Banks.EdgeBank.EnsureMapLoaded(Map)))
                throw new InvalidOperationException("The files of Sekiro can't be read");
            Regions.Get(Open);
            Banks.NgpBank.GetMap(Open);
        }

        /// <summary>The nodes of files, in the order of the C# lists.</summary>
        private List<Entity> Nodes() => [.. Open.MapOffsetNode.Children.Where(c => ((MsbEntity)c).Type == MsbEntityType.Editor)];

        private static IEnumerable<Entity> Find(Entity node, string path) => path.Split('/').Aggregate(new[] { node }, (found, index) => [.. found, found[^1].Children[int.Parse(index)]]);

        private static object Parse(Type type, string[] words) =>
            type == typeof(Vector3) ? new Vector3(float.Parse(words[0]), float.Parse(words[1]), float.Parse(words[2]))
            : type == typeof(int) ? int.Parse(words[0])
            : string.Join(' ', words);

        private static object Copy(object item)
        {
            if (item is not MSLD.Area area)
                return typeof(object).GetMethod("MemberwiseClone", BindingFlags.Instance | BindingFlags.NonPublic).Invoke(item, null);
            // Its edges are the children of its object
            var copy = new MSLD.Area(area);
            copy.Edges.Clear();
            return copy;
        }

        public string[] Do(string command)
        {
            var words = command.Split(' ');
            switch (words[0])
            {
                case "list":
                    return [.. Nodes().Select(n => $"{n.WrappedObject}: {string.Join(' ', n.Children.Select(c => $"{((MsbEntity)c).Type}{(c.Children.Count > 0 ? $"({c.Children.Count})" : "")}"))}")];
                case "save":
                    Save();
                    return [.. Saved()];
                case "set":
                {
                    var target = Find(Nodes()[int.Parse(words[1])], words[2]).Last().WrappedObject;
                    var property = target.GetType().GetProperty(words[3]);
                    property.SetValue(target, Parse(property.PropertyType, words[4..]));
                    break;
                }
                case "remove":
                {
                    var found = Find(Nodes()[int.Parse(words[1])], words[2]).ToList();
                    found[^2].RemoveChild(found[^1]);
                    break;
                }
                case "copy":
                {
                    // To the end of its node, or of another one
                    var node = Nodes()[int.Parse(words[1])];
                    var source = Find(words.Length > 3 ? Nodes()[int.Parse(words[3])] : node, words[2]).Last();
                    var copy = new MsbEntity(null, Open, Copy(source.WrappedObject), ((MsbEntity)source).Type);
                    GC.SuppressFinalize(copy);
                    node.AddChild(copy);
                    break;
                }
                case "wall":
                {
                    var key = uint.Parse(words[2]);
                    Banks.WallBank.SetTriangle(Map, words[1], key, words[3] == "-" ? null : WallBank.CreateTriangle(words[1], key, Enum.Parse<WALL.CellType>(words[3])));
                    break;
                }
                case "nojump":
                    Banks.WallBank.SetNoJump(Map, words[1], uint.Parse(words[2]), words[3] == "+");
                    break;
                case "remap":
                    var keys = words[2].Split(',').Select(p => p.Split(':')).ToDictionary(p => uint.Parse(p[0]), p => uint.Parse(p[1]));
                    Banks.WallBank.SetMarks(Map, words[1], WallBank.RemapMarks(Banks.WallBank.GetMarks(Map, words[1]), keys));
                    break;
                case "edge":
                {
                    var edge = Banks.EdgeBank.GetEdge(Map, words[2] == "copy" ? words[3] : words[1]);
                    if (words[2] == "pop") edge.Edges.RemoveAt(edge.Edges.Count - 1);
                    Banks.EdgeBank.SetEdge(Map, words[1], words[2] == "none" ? null : edge);
                    break;
                }
                case "regions":
                {
                    var regions = MfrBank.Copy(Regions.Get(Open));
                    if (words[1] == "pop") regions.Entries.RemoveAt(regions.Entries.Count - 1);
                    if (words[1] == "copy") regions.Entries.Add(MfrBank.Copy(regions).Entries[int.Parse(words[2])]);
                    if (words[1] == "move") regions.Entries[int.Parse(words[2])].Center = (Vector3)Parse(typeof(Vector3), words[3..]);
                    Regions.Set(Open, regions);
                    break;
                }
                case "nvm":
                {
                    NVM Of(string name) => NVM.Read(Banks.NvmBank.GetMap(Open).Files[name].Write());
                    var nvm = words[2] == "none" ? null : Of(words[2] == "copy" ? words[3] : words[1]);
                    if (words[2] == "pop") nvm.Entities.Clear();
                    if (words[2] == "pop") nvm.Vertices[0] += Vector3.One;
                    Banks.NvmBank.SetFile(Open, words[1], nvm);
                    break;
                }
                case "mcp":
                {
                    var mcp = MCP.Read(Banks.NvmBank.GetMap(Open).Mcp.Write());
                    mcp.Rooms[0].BoundingBoxMin -= Vector3.One;
                    Banks.NvmBank.SetMcp(Open, mcp);
                    break;
                }
                case "mcg":
                {
                    var mcg = MCG.Read(Banks.NvmBank.GetMap(Open).Mcg.Write());
                    mcg.Nodes[0].Position += Vector3.One;
                    Banks.NvmBank.SetMcg(Open, mcg);
                    break;
                }
                case "ngp":
                {
                    var ngp = NGP.Read(Banks.NgpBank.GetMap(Open).Ngp.Write());
                    ngp.Meshes[int.Parse(words[2])].Vertices[0] = (Vector3)Parse(typeof(Vector3), words[3..]);
                    Banks.NgpBank.SetNgp(Open, ngp);
                    break;
                }
                default:
                    throw new InvalidOperationException(command);
            }
            return [];
        }

        private void Save()
        {
            bool[] results =
            [
                Banks.AutoInvadeBank.SaveAIP(Open), Banks.MultiPlayerWallBank.SaveMPW(Open), Banks.FogVolumeBank.SaveFVB(Open), Banks.MapLimitBank.SaveMSLD(Open), Banks.LightAtlasBank.SaveBTAB(Open),
                Banks.LightProbeBank.SaveBTPB(Open), Banks.AssetConfigurationBank.SaveACB(Open), Banks.WallBank.SaveWalls(Map), Banks.EdgeBank.SaveEdges(Map), Regions.Save(Open),
                Banks.NvmBank.SaveMap(Open), Banks.NgpBank.SaveMap(Open)
            ];
            if (results.Contains(false)) throw new InvalidOperationException("A file can't be saved");
        }

        ///------------------------------------------------------------
        /// What the project has on the disk
        ///------------------------------------------------------------
        private IEnumerable<string> Saved()
        {
            var root = Path.Join(Folder, "project");
            foreach (var path in Directory.GetFiles(root, "*", SearchOption.AllDirectories).Order(StringComparer.Ordinal))
            {
                var name = path[root.Length..].Replace('\\', '/');
                if (name.EndsWith("bdt") || name.Contains("/.")) continue;
                var data = File.ReadAllBytes(path);
                yield return Describe(name, 0, data);
                if (name.EndsWith("bhd"))
                    foreach (var file in BXF4.Read(data, File.ReadAllBytes(path[..^3] + "bdt")).Files) yield return "  " + Describe(file.Name, file.ID, file.Bytes.ToArray());
                else if (name.Contains(".aipbnd"))
                    foreach (var file in BND4.Read(data).Files) yield return "  " + Describe(file.Name, file.ID, file.Bytes.ToArray());
                else if (name.Contains(".nvmbnd"))
                    foreach (var file in BND3.Read(data).Files) yield return "  " + Describe(file.Name, file.ID, file.Bytes.ToArray());
            }
        }

        private static string Describe(string name, int id, byte[] data)
        {
            var type = DCXType.None;
            if (DCX.Is(data)) data = DCX.Decompress(data, out type).ToArray();
            // What a binder says of its files depends on how well they were compressed
            var hash = name.EndsWith("bhd") ? "" : data.Aggregate(2166136261u, (hash, b) => (hash ^ b) * 16777619).ToString("x8");
            return $"{name}|{id}|{type}|{hash}";
        }
    }

    /// <summary>Shows what the application logs as an error.</summary>
    private sealed class Errors : ILoggerProvider, ILogger
    {
        public ILogger CreateLogger(string category) => this;

        public IDisposable BeginScope<T>(T state) => null;

        public bool IsEnabled(LogLevel level) => level >= LogLevel.Error;

        public void Log<T>(LogLevel level, EventId id, T state, Exception exception, Func<T, Exception, string> format) => Console.Error.WriteLine($"{format(state, exception)} {exception}");

        public void Dispose() { }
    }
}
