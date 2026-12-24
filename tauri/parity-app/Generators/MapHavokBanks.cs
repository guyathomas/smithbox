using Havok;
using Havok.Files;
using Microsoft.Extensions.Logging;
using Smithbox.Parity;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MapEditor;
using StudioCore.Interface;
using System.Globalization;
using System.Reflection;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.ParityApp.MapHavokBanks;

/// <summary>
/// What the Map Editor lists, adds, removes and saves of the collision and the nav meshes of a map, in small projects of each
/// game. A case is a list of commands with the names after each, and with what is on the disk after each save.
/// </summary>
/// <remarks>
/// The application removes collision from the disk at once, so the commands save right before and after that. On Linux it
/// splits the names of nav meshes at "/" only.
/// </remarks>
public sealed class MapHavokBanks : IFixtureGenerator
{
    private const string Map = "m10_00_00_00";
    private const string Tail = "10_00_00_00";

    private static string Files;

    public string Crate => "ed-map";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(MapHavokBanks).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(Environment.CurrentDirectory, "Assets"));
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current ??= new CFG();
        CFG.Current.MapEditor.MapEditor_ModelLoad_Collisions = true;
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(builder => builder.AddProvider(new Errors()));
        LOC.Setup();
        LOC.Load();
        Files = Path.Join(root, "..", "crates", "sb-havok", "tests", "fixtures");

        ProjectType[] collision = [ProjectType.DES, ProjectType.DS1, ProjectType.DS1R, ProjectType.DS2, ProjectType.BB, ProjectType.DS3, ProjectType.SDT, ProjectType.ER, ProjectType.NR, ProjectType.AC6, ProjectType.DB_NT];
        foreach (var game in collision)
            fixtures.Json($"havok_banks/{game.ToString().ToLowerInvariant()}.json", Run(game));
    }

    ///------------------------------------------------------------
    /// The files
    ///------------------------------------------------------------
    private static byte[] Read(string file) => File.ReadAllBytes(Path.Join(Files, file));

    private static bool IsPackfile(ProjectType game) =>
        game is ProjectType.DES or ProjectType.DS1 or ProjectType.DS2 or ProjectType.BB or ProjectType.DS3;

    private static bool IsLoose(ProjectType game) => game is ProjectType.DES or ProjectType.DS1;

    private static bool HasNavmeshes(ProjectType game) => !IsLoose(game) && game is not (ProjectType.DS1R or ProjectType.DS2);

    private static bool HasFallProtection(ProjectType game) => game is ProjectType.ER or ProjectType.NR or ProjectType.AC6 or ProjectType.DB_NT;

    /// <summary>The games of which the bank knows what was edited.</summary>
    private static bool TracksEdits(ProjectType game) => !HasNavmeshes(game) || game is ProjectType.BB or ProjectType.SDT;

    private static string CollisionPath(ProjectType game, string type) => game switch
    {
        ProjectType.DS2 => $"/model/map/{type}{Tail}.hkxbhd",
        ProjectType.ER or ProjectType.NR or ProjectType.AC6 => $"/map/m10/{Map}/{type}{Tail}.hkxbhd",
        _ => $"/map/{Map}/{type}{Tail}.hkxbhd"
    };

    private static string NavmeshPath(ProjectType game) =>
        game is ProjectType.ER or ProjectType.NR or ProjectType.AC6 ? $"/map/m10/{Map}/{Map}.nvmhktbnd.dcx" : $"/map/{Map}/{Map}.nvmhktbnd.dcx";

    private static IEnumerable<(string Path, byte[] Data)> MakeFiles(ProjectType game)
    {
        var name = game.ToString().ToLowerInvariant();
        var profile = HavokProfile.FromGame(game.ToString());
        var compendium = IsPackfile(game) ? null : HavokFile.ReadCompendium(Read($"tagfile/{name}_compendium.hkx"), profile);
        // As the application writes them back: it loses a pointer of the tagfiles that it hasn't read itself yet
        byte[] Written(string file) => HavokFile.Write(HavokFile.Read(Read(file), profile, compendium));
        var whole = Written(IsPackfile(game) ? $"packfile/{name}.hkx" : $"tagfile/{name}.hkx");
        if (IsLoose(game))
        {
            foreach (var file in new[] { "h0000B0A10.hkx", "h0001B0A10.hkx", "l0000B0A10.hkx", "n0000.hkx", "readme.txt" })
                yield return ($"game/map/{Map}/{file}", whole);
            yield return ($"project/map/{Map}/l0001B0A10.hkx", whole);
            yield break;
        }

        var small = IsPackfile(game) ? whole : Written($"tagfile/{name}_uses_compendium.hkx");
        foreach (var isProject in new[] { false, true })
        foreach (var type in new[] { "h", "l", "f" })
        {
            // Fall protection is only in the game, and none of the older games have it
            if (type == "f" && (isProject || !HasFallProtection(game))) continue;
            // The high ones are only in the game too
            if (type == "h" && isProject) continue;

            var compression = type == "l" ? DCXType.DCX_DFLT_11000_44_9 : DCXType.DCX_DFLT_10000_24_9;
            BinderFile Collision(int id, string number) =>
                new(Binder.FileFlags.Flag1, id, $"{Map}\\{type}{Tail}_{number}.hkx.dcx", DCX.Compress(small, compression));
            var files = new List<BinderFile> { Collision(3, "000200"), Collision(1, "000100") };
            if (type == "l") files.Add(Collision(7, "000300"));
            if (isProject) files.Add(Collision(9, "000900"));
            if (!IsPackfile(game))
                files.Insert(1, new BinderFile(Binder.FileFlags.Flag1, 20, $"{Map}\\{type}{Tail}.compendium.dcx", DCX.Compress(Read($"tagfile/{name}_compendium.hkx"), compression)));
            files.Add(new BinderFile(Binder.FileFlags.Flag1, 11, "a\\b\\deep.hkx.dcx", "not listed"u8.ToArray()));

            byte[] header, data;
            if (game is ProjectType.DS1R)
                new BXF3 { Files = files, Version = "07D7R6" }.Write(out header, out data);
            else
                new BXF4 { Files = files, Version = "07D7R6" }.Write(out header, out data);
            var path = (isProject ? "project" : "game") + CollisionPath(game, type);
            yield return (path, header);
            yield return (path[..^3] + "bdt", data);
        }

        if (!HasNavmeshes(game)) yield break;
        BinderFile Navmesh(int id, string file) => new(Binder.FileFlags.Flag1, id, $"N:/map/{Map}/{file}.hkx", whole);
        var binder = new BND4
        {
            Files = [Navmesh(10001, $"n{Tail}_000200"), Navmesh(10000, $"n{Tail}_000100"), Navmesh(20000, $"o{Tail}_000100")],
            Version = "07D7R6", Compression = DCXType.DCX_DFLT_10000_44_9
        };
        yield return ("game" + NavmeshPath(game), binder.Write());
    }

    ///------------------------------------------------------------
    /// The commands
    ///------------------------------------------------------------
    private static IEnumerable<string> Collision(ProjectType game)
    {
        if (IsLoose(game))
            return ["edit h0000B0A10.hkx", "save", "add l0002B0A10.hkx from l0001B0A10.hkx", "edit l0001B0A10.hkx", "save", "edit h0000B0A10.hkx", "save"];
        List<string> commands =
        [
            $"edit h{Tail}_000100.hkx.dcx", "save", $"add l{Tail}_000400.hkx.dcx from l{Tail}_000900.hkx.dcx", $"add h{Tail}_000400.hkx.dcx from h{Tail}_000200.hkx.dcx", $"edit l{Tail}_000100.hkx.dcx",
            "save", $"remove l{Tail}_000900.hkx.dcx|H{Tail}_000400.hkx.dcx|nothing", "save", $"add l{Tail}_000500.hkx.dcx from l{Tail}_000200.hkx.dcx", "save",
            // Of which one stays
            $"remove h{Tail}_000100.hkx.dcx|h{Tail}_000200.hkx.dcx", "save", $"add h{Tail}_000600.hkx.dcx from l{Tail}_000300.hkx.dcx", "save"
        ];
        if (HasFallProtection(game))
            commands.AddRange([$"add f{Tail}_000100.hkx.dcx from l{Tail}_000300.hkx.dcx", $"add f{Tail}_000700.hkx.dcx from f{Tail}_000200.hkx.dcx", "save"]);
        return commands;
    }

    private static IEnumerable<string> Navmeshes() =>
    [
        $"edit n{Tail}_000100", "save", $"add n{Tail}_000300 from n{Tail}_000200", $"add q{Tail}_000100_2 from n{Tail}_000200", "save", $"add o{Tail}_000050 from o{Tail}_000100", $"remove n{Tail}_000200",
        "save", $"remove o{Tail}_000050|q{Tail}_000100_2|nothing", $"add n{Tail}_000400 from n{Tail}_000300", "save"
    ];

    private static object Run(ProjectType game)
    {
        var temp = Directory.CreateTempSubdirectory("MapHavokBanks").FullName;
        try
        {
            var files = MakeFiles(game).ToList();
            foreach (var (path, data) in files)
            {
                Directory.CreateDirectory(Path.GetDirectoryName(Path.Join(temp, path)));
                File.WriteAllBytes(Path.Join(temp, path), data);
            }

            var session = new Session(temp, game);
            object Do(IEnumerable<string> commands, Func<string, string[]> run) => commands.Select(command => new { Command = command, State = run(command) }).ToArray();
            return new
            {
                Game = game.ToString(),
                TracksEdits = TracksEdits(game),
                Files = files.ToDictionary(f => f.Path, f => Convert.ToBase64String(f.Data)),
                Collision = Do(Collision(game).Prepend("list"), session.DoCollision),
                Navmeshes = HasNavmeshes(game) ? Do(Navmeshes().Prepend("list"), session.DoNavmesh) : null,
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
        private readonly ProjectType Game;
        private readonly HavokCollisionBank Collision;
        private readonly HavokNavmeshBank Navmesh;
        private int Edits;

        public Session(string folder, ProjectType game)
        {
            (Folder, Game) = (folder, game);
            var project = new ProjectEntry
            {
                Descriptor = new ProjectDescriptor
                {
                    ProjectName = "Test", ProjectType = game, ProjectPath = Path.Join(folder, "project"), DataPath = Path.Join(folder, "game")
                }
            };
            Directory.CreateDirectory(project.Descriptor.ProjectPath);
            project.VFS = new ProjectVFS(project);
            project.VFS.Initialize();
            // The check of saved files would refuse the animations that stand in for collision here
            project.VFS.ProjectFS.BeforeWrite = null;
            project.Locator = new ProjectFileLocator(project);
            project.Locator.FileDictionary = new FileDictionary
            {
                Entries = [new FileDictionaryEntry { Path = NavmeshPath(game), Folder = Path.GetDirectoryName(NavmeshPath(game)), Filename = Map, Extension = "nvmhktbnd" }]
            };
            Collision = new HavokCollisionBank(project);
            Navmesh = new HavokNavmeshBank(project);
            Collision.OnLoadMap(Map);
            Navmesh.OnLoadMap(Map);
        }

        /// <summary>Another name in the first variant, which every edit counts.</summary>
        private void Edit(HavokDocument document) => ((dynamic)document.Root).m_namedVariants[0].m_name = $"edit {Edits++}";

        /// <summary>A document of its own, with the same types as the first.</summary>
        private HavokDocument Copy(HavokDocument document)
        {
            var copy = HavokFile.Read(HavokFile.Write(document), document.Profile, document.Compendium);
            Edit(copy);
            return copy;
        }

        public string[] DoCollision(string command)
        {
            var (verb, rest) = Split(command);
            switch (verb)
            {
                case "edit":
                    Edit(Collision.GetEditableDocument(rest));
                    Collision.MarkModified(rest);
                    break;
                case "add":
                    var (name, source) = From(rest);
                    Collision.AddMapCollision(Map, name[..1], name, Copy(Collision.GetEditableDocument(source)));
                    break;
                case "remove":
                    if (!Collision.RemoveMapCollision(Map, rest.Split('|'), out _)) throw new InvalidOperationException(command);
                    break;
                case "save":
                    if (!Collision.SaveMapCollisionFiles(Map)) throw new InvalidOperationException(command);
                    return [.. IsLoose(Game) ? Loose() : new[] { "h", "l", "f" }.SelectMany(type => Saved(CollisionPath(Game, type)))];
            }

            return [.. Collision.GetMapCollisionNames(Map).Select(n => $"{n}|{Collision.IsAddedOrChangedCollision(Map, n)}").Order(StringComparer.Ordinal)];
        }

        public string[] DoNavmesh(string command)
        {
            var (verb, rest) = Split(command);
            switch (verb)
            {
                case "edit":
                    Edit(Navmesh.GetDocument(Map, rest));
                    break;
                case "add":
                    var (name, source) = From(rest);
                    Navmesh.SetDocument(Map, name, Copy(Navmesh.GetDocument(Map, source)));
                    break;
                case "remove":
                    foreach (var file in rest.Split('|')) Navmesh.SetDocument(Map, file, null);
                    break;
                case "save":
                    if (!Navmesh.SaveHavokNavmeshModels(Map)) throw new InvalidOperationException(command);
                    return [.. Saved(NavmeshPath(Game))];
            }

            return [.. Navmesh.GetMapNavmeshNames(Map).Order(StringComparer.Ordinal)];
        }

        private static (string, string) Split(string command) => command.Split(' ', 2) is [var verb, var rest] ? (verb, rest) : (command, "");

        private static (string, string) From(string rest) => rest.Split(" from ") is [var name, var source] ? (name, source) : throw new ArgumentException(rest);

        ///------------------------------------------------------------
        /// What the project has on the disk
        ///------------------------------------------------------------
        private IEnumerable<string> Loose() =>
            Directory.GetFiles(Path.Join(Folder, "project", "map", Map)).Order(StringComparer.Ordinal).Select(path => $"{Path.GetFileName(path)}|{Hash(File.ReadAllBytes(path))}");

        private IEnumerable<string> Saved(string file)
        {
            var path = Path.Join(Folder, "project", file);
            if (!File.Exists(path)) return [];
            List<BinderFile> files = !path.EndsWith("bhd") ? BND4.Read(File.ReadAllBytes(path)).Files
                : Game is ProjectType.DS1R ? BXF3.Read(File.ReadAllBytes(path), File.ReadAllBytes(path[..^3] + "bdt")).Files
                : BXF4.Read(File.ReadAllBytes(path), File.ReadAllBytes(path[..^3] + "bdt")).Files;
            return files.Select(Describe);
        }

        private static string Describe(BinderFile file)
        {
            var type = DCXType.None;
            var data = file.Bytes.ToArray();
            if (DCX.Is(data)) data = DCX.Decompress(data, out type).ToArray();
            return $"{file.Name}|{file.ID}|{(int)file.Flags}|{type}|{Hash(data)}";
        }

        private static string Hash(byte[] data) => data.Aggregate(2166136261u, (hash, b) => (hash ^ b) * 16777619).ToString("x8");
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
