using Andre.Formats;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MapEditor;
using StudioCore.Editors.ParamEditor;
using StudioCore.Interface;
using StudioCore.Renderer;
using StudioCore.Utilities;
using System.Collections;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.MapEntitiesFixtures;

/// <summary>
/// What C# knows about the objects of maps: where they are, what they are, who refers to whom, which fields a name finds and what
/// they are called. The maps are those of MsbFixtures, loaded into a real MapContainer whose view has nothing but its project.
/// Random values come from a generator that the test has too, so only results are written.
/// </summary>
public sealed class MapEntities : IFixtureGenerator
{
    public string Crate => "ed-map";

    private const BindingFlags All = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
    private const BindingFlags Shown = BindingFlags.Instance | BindingFlags.Public;
    private const string MapName = "m24_01_00_00";
    private const int Rounds = 12;

    private static readonly (ProjectType Type, string Map, string Name)[] Games =
    [
        (ProjectType.DES, "des/full", "des"), (ProjectType.DS1R, "ds1/full-be", "ds1r"), (ProjectType.DS2, "ds2/le/full", "ds2"), (ProjectType.DS2S, "ds2/scholar/full", "ds2s"),
        (ProjectType.BB, "bb/full", "bb"), (ProjectType.DS3, "ds3/full", "ds3"), (ProjectType.SDT, "sdt/full", "sdt"), (ProjectType.ER, "er/full", "er"),
        (ProjectType.NR, "nr/full", "nr"), (ProjectType.AC6, "ac6/full", "ac6"), (ProjectType.DB_NT, "db_nt/full", "db_nt"),
    ];

    private Fixtures _fixtures;

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(MapEntities).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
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
        // Without a renderer, the objects of a map have no meshes to move
        var before = StudioCore.Smithbox.Instance;
        StudioCore.Smithbox.Instance = Blank<StudioCore.Smithbox>();
        StudioCore.Smithbox.Instance.CurrentBackend = RenderingBackend.OpenGL;
        try
        {
            Write("kinds", Kinds());
            var maps = Path.GetFullPath(Path.Join(root, "..", "crates", "sb-msb", "tests", "fixtures"));
            foreach (var (type, map, name) in Games)
            {
                IMsb Read() => MsbGameAdapter.For(type).Read(File.ReadAllBytes(Path.Join(maps, map + ".msb")));
                Write($"maps/{name}", new { Game = type.ToString(), Map = map, Transforms = Transforms(Load(type, Read())), References = References(Load(type, Read())), Fields = Fields(Load(type, Read())), Ids = Ids(Load(type, Read())) });
            }
            foreach (var type in new[] { ProjectType.DS1R, ProjectType.DS3, ProjectType.SDT, ProjectType.ER, ProjectType.NR })
                Write($"names/{type.ToString().ToLowerInvariant()}", InProject(type, Names));
            Write("names/ds2s", InProject(ProjectType.DS2S, Rows));
        }
        finally
        {
            StudioCore.Smithbox.Instance = before;
        }
    }

    private void Write(string name, object value) => _fixtures.Json($"entities/{name}.json", value);

    private static T Blank<T>() where T : class
    {
        var made = (T)RuntimeHelpers.GetUninitializedObject(typeof(T));
        GC.SuppressFinalize(made);
        return made;
    }

    private static void Set(object target, string name, object value) => target.GetType().GetField(name, All).SetValue(target, value);

    ///------------------------------------------------------------
    /// Random values, as the test makes them
    ///------------------------------------------------------------
    private sealed class Dice(ulong state)
    {
        private static readonly float[] Special = [0, 90, -90, 180, -180, 360, 45, -135];

        public uint Below(uint count)
        {
            state += 0x9E3779B97F4A7C15;
            var mixed = (state ^ (state >> 30)) * 0xBF58476D1CE4E5B9;
            mixed = (mixed ^ (mixed >> 27)) * 0x94D049BB133111EB;
            return (uint)((mixed ^ (mixed >> 31)) % count);
        }

        public float Distance() => ((int)Below(2_000_001) - 1_000_000) / 1000f;
        public float Degrees() => Below(4) == 0 ? Special[Below(8)] : ((int)Below(720_001) - 360_000) / 1000f;
        public float Radians() => Degrees() / 50f;
        public float Size() => Below(4) == 0 ? Below(2) : Below(5_001) / 1000f;

        public Vector3 Three(Func<float> next)
        {
            var x = next();
            var y = next();
            return new Vector3(x, y, next());
        }

        public Transform Transform()
        {
            var position = Three(Distance);
            var angles = Three(Radians);
            return new Transform(position, angles, Three(Size));
        }

        public MSB.Shape Shape()
        {
            switch (Below(7))
            {
                case 0: return new MSB.Shape.Point();
                case 1: return new MSB.Shape.Circle { Radius = Size() };
                case 2: return new MSB.Shape.Sphere { Radius = Size() };
                case 3: return new MSB.Shape.Cylinder { Radius = Size(), Height = Size() };
                case 4: return new MSB.Shape.Rectangle { Width = Size(), Depth = Size() };
                case 5: return new MSB.Shape.Box { Width = Size(), Depth = Size(), Height = Size() };
                default: return new MSB.Shape.Composite();
            }
        }
    }

    private static string Hash(IEnumerable<string> lines) =>
        Encoding.UTF8.GetBytes(string.Join('\n', lines)).Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL).ToString("x16");

    ///------------------------------------------------------------
    /// Maps
    ///------------------------------------------------------------
    private static MapEditorView View(ProjectEntry project)
    {
        var view = Blank<MapEditorView>();
        view.Project = project;
        return view;
    }

    private static MapContainer Load(ProjectType game, IMsb msb)
    {
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game } };
        var map = new MapContainer(View(project), MapName);
        map.LoadMSB(msb);

        var lights = new BTL { Lights = [new BTL.Light { Name = "light" }, new BTL.Light { Name = "" }, new BTL.Light { Name = "light" }] };
        map.LoadBTL(new FileDictionaryEntry { Filename = $"{MapName}_0000" }, lights);
        var points = Blank<AIP>();
        points.Points = [new AIP.AutoInvadePointInstance(), new AIP.AutoInvadePointInstance()];
        map.LoadAIP(MapName, points);
        map.LoadMPW(MapName, new MPW { Panels = [new MPW.Panel(), new MPW.Panel()] });
        map.LoadFVB($"{MapName}_fog", new FVB { Volumes = [new FVB.Volume { Name = "fog" }] });
        var limits = new MSLD { Areas = [new MSLD.Area { CollisionNumber = 1234 }, new MSLD.Area { CollisionNumber = 1234567 }] };
        limits.Areas[0].Edges.AddRange([new MSLD.Edge(), new MSLD.Edge()]);
        limits.Areas[1].Edges.AddRange([new MSLD.Edge(), new MSLD.Edge()]);
        map.LoadMSLD(MapName, limits);
        var atlas = new BTAB { Entries = [new BTAB.Entry { PartName = "atlas" }, new BTAB.Entry()] };
        map.LoadBTAB($"{MapName}_0001", atlas);
        map.LoadBTPB($"{MapName}_0002", new BTPB { Groups = [new BTPB.Group { Name = "probes" }] });
        var navmesh = new NVA();
        navmesh.Navmeshes.AddRange([new NVA.Navmesh(), new NVA.Navmesh()]);
        navmesh.LevelConnectors.Add(new NVA.LevelConnector());
        // The names of its files don't matter, but making them needs more of a project than this for some games
        project.Descriptor.ProjectType = game == ProjectType.DS3 ? game : ProjectType.AC6;
        map.LoadNVA(MapName, navmesh);
        project.Descriptor.ProjectType = game;
        foreach (var entity in Everything(map))
            GC.SuppressFinalize(entity);
        return map;
    }

    /// <summary>The objects, then the root, the offset and the nodes of files.</summary>
    private static List<Entity> Everything(MapContainer map) =>
        [.. map.Objects, map.RootObject, map.MapOffsetNode, .. map.MapOffsetNode.Children.Where(c => !map.Objects.Contains(c))];

    ///------------------------------------------------------------
    /// Transforms
    ///------------------------------------------------------------
    private static void Place(object wrapped, Dice dice)
    {
        void Put<T>(string name, Func<PropertyInfo, T> value)
        {
            if (wrapped.GetType().GetProperty(name) is { CanWrite: true } property && property.PropertyType == typeof(T))
                property.SetValue(wrapped, value(property));
        }
        Put("Position", _ => dice.Three(dice.Distance));
        Put("Rotation", p => dice.Three(p.GetCustomAttribute<RotationRadians>() != null ? dice.Radians : dice.Degrees));
        Put("RotationY", _ => dice.Degrees());
        Put("Scale", _ => wrapped is MapTransformNode && dice.Below(3) > 0 ? Vector3.One : dice.Three(dice.Size));
        var shape = wrapped.GetType().GetProperty("Shape") != null ? dice.Shape() : null;
        try
        {
            Put("Shape", _ => shape);
        }
        catch (TargetInvocationException)
        {
            // The older games have no composite shapes
            Put<MSB.Shape>("Shape", _ => new MSB.Shape.Point());
        }
        Put("Start", _ => dice.Three(dice.Distance));
        Put("End", _ => dice.Below(4) == 0 && wrapped is MSLD.Edge edge ? edge.Start : dice.Three(dice.Distance));
        if (wrapped is MSLD.Edge)
            Put("Height", _ => dice.Size());
    }

    private static string Bits(params float[] values) => string.Concat(values.Select(v => (float.IsNaN(v) ? 0x7FC00000 : BitConverter.SingleToUInt32Bits(v)).ToString("X8")));
    private static string Bits(Vector3 v) => Bits(v.X, v.Y, v.Z);
    private static string Bits(Transform t) => Bits(t.Position) + Bits(t.Rotation.X, t.Rotation.Y, t.Rotation.Z, t.Rotation.W) + Bits(t.Scale);
    private static string Bits(Matrix4x4 m) => Bits(m.M11, m.M12, m.M13, m.M14, m.M21, m.M22, m.M23, m.M24, m.M31, m.M32, m.M33, m.M34, m.M41, m.M42, m.M43, m.M44);

    /// <summary>The fields that an action sets, without running it.</summary>
    private static IEnumerable<string> Values(ViewportAction action)
    {
        if (action is ViewportCompoundAction compound)
            return compound.Children.SelectMany(Values);
        if (action is not PropChangeAction change)
            return [];
        var changed = typeof(PropChangeAction).GetField("ChangedObject", All).GetValue(change);
        return ((IEnumerable)typeof(PropChangeAction).GetField("Changes", All).GetValue(change)).Cast<object>().Select(c =>
        {
            var name = changed is Param.Cell cell ? cell.Def.InternalName : ((PropertyInfo)c.GetType().GetField("Property").GetValue(c)).Name;
            var value = c.GetType().GetField("NewValue").GetValue(c);
            return $"{name}={(value is Vector3 v ? Bits(v) : Bits((float)value))}";
        });
    }

    /// <summary>Everything that is worked out about where an object is, one after another.</summary>
    private static string Where(Entity entity, Dice dice)
    {
        var (original, current) = (dice.Transform(), dice.Transform());
        var parents = MapPlacement.GetParentWorld(entity);
        var moved = dice.Below(4) switch
        {
            0 => parents,
            1 => parents * Matrix4x4.CreateTranslation(dice.Three(dice.Distance)),
            _ => dice.Transform().WorldMatrix
        };
        // The cast of that rotation fails in C#
        if (entity.WrappedObject?.GetType().GetProperty("Rotation") is { } rotation && rotation.PropertyType != typeof(Vector3))
            return "";
        var local = entity.GetLocalTransform();
        var gizmo = entity.ProjectGizmoDelta(original, current);
        string[] parts =
        [
            Bits(local), Bits(local.EulerRotation), Bits(local.EulerRotationXZY), Bits(entity.GetRootTransform()), Bits(entity.GetRootLocalTransform()), Bits(entity.GetWorldMatrix()),
            Bits(parents), Bits(gizmo), .. Values(entity.GetUpdateTransformAction(gizmo, true)), .. Values(entity.GetUpdateTransformAction(current)),
            "keep", .. Values(MapPlacement.BuildKeepWorldAction([(entity, moved)]))
        ];
        return string.Join(' ', parts);
    }

    private static object Transforms(MapContainer map)
    {
        var all = Everything(map);
        // The other files are the same in all games
        var hasFiles = map.SourceMsb is MSBE;
        string[] Round(int round)
        {
            var dice = new Dice((ulong)round);
            foreach (var entity in all)
                Place(entity.WrappedObject, dice);
            return all.Select(entity => Where(entity, dice)).ToArray();
        }
        var rounds = Enumerable.Range(0, Rounds).Select(Round).ToArray();
        return new
        {
            Count = all.Count,
            Rounds = rounds.Select(Hash),
            Kinds = Hash(all.Cast<MsbEntity>().Select(e => $"{e.Type} {e.HasTransform}")),
            // To look at, and for systems whose C runtime has other sines
            Samples = rounds[0].Select((line, index) => (line, index)).Where(l => l.index % 25 == 3 || hasFiles && l.index >= all.Count - 32).ToDictionary(l => l.index.ToString(), l => l.line)
        };
    }

    ///------------------------------------------------------------
    /// Kinds
    ///------------------------------------------------------------
    private static object Kinds()
    {
        static IEnumerable<Type> Nested(Type type) => type.GetNestedTypes().SelectMany(t => Nested(t).Prepend(t));
        var maps = new[] { typeof(MSBD), typeof(MSB1), typeof(MSB2), typeof(MSBB), typeof(MSB3), typeof(MSBS), typeof(MSBE), typeof(MSB_NR), typeof(MSB_AC6), typeof(MSB_DB_NT) };
        var types = maps.SelectMany(Nested).Where(t => !t.IsAbstract && t.IsAssignableTo(typeof(IMsbEntry)) && !t.IsAssignableTo(typeof(IMsbModel)));
        var questions = typeof(EntityHelper).GetMethods(BindingFlags.Public | BindingFlags.Static)
            .Where(m => m.ReturnType == typeof(bool) && m.GetParameters() is [{ } parameter] && parameter.ParameterType == typeof(Entity)).ToArray();
        var map = new ObjectContainer(null, MapName);
        string Answers(object wrapped)
        {
            var entity = new Entity(null, map, wrapped);
            GC.SuppressFinalize(entity);
            return string.Join(' ', questions.Where(q => (bool)q.Invoke(null, [entity])).Select(q => q.Name).Order(StringComparer.Ordinal));
        }
        return types.GroupBy(type => Answers(Activator.CreateInstance(type, true))).ToDictionary(g => g.Key, g => g.Select(t => t.FullName).ToArray());
    }

    ///------------------------------------------------------------
    /// References
    ///------------------------------------------------------------
    private static object References(MapContainer map)
    {
        // Names that several objects have, also in other lists
        var dice = new Dice(77);
        var renamed = new List<string>();
        var named = map.Objects.Where(o => o.WrappedObject is IMsbEntry || o.WrappedObject is BTL.Light).ToArray();
        for (var i = 0; i < 24; i++)
        {
            var (object_, other) = (named[dice.Below((uint)named.Length)], named[dice.Below((uint)named.Length)]);
            var name = MsbReferences.GetSlots(other).Select(s => s.Value).FirstOrDefault() ?? other.Name;
            object_.Name = name;
            renamed.Add($"{map.Objects.IndexOf(object_)}={name}");
        }
        Entity.BuildReferenceMaps(map.Objects);
        string Indexes(IEnumerable<object> entities) => string.Join(',', entities.Select(e => map.Objects.IndexOf((Entity)e)));
        return new
        {
            Renamed = renamed,
            From = map.Objects.Select((o, i) => (o, i)).Where(o => o.o.References.Count > 0)
                .ToDictionary(o => o.i.ToString(), o => o.o.References.Select(r => $"{r.Key}={Indexes(r.Value)}").ToArray()),
            To = map.Objects.Select((o, i) => (o, i)).Where(o => o.o.ReferencingObjects?.Count > 0).ToDictionary(o => o.i.ToString(), o => Indexes(o.o.ReferencingObjects)),
            Exact = MsbReferences.FindReferencesTo(map, map.Objects)
                .Select(r => $"{map.Objects.IndexOf(r.Slot.Referrer)} {r.Slot.FieldName} {map.Objects.IndexOf(r.Target)}").ToArray()
        };
    }

    ///------------------------------------------------------------
    /// Fields
    ///------------------------------------------------------------
    private static Type ItemType(Type type)
    {
        for (var t = type; t != null; t = t.BaseType)
            if (t.IsGenericType && t.GetGenericTypeDefinition() == typeof(List<>))
                return t.GetGenericArguments()[0];
        return type.IsArray ? type.GetElementType() : null;
    }

    private static IEnumerable<PropertyInfo> Properties(Type type) => type.GetProperties(Shown).Where(p => p.GetIndexParameters().Length == 0);

    private static bool HasFields(Type type) => type.IsNested && !type.IsEnum && type.FullName.StartsWith("SoulsFormats.", StringComparison.Ordinal);

    /// <summary>The names of all properties of a type and of what is inside of it.</summary>
    private static void Collect(Type type, HashSet<Type> seen, HashSet<string> names)
    {
        if (!seen.Add(type))
            return;
        foreach (var variant in type.IsAbstract ? type.GetNestedTypes().Where(t => t.IsSubclassOf(type)) : [])
            Collect(variant, seen, names);
        foreach (var property in Properties(type))
        {
            names.Add(property.Name);
            var inner = ItemType(property.PropertyType) ?? property.PropertyType;
            if (HasFields(inner))
                Collect(inner, seen, names);
        }
    }

    /// <summary>The way from an object to one inside of it.</summary>
    private static string PathTo(object from, object to)
    {
        if (ReferenceEquals(from, to))
            return "";
        foreach (var property in Properties(from.GetType()))
        {
            var value = property.GetValue(from);
            if (value is IList list && HasFields(ItemType(property.PropertyType) ?? typeof(object)))
            {
                for (var i = 0; i < list.Count; i++)
                    if (list[i] != null && PathTo(list[i], to) is { } rest)
                        return $"{property.Name}[{i}].{rest}";
            }
            else if (value != null && HasFields(property.PropertyType) && PathTo(value, to) is { } rest)
                return $"{property.Name}.{rest}";
        }
        return null;
    }

    /// <summary>What every name in the map finds in one object of each type, in upper case every other time.</summary>
    private static object Fields(MapContainer map)
    {
        var dice = new Dice(5);
        foreach (var entity in map.Objects)
            Place(entity.WrappedObject, dice);
        var objects = map.Objects.Select((o, i) => (o.WrappedObject, Index: i)).Where(o => o.WrappedObject is not NVA)
            .DistinctBy(o => (o.WrappedObject.GetType(), o.WrappedObject.GetType().GetProperty("Shape")?.GetValue(o.WrappedObject)?.GetType())).ToArray();
        var names = new HashSet<string>();
        var seen = new HashSet<Type>();
        foreach (var (wrapped, _) in objects)
            Collect(wrapped.GetType(), seen, names);
        string Find(string name, object wrapped)
        {
            var property = PropFinderUtil.FindProperty(name, wrapped);
            if (property == null)
                return null;
            var path = PathTo(wrapped, PropFinderUtil.FindPropertyObject(property, wrapped)) ?? throw new Exception($"{wrapped} {name}");
            return path + property.Name;
        }
        var sorted = names.Order(StringComparer.Ordinal).ToArray();
        return new
        {
            Names = string.Join(' ', sorted),
            Found = objects.Select(o =>
            {
                var found = sorted.Select((name, i) => (name, path: Find(i % 2 == 0 ? name : name.ToUpperInvariant(), o.WrappedObject))).Where(f => f.path != null).ToArray();
                return (o.Index, Own: found.Count(f => f.path == f.name), Inside: string.Join(' ', found.Where(f => f.path != f.name).Select(f => f.path)));
            }).GroupBy(f => f.Inside).Select(g => new { Inside = g.Key, Objects = string.Join(' ', g.Select(f => $"{f.Index}:{f.Own}")) })
        };
    }

    ///------------------------------------------------------------
    /// Entity ids
    ///------------------------------------------------------------
    private static object Ids(MapContainer map)
    {
        // Few enough that several have the same
        var dice = new Dice(9);
        foreach (var entity in map.Objects)
        {
            MsbEntityIds.Set(entity.WrappedObject, dice.Below(40));
            foreach (var name in new[] { "EntityGroupIDs", "EntityGroups" })
                if (entity.WrappedObject.GetType().GetProperty(name)?.GetValue(entity.WrappedObject) is Array groups)
                    for (var i = 0; i < groups.Length; i++)
                        groups.SetValue(Convert.ChangeType(dice.Below(3) == 0 ? dice.Below(60) : 0, groups.GetType().GetElementType()), i);
        }
        var ids = Enumerable.Range(0, 62).Select(i => i.ToString()).Concat(["-1", "010", " 1", "", "x"]).ToArray();
        string Find(Func<string, Entity> find) => string.Join(' ', ids.Select(id => map.Objects.IndexOf(find(id))));
        var bytes = map.Objects.SelectMany(o => Properties(o.WrappedObject.GetType())).Where(p => p.PropertyType == typeof(byte)).Select(p => p.Name).Distinct().Order(StringComparer.Ordinal).Take(20);
        return new
        {
            Enemies = Find(id => map.GetEnemyByID(id)), EnemiesInGroups = Find(id => map.GetEnemyByID(id, true)), Assets = Find(map.GetAssetByID),
            Regions = Find(map.GetRegionByID), Collisions = Find(map.GetCollisionByID),
            Unique = bytes.ToDictionary(name => name, name => string.Join(' ', new byte[] { 0, 1, 7, 200, 255 }.Select(value => map.GetNextUnique(name, value))))
        };
    }

    ///------------------------------------------------------------
    /// Names, with the params of small projects
    ///------------------------------------------------------------
    private static object InProject(ProjectType game, Func<ProjectEntry, object> read)
    {
        var temp = Directory.CreateTempSubdirectory("MapEntities").FullName;
        try
        {
            void Put(string path, byte[] data)
            {
                path = Path.Join(temp, path);
                Directory.CreateDirectory(Path.GetDirectoryName(path));
                File.WriteAllBytes(path, data);
            }
            Directory.CreateDirectory(Path.Join(temp, "project"));
            foreach (var (path, content) in ParamFiles(game))
                Put("game/" + path, content);
            foreach (var (type, id) in new[] { ("Characters", "c9990"), ("Assets", "AEG999_999"), ("MapPieces", "m999999") })
                Put($"project/.smithbox/Assets/Aliases/{type}.json", JsonSerializer.SerializeToUtf8Bytes(new[] { new { ID = id, Name = $"{type} 名", Tags = Array.Empty<string>() } }));
            var files = Directory.GetFiles(temp, "*", SearchOption.AllDirectories).Order(StringComparer.Ordinal)
                .ToDictionary(f => Path.GetRelativePath(temp, f).Replace('\\', '/'), f => Convert.ToBase64String(File.ReadAllBytes(f)));

            var entry = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game") } };
            entry.VFS = new ProjectVFS(entry);
            entry.VFS.Initialize();
            entry.Handler = new ProjectEditorHandler(entry) { ParamEditor = Blank<ParamEditorScreen>() };
            Set(entry.Handler.ParamEditor, "Project", entry);
            entry.Handler.ProjectData = new ProjectData(entry);
            entry.Handler.ProjectData.SetupAliases().Wait();
            var data = entry.Handler.ParamData = new ParamData(entry);
            data.SetupParamDefs().Wait();
            data.PrimaryBank = new("Primary", entry, entry.VFS.FS);
            data.PrimaryBank.Load().Wait();
            return new { Game = game.ToString(), Files = files, Objects = read(entry) };
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private static Param NewParam(ProjectType game, string def, ulong version, IEnumerable<(int Id, string Name)> rows, Action<Param.Row> fill)
    {
        var isOld = game == ProjectType.DS1R;
        var param = new Param(PARAMDEF.XmlDeserialize(Path.Join("Assets", "PARAM", game.ToString(), "Defs", def + ".xml"), true), false, version)
        {
            Format2D = isOld ? Param.FormatFlags1.None : Param.FormatFlags1.Flag01 | Param.FormatFlags1.LongDataOffset | (game == ProjectType.DS2S ? 0 : Param.FormatFlags1.OffsetParamType),
            Format2E = isOld ? Param.FormatFlags2.None : Param.FormatFlags2.UnicodeRowNames | Param.FormatFlags2.Flag02 | Param.FormatFlags2.Flag04,
            ParamdefFormatVersion = isOld ? (byte)0 : (byte)203
        };
        foreach (var (id, name) in rows)
        {
            var row = new Param.Row(id, name, param);
            row.SetRawData(new byte[param.RowSize]);
            fill(row);
            param.AddRow(row);
        }
        return param;
    }

    private static IEnumerable<(string, byte[])> ParamFiles(ProjectType game)
    {
        var dice = new Dice(3);
        if (game == ProjectType.DS2S)
        {
            byte[] start = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
            var binder = new BND4 { Version = "14.04.21" };
            byte[] counter = [0x80, .. start, 0, 0, 0, 1];
            yield return ("enc_regulation.bnd.dcx", [.. start, .. new byte[21], .. SoulsFormats.Util.CryptographyUtility.EncryptAesCtr(binder.Write(), SoulsFormats.Util.Keys.DS2_REGULATION_KEY, counter)]);
            foreach (var (name, def, rows) in new[]
            {
                ("generatorregistparam", "GENERATOR_REGIST_PARAM", new[] { 1, 2 }), ("generatorlocation", "GENERATOR_LOCATION_PARAM", [10, 20, 30]),
                ("generatorparam", "GENERATOR_PARAM", [10, 20, 40]), ("eventparam", "EVENT_PARAM", [5]), ("eventlocation", "GENERATOR_LOCATION_PARAM", [7, 8]),
                ("mapobjectinstanceparam", "GENERATOR_REGIST_PARAM", [9])
            })
                yield return ($"Param/{name}_{MapName}.param", NewParam(game, def, ulong.MaxValue, rows.Select(id => (id, id % 20 == 0 ? null : $"{name} {id}")), row =>
                {
                    foreach (var column in row.Columns.Where(c => c.Def.DisplayType == PARAMDEF.DefType.f32))
                        row[column.Def.InternalName].Value.SetValue(column.Def.InternalName.StartsWith("Scale") ? dice.Size() : column.Def.InternalName.StartsWith("Rot") ? dice.Degrees() : dice.Distance());
                }).Write(DCXType.None));
            yield break;
        }
        var version = game switch { ProjectType.ER => 11601000UL, ProjectType.NR => 10201000UL, _ => ulong.MaxValue };
        var npcs = NewParam(game, "NpcParam", version, [(100, "npc 100"), (200, "npc 200"), (200, "second"), (300, null)], row =>
        {
            foreach (var column in row.Columns.Where(c => c.Def.InternalName.StartsWith("modelDispMask")))
                row[column.Def.InternalName].Value.SetValue((byte)dice.Below(2));
            row["nameId"]?.SetValue(row.ID + 7);
        });
        var lots = NewParam(game, "ItemLotParam", version, [(100, "lot 100"), (200, "lot 200 名")], _ => { });
        var other = NewParam(game, "ItemLotParam", version, [(100, "wrong 100"), (200, "wrong 200")], _ => { });
        var isMapLot = game is ProjectType.ER or ProjectType.NR;
        var files = new (string Name, Param Param)[] { ("NpcParam", npcs), (isMapLot ? "ItemLotParam_map" : "ItemLotParam", lots), (isMapLot ? "ItemLotParam_enemy" : "ItemLotParam_map", other) }
            .Select((f, i) => new BinderFile(Binder.FileFlags.Flag1, i, $"N:/GAME/data/param/{f.Name}.param", f.Param.Write())).ToList();
        if (game == ProjectType.DS1R)
        {
            yield return ("param/GameParam/GameParam.parambnd.dcx", new BND3 { Files = files, Version = "07D7R6" }.Write(DCXType.DCX_DFLT_10000_24_9));
            yield break;
        }
        var bnd = new BND4 { Files = files, Version = game switch { ProjectType.ER => "11601000", ProjectType.NR => "10201000", _ => "07D7R6" } };
        var iv = new byte[16];
        bnd.Compression = game is ProjectType.ER or ProjectType.NR ? DCXType.DCX_ZSTD : DCXType.DCX_DFLT_10000_44_9;
        yield return game switch
        {
            ProjectType.DS3 => ("Data0.bdt", SFUtil.EncryptDS3Regulation(bnd, iv)),
            ProjectType.ER => ("regulation.bin", SFUtil.EncryptERRegulation(bnd, iv)),
            ProjectType.NR => ("regulation.bin", SFUtil.EncryptNightreignRegulation(bnd, iv)),
            _ => ("param/gameparam/gameparam.parambnd.dcx", bnd.Write(DCXType.DCX_DFLT_10000_44_9))
        };
    }

    /// <summary>Objects of every kind that has more than its name, with models and ids that are found, and others.</summary>
    private static object Names(ProjectEntry project)
    {
        var game = project.Descriptor.ProjectType;
        var msb = MsbGameAdapter.For(game).Read(File.ReadAllBytes(Path.GetFullPath(Path.Join("..", "..", "tauri", "crates", "sb-msb", "tests", "fixtures", Games.First(g => g.Type == game).Map + ".msb"))));
        var map = new MapContainer(View(project), MapName);
        var universe = Blank<MapUniverse>();
        universe.Project = project;
        var entries = msb.Parts.GetEntries().Cast<IMsbEntry>().Concat(msb.Events.GetEntries()).DistinctBy(e => e.GetType())
            .Where(e => e.GetType().Name is "MapPiece" or "Object" or "Asset" or "DummyObject" or "DummyAsset" or "Enemy" or "DummyEnemy" or "Player" or "Collision" or "Treasure" or "ObjAct");
        var lot = game switch { ProjectType.DS3 => "ItemLot1", ProjectType.DS1R => "ItemLots", _ => "ItemLotID" };
        var result = new List<string>();
        foreach (var entry in entries)
        {
            var isPart = entry is IMsbPart;
            foreach (var model in isPart ? new[] { "c9990", "C9990", "AEG999_999", "m999999", "c0100", "C1000", "c0110", "nothing" } : [null])
                foreach (var id in isPart && model[0] is not ('c' or 'C') ? new[] { 100 } : [100, 200, 300, 999, -1])
                {
                    if (isPart)
                        entry.GetType().GetProperty("ModelName").SetValue(entry, model);
                    var npc = entry.GetType().GetProperty("NPCParamID") ?? entry.GetType().GetProperty("NpcParamId");
                    npc?.SetValue(entry, id);
                    if (entry.GetType().GetProperty(lot) is { } field)
                    {
                        if (field.GetValue(entry) is int[] lots)
                            lots[0] = id;
                        else
                            field.SetValue(entry, id);
                    }
                    var entity = new MsbEntity(universe, map, entry, isPart ? MsbEntityType.Part : MsbEntityType.Event);
                    GC.SuppressFinalize(entity);
                    var masks = entity.GetModelMasks() is { } shown ? string.Concat(shown) : null;
                    result.Add($"{entry.GetType().Name}|{model}|{id}|{AliasHelper.GetEntityAliasName(project, entity)}|{masks}");
                }
        }
        return result;
    }

    /// <summary>
    /// The objects that MapUniverse.LoadDS2Generators makes of the rows. It can't be called, as it also loads models. The place of
    /// each row is given by its param and index.
    /// </summary>
    private static object Rows(ProjectEntry project)
    {
        var map = new MapContainer(View(project), MapName);
        var dice = new Dice(21);
        Place(map.RootObject.WrappedObject, dice);
        Place(map.MapOffsetNode.WrappedObject, dice);
        var bank = project.Handler.ParamData.PrimaryBank;
        var made = new List<(MsbEntity Entity, string Row, string Location)>();
        void Add(object wrapped, MsbEntityType type, bool isPlaced, string row, string location = null)
        {
            var entity = new MsbEntity(null, map, wrapped, type);
            GC.SuppressFinalize(entity);
            map.Objects.Add(entity);
            (isPlaced ? map.MapOffsetNode : map.RootObject).AddChild(entity);
            made.Add((entity, row, location));
        }
        IEnumerable<(Param.Row, string)> Of(string param) => bank.Params[$"{param}_{MapName}"].Rows.Select((row, i) => (row, $"{param} {i}"));
        var generators = Of("generatorparam").ToList();
        foreach (var (row, at) in Of("generatorlocation"))
        {
            var merged = new MergedParamRow("GENERATOR_MERGED_PARAM");
            merged.AddRow("generator-loc", row);
            var index = generators.FindIndex(g => g.Item1.ID == row.ID);
            if (index >= 0)
            {
                merged.AddRow("generator", generators[index].Item1);
                Add(merged, MsbEntityType.DS2Generator, true, generators[index].Item2, at);
                generators.RemoveAt(index);
            }
            else
                Add(merged, MsbEntityType.DS2Generator, true, at);
        }
        foreach (var (row, at) in generators)
        {
            var merged = new MergedParamRow("GENERATOR_MERGED_PARAM");
            merged.AddRow("generator", row);
            Add(merged, MsbEntityType.DS2Generator, false, at);
        }
        foreach (var (param, type, isPlaced) in new[] { ("generatorregistparam", MsbEntityType.DS2GeneratorRegist, false), ("eventparam", MsbEntityType.DS2Event, false),
            ("eventlocation", MsbEntityType.DS2EventLocation, true), ("mapobjectinstanceparam", MsbEntityType.DS2ObjectInstance, false) })
            foreach (var (row, at) in Of(param))
                Add(row, type, isPlaced, at);
        return made.Select(m => new
        {
            Kind = m.Entity.Type.ToString(), m.Row, m.Location, IsPlaced = m.Entity.Parent == map.MapOffsetNode, m.Entity.Name, Where = Where(m.Entity, dice),
            // Generators have some of both rows
            Values = new[] { "PositionX", "positionx", "GeneratorRegistParam", "ID", "name", "EnemyId", "None" }.Select(name => m.Entity.GetPropertyValue(name)).Select(v => v is float f ? Bits(f) : v?.ToString()).ToArray()
        }).ToArray();
    }
}
