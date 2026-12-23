using Andre.IO.VFS;
using Microsoft.Extensions.Logging.Abstractions;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MapEditor;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;

namespace Smithbox.Parity.MapSessionFixtures;

/// <summary>
/// What the Map Editor makes of a map of every format: its objects and their tree, the file it writes with and without edits
/// to the list of objects, and where the map offset puts the objects of other files. Without a renderer.
/// </summary>
public sealed class MapSession : IFixtureGenerator
{
    public string Crate => "ed-map";

    private const BindingFlags All = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

    private const string MapName = "m24_01_00_00";

    /// <summary>The maps that MapRead made for sb-maps.</summary>
    private static readonly (ProjectType Type, string Name)[] Games =
    [
        (ProjectType.DES, "des"), (ProjectType.DS1, "ds1"), (ProjectType.DS2S, "ds2s"), (ProjectType.BB, "bb"), (ProjectType.DS3, "ds3"),
        (ProjectType.SDT, "sdt"), (ProjectType.ER, "er"), (ProjectType.NR, "nr"), (ProjectType.AC6, "ac6"), (ProjectType.DB_NT, "db_nt"),
    ];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= NullLoggerFactory.Instance;
        if (StudioCore.Smithbox.Instance == null)
        {
            // Without a renderer the objects make no models
            var program = (StudioCore.Smithbox)RuntimeHelpers.GetUninitializedObject(typeof(StudioCore.Smithbox));
            program.CurrentBackend = RenderingBackend.OpenGL;
            StudioCore.Smithbox.Instance = program;
        }

        var root = typeof(MapSession).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var maps = Path.GetFullPath(Path.Join(root, "..", "crates", "sb-maps", "tests", "fixtures", "read"));
        fixtures.Json("session/maps.json", Games.Select(game =>
        {
            var original = DCX.Decompress(File.ReadAllBytes(Path.Join(maps, $"{game.Name}_original.msb.dcx"))).ToArray();
            var map = Load(game.Type, original);
            var edits = Edits(game.Type, original);
            void Write(string name, byte[] file) =>
                fixtures.Bytes($"session/{game.Name}_{name}.msb.dcx", DCX.Compress(file, DCX.Type.DCX_DFLT_10000_44_9));
            Write("unchanged", Save(game.Type, original, map));
            map = Load(game.Type, original);
            foreach (var edit in edits)
                Do(map, edit);
            Write("edited", Save(game.Type, original, map));
            return new { Game = game.Type.ToString(), game.Name, Objects = Objects(Load(game.Type, original)), Edits = edits };
        }).ToArray());
        fixtures.Json("session/offsets.json", Offsets());
        fixtures.Json("session/lights.json", LightGames.Select(game => Lights(fixtures, game, File.ReadAllBytes(Path.Join(maps, $"{game.Name}_original.msb.dcx")))).ToArray());
    }

    private static MapContainer NewContainer(ProjectType game)
    {
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } };
        var view = (MapEditorView)RuntimeHelpers.GetUninitializedObject(typeof(MapEditorView));
        typeof(MapEditorView).GetField("<Project>k__BackingField", All)?.SetValue(view, project);
        typeof(MapEditorView).GetField("Project", All)?.SetValue(view, project);
        return new MapContainer(view, MapName);
    }

    private static MapContainer Load(ProjectType game, byte[] file)
    {
        var map = NewContainer(game);
        map.LoadMSB(MsbGameAdapter.For(game).Read(file));
        return map;
    }

    /// <summary>MapUniverse.SaveMSB up to the compression.</summary>
    private static byte[] Save(ProjectType game, byte[] original, MapContainer map)
    {
        var msb = MsbGameAdapter.For(game).CreateForWrite(original);
        map.SerializeToMSB(msb, game);
        return msb.Write(DCX.Type.None);
    }

    ///------------------------------------------------------------
    /// The tree
    ///------------------------------------------------------------
    private static string Describe(Entity entity) => entity.WrappedObject switch
    {
        MapTransformNode node => $"{((MsbEntity)entity).Type}|{node.Name}",
        var entry => $"{((MsbEntity)entity).Type}|{entry.GetType().FullName}|{(entry as IMsbEntry)?.Name}",
    };

    private static object Objects(MapContainer map)
    {
        var objects = map.Objects;
        return new
        {
            // In the order they are saved, and that they have below the root
            Objects = objects.Select(Describe),
            Models = map.Models.Select(Describe),
            Root = Describe(map.RootObject),
            // Of the objects their index, and -1 for the offset
            Children = string.Join(' ', map.RootObject.Children.Select(child => child == map.MapOffsetNode ? -1 : objects.IndexOf(child))),
            Grandchildren = map.RootObject.Children.Sum(child => child.Children.Count),
            Offset = Describe(map.MapOffsetNode),
        };
    }

    ///------------------------------------------------------------
    /// Edits
    ///------------------------------------------------------------
    /// <summary>Takes the object at an index out, or puts a copy of it with another name in, or moves it.</summary>
    private sealed record Edit(string Kind, int Index, int To, string Name);

    private static void Do(MapContainer map, Edit edit)
    {
        var entity = (MsbEntity)map.Objects[edit.Index];
        if (edit.Kind == "Copy")
        {
            var entry = (IMsbEntry)entity.WrappedObject.GetType().GetMethod("DeepCopy", Type.EmptyTypes).Invoke(entity.WrappedObject, null);
            entry.Name = edit.Name;
            map.Objects.Insert(edit.To, new MsbEntity(null, map, entry, entity.Type));
            return;
        }
        map.Objects.RemoveAt(edit.Index);
        if (edit.Kind == "Move")
            map.Objects.Insert(edit.To, entity);
    }

    /// <summary>Objects that others refer to can't be taken out, or the map isn't saved.</summary>
    private static List<Edit> Edits(ProjectType game, byte[] original)
    {
        var edits = new List<Edit>();
        void Try(Edit edit)
        {
            var map = Load(game, original);
            foreach (var other in edits)
                Do(map, other);
            try
            {
                Do(map, edit);
                Save(game, original, map);
                edits.Add(edit);
            }
            catch (Exception e) when (e is MSB.MissingReferenceException or KeyNotFoundException)
            {
                // The second is what the shapes of a composite region give
            }
        }
        var count = Load(game, original).Objects.Count;
        Try(new("Remove", Load(game, original).Objects.FindIndex(o => (o.WrappedObject as IMsbEntry)?.Name == "removed"), 0, ""));
        for (var index = 0; index < count - 6; index += count / 8)
        {
            Try(new("Remove", index, 0, ""));
            Try(new("Copy", index + 1, index + 4, $"copy {index}"));
            Try(new("Move", index + 3, index, ""));
            // Parts among the events
            Try(new("Move", index + 2, count - 4 - index / 2, ""));
        }
        return edits;
    }

    ///------------------------------------------------------------
    /// Map offset
    ///------------------------------------------------------------
    private static readonly float[] Angles = [0, -0f, 1, 30, 45, 90, 134.5f, 179.99f, 180, -180, 181, 270, 359.5f, 360, -90, -45.25f, 720.5f, 1e-7f, 12345.678f, float.NaN];

    private static object Offsets()
    {
        static float[] Values(Vector3 v) => [v.X, v.Y, v.Z];
        MapTransformNode Offset(ProjectType game, IMsb msb)
        {
            var map = NewContainer(game);
            map.LoadMSB(msb);
            return (MapTransformNode)map.MapOffsetNode.WrappedObject;
        }
        object Case(ProjectType game, IMsb msb, Func<float, IMsbEvent> offset, string field)
        {
            var place = new Vector3(12.5f, -3, 0.1f);
            var nodes = Angles.Select(angle =>
            {
                var file = (IMsb)Activator.CreateInstance(msb.GetType());
                // Only the last one counts
                foreach (var (at, turned) in new[] { (Vector3.One, 17f), (place, angle) })
                {
                    var added = offset(turned);
                    added.GetType().GetProperty(field).SetValue(added, at);
                    file.Events.Add(added);
                }
                return Offset(game, file);
            }).ToArray();
            return new
            {
                Game = game.ToString(), Position = Values(nodes[0].Position), Scale = Values(nodes[0].Scale), Angles,
                Rotations = nodes.Select(node => Values(node.Rotation)),
            };
        }
        return new[]
        {
            Case(ProjectType.DS2S, new MSB2(), _ => new MSB2.Event.MapOffset(), "Translation"),
            Case(ProjectType.BB, new MSBB(), y => new MSBB.Event.MapOffset { RotationY = y }, "Position"),
            Case(ProjectType.DS3, new MSB3(), y => new MSB3.Event.MapOffset { RotationY = y }, "Position"),
            Case(ProjectType.SDT, new MSBS(), y => new MSBS.Event.MapOffset { RotationY = y }, "Position"),
            Case(ProjectType.AC6, new MSB_AC6(), y => new MSB_AC6.Event.MapOffset { Rotation = y }, "Translation"),
        };
    }

    ///------------------------------------------------------------
    /// Lights
    ///------------------------------------------------------------
    /// <summary>With the version and size of the lights that the game has.</summary>
    private static readonly (ProjectType Type, string Name, int Version, int Size)[] LightGames =
    [
        (ProjectType.DS2S, "ds2s", 2, 0xC0), (ProjectType.BB, "bb", 5, 0xC0), (ProjectType.DS3, "ds3", 6, 0xC8),
        (ProjectType.ER, "er", 18, 0xE8), (ProjectType.AC6, "ac6", 18, 0xE8),
    ];

    /// <summary>MapUniverse.LoadLights, edits to the lights of the first file, and SaveBTL. Two files are of the map and one isn't.</summary>
    private static object Lights(Fixtures fixtures, (ProjectType Type, string Name, int Version, int Size) game, byte[] file)
    {
        var folder = Directory.CreateTempSubdirectory("smithbox-map-session-").FullName;
        try
        {
            var files = new RealVirtualFileSystem(folder, false);
            var isDs2 = game.Type is ProjectType.DS2S;
            var entries = new HashSet<FileDictionaryEntry>();
            foreach (var name in isDs2 ? ["g24_01_00_00", "g24_02_00_00"] : new[] { $"{MapName}_0000", $"{MapName}_0001", "m24_02_00_00_0000" })
            {
                var path = isDs2 ? $"/model/map/{name}.gibhd" : $"/map/{MapName}/{name}.btl.dcx";
                var lights = new BTL { Version = game.Version, LightSize = game.Size, LongOffsets = game.Size != 0xC0, Compression = DCX.Type.DCX_DFLT_10000_44_9 };
                lights.Lights.AddRange(Enumerable.Range(0, 4).Select(index => NewLight($"{name[^4..]} {index}", index)));
                WriteLights(files, path, lights.Write());
                entries.Add(new() { Path = path, Filename = name, Extension = isDs2 ? "gibhd" : "btl", Folder = Path.GetDirectoryName(path).Replace('\\', '/') });
            }
            foreach (var entry in entries)
                KeepLights(fixtures, files, entry, $"{game.Name}_{entry.Filename}_original");

            var map = Load(game.Type, file);
            var view = map.OwnerView;
            var project = view.Project;
            project.VFS = new ProjectVFS(project) { FS = files, ProjectFS = files };
            project.Locator = new ProjectFileLocator(project);
            (isDs2 ? project.Locator.DS2_LightFiles : project.Locator.LightFiles).Entries = entries;
            project.Handler = (ProjectEditorHandler)RuntimeHelpers.GetUninitializedObject(typeof(ProjectEditorHandler));
            project.Handler.MapData = (MapData)RuntimeHelpers.GetUninitializedObject(typeof(MapData));
            project.Handler.MapData.PrimaryBank = new MapBank("Primary", project, files);
            var universe = (MapUniverse)RuntimeHelpers.GetUninitializedObject(typeof(MapUniverse));
            (universe.View, universe.Project) = (view, project);

            universe.LoadLights(map);
            var nodes = map.BTLParents.Select(node => new
            {
                Name = (string)node.WrappedObject,
                IsUnderOffset = node.Parent == map.MapOffsetNode,
                Lights = node.Children.Select(light => ((BTL.Light)light.WrappedObject).Name).ToArray(),
                Places = node.Children.Select(light => map.Objects.IndexOf(light)).ToArray(),
            }).ToArray();

            // Nothing is written without an edit
            var written = new List<string>();
            files.FileWritten += path => written.Add(path);
            if (!universe.SaveBTL(view, map) || written.Count > 0)
                throw new InvalidDataException("Lights were written without an edit");

            var children = map.BTLParents[0].Children;
            var edited = (BTL.Light)children[1].WrappedObject;
            (edited.Name, edited.Radius, edited.Position) = ("edited", 12.5f, new Vector3(1, -2, 0.1f));
            var copy = ((BTL.Light)children[0].WrappedObject).Clone();
            copy.Name = "copy";
            map.BTLParents[0].RemoveChild(children[2]);
            map.BTLParents[0].AddChild(new MsbEntity(null, map, copy, MsbEntityType.Light), 1);
            if (!universe.SaveBTL(view, map))
                throw new InvalidDataException("The lights weren't saved");
            var first = entries.First();
            KeepLights(fixtures, files, first, $"{game.Name}_{first.Filename}_edited");
            return new
            {
                Game = game.Type.ToString(), game.Name, Nodes = nodes,
                Files = entries.Select(entry => entry.Path), Written = written.Select(path => Path.GetFileName(path)).Distinct().Order(StringComparer.Ordinal),
            };
        }
        finally
        {
            Directory.Delete(folder, true);
        }
    }

    private static BTL.Light NewLight(string name, int index) => new()
    {
        Name = name, Type = (BTL.LightType)(index % 3), Position = new(index, 0.5f * index, -index), Rotation = new(0, index, 0), Radius = 5 + index,
        DiffusePower = 0.3f * index, CastShadows = index == 1, EventID = 100 + index, UniqueIdTime = 1, UniqueIdPart1 = 2, UniqueIdPart2 = 3, UniqueIdPart3 = (uint)index,
    };

    /// <summary>In Dark Souls II between other files, which stay as they are.</summary>
    private static void WriteLights(VirtualFileSystem files, string path, byte[] lights)
    {
        if (!path.EndsWith(".gibhd"))
        {
            files.WriteFile(path, lights);
            return;
        }
        var binder = new BXF4 { Version = "07D7R6" };
        foreach (var (name, data) in new[] { ("atlas.btab.dcx", new byte[] { 1, 2, 3 }), ("light.btl.dcx", lights), ("probe.btpb.dcx", new byte[] { 4 }) })
            binder.Files.Add(new BinderFile(SoulsFormats.Binder.FileFlags.Flag1, binder.Files.Count, $@"N:\FRPG2\{name}", data));
        binder.Write(out byte[] header, out byte[] contents);
        files.WriteFile(path, header);
        files.WriteFile(path.Replace(".gibhd", ".gibdt"), contents);
    }

    private static void KeepLights(Fixtures fixtures, VirtualFileSystem files, FileDictionaryEntry entry, string name)
    {
        fixtures.Bytes($"session/lights/{name}.{(entry.Extension == "gibhd" ? "gibhd" : "btl.dcx")}", files.ReadFile(entry.Path).Value.Span);
        if (entry.Extension == "gibhd")
            fixtures.Bytes($"session/lights/{name}.gibdt", files.ReadFile(entry.Path.Replace(".gibhd", ".gibdt")).Value.Span);
    }
}
