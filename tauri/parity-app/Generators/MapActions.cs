using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MapEditor;
using StudioCore.Editors.Viewport;
using StudioCore.Interface;
using System.Collections;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;

namespace Smithbox.Parity.MapActionsFixtures;

/// <summary>
/// What the actions of the Map Editor do with small maps of every game, and the names and references of larger ones.
/// The maps have random names, and references that mean another object, one of another list, or nothing.
///
/// An object is a text: list|class|name|field=value|... The actions run as in the application, but for what only draws:
/// it stops where there is no renderer, as it does under OpenGL. The light atlas is turned off.
/// </summary>
public sealed class MapActions : IFixtureGenerator
{
    private const BindingFlags All =
        BindingFlags.Instance | BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;

    public string Crate => "ed-map";

    private static readonly (ProjectType Game, Type Map)[] Games =
    [
        (ProjectType.DES, typeof(MSBD)), (ProjectType.DS1R, typeof(MSB1)), (ProjectType.DS2S, typeof(MSB2)),
        (ProjectType.BB, typeof(MSBB)), (ProjectType.DS3, typeof(MSB3)), (ProjectType.SDT, typeof(MSBS)),
        (ProjectType.ER, typeof(MSBE)), (ProjectType.NR, typeof(MSB_NR)), (ProjectType.AC6, typeof(MSB_AC6)),
        (ProjectType.DB_NT, typeof(MSB_DB_NT)),
    ];

    private static readonly string[] Lists = ["Part", "Region", "Event"];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(MapActions).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>()
            .First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current ??= new CFG();
        CFG.Current.MapEditor.MapEditor_LightAtlas_AutomaticAdd = false;
        CFG.Current.MapEditor.MapEditor_LightAtlas_AutomaticDelete = false;
        CFG.Current.MapEditor.MapEditor_LightAtlas_AutomaticAdjust = false;
        CFG.Current.MapEditor.MapEditor_MapContentGroup_AutoAdjustName = false;
        CFG.Current.MapEditor.Prefab_ApplyUniqueInstanceID = false;
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        LOC.Setup();
        LOC.Load();
        // Without a renderer the objects make no meshes
        var app = Uninitialized<StudioCore.Smithbox>();
        app.CurrentBackend = RenderingBackend.OpenGL;
        StudioCore.Smithbox.Instance = app;

        foreach (var (game, map) in Games)
            FindClasses(game, map);

        var temp = Directory.CreateTempSubdirectory("MapActions").FullName;
        try
        {
            Write(fixtures, "names", UniqueNames());
            Write(fixtures, "references", Games.Select((g, i) => References(g.Game, g.Map, i, temp)));
            Write(fixtures, "actions", Games.Select((g, i) => Actions(g.Game, g.Map, i, temp)));
            var games = Games.Select((g, i) => CopiesOf(g.Game, g.Map, i, temp)).ToArray();
            Write(fixtures, "copies", new { Settings = CopyCases.AllSettings, Games = games });
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    /// <summary>With a line for each object, but without other spaces, which would be a quarter of the files.</summary>
    private static void Write(Fixtures fixtures, string name, object value)
    {
        var options = new JsonSerializerOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };
        var text = JsonSerializer.Serialize(value, options).Replace("},{", "},\n{") + "\n";
        fixtures.Bytes($"actions/{name}.json", Encoding.UTF8.GetBytes(text));
    }

    /// <summary>
    /// The objects of a list: old ones by their numbers, or `3-7` for several that follow each other, and new ones by
    /// their names.
    /// </summary>
    private static string Numbered(IEnumerable<(int? Number, string Name)> objects)
    {
        var words = new List<string>();
        int? first = null, last = null;
        void Close()
        {
            if (first != null)
                words.Add(first == last ? $"{first}" : $"{first}-{last}");
            first = null;
        }
        foreach (var (number, name) in objects)
        {
            if (first == null || number != last + 1)
            {
                Close();
                first = number;
            }
            last = number;
            if (number == null)
                words.Add(name);
        }
        Close();
        return string.Join('|', words);
    }

    // ---- Names ----

    private static string RandomName(Random random)
    {
        string[] starts = ["c1000", "c1000_", "a", "a_", "m00_1_", "", "名前", "_", "x_1_", "AEG099_060_", "٣_"];
        string[] ends = ["", "0", "1", "9", "09", "99", "0000", "0001", "0009", "9998", "999999999", "9999999999",
            "123456789", "_", " {2}", "٣", "1a"];
        return starts[random.Next(starts.Length)] + ends[random.Next(ends.Length)];
    }

    /// <summary>One name after the other, each in the list of names afterwards.</summary>
    private static object UniqueNames()
    {
        var random = new Random(1);
        return new[] { 400, 400, 400, 400 }.Select((count, i) =>
        {
            var used = Enumerable.Range(0, 60).Select(_ => RandomName(random)).Distinct().ToArray();
            var isCopy = i % 2 == 1;
            var names = new HashSet<string>(used);
            var given = Enumerable.Range(0, count).Select(_ => RandomName(random)).ToArray();
            var made = given.Select(name => MsbNaming.MakeUnique(name, names, isCopy)).ToArray();
            return new
            {
                Copies = isCopy, Used = string.Join('|', used), Given = string.Join('|', given),
                Made = string.Join('|', made)
            };
        }).ToArray();
    }

    /// <summary>As one text, because a list takes a line in the file for each of its items.</summary>
    private static string Join(IEnumerable<string> lines) => string.Join("\n", lines);

    // ---- Entries ----

    /// <summary>The classes that the Create tool has, which are those that the map can save.</summary>
    private static readonly Dictionary<(Type Map, string List), Type[]> KnownClasses = [];

    private static Type[] Classes(Type map, string list) => KnownClasses[(map, list)];

    private static void FindClasses(ProjectType game, Type map)
    {
        var tool = Uninitialized<CreateAction>();
        tool.View = Uninitialized<MapEditorView>();
        tool.View.Project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } };
        (tool.PartsClasses, tool.RegionClasses, tool.EventClasses) = ([], [], []);
        tool.PopulateClassNames();
        KnownClasses[(map, "Part")] = tool.PartsClasses.Select(c => c.Item2).ToArray();
        KnownClasses[(map, "Region")] = tool.RegionClasses.Select(c => c.Item2).ToArray();
        KnownClasses[(map, "Event")] = tool.EventClasses.Select(c => c.Item2).ToArray();
    }

    private static IMsbEntry NewEntry(Type type, string name)
    {
        var entry = (IMsbEntry)Activator.CreateInstance(type, true);
        entry.Name = name;
        return entry;
    }

    private static string ListOf(object entry) => entry switch
    {
        IMsbPart => "Part", IMsbRegion => "Region", IMsbEvent => "Event", _ => throw new InvalidOperationException()
    };

    /// <summary>Entries of any class. Two of different lists can share a name.</summary>
    private static List<IMsbEntry> RandomEntries(Type map, Random random, int count)
    {
        string[] starts = ["c1_", "h_", "r ", "名"];
        var names = new HashSet<string>();
        var entries = new List<IMsbEntry>();
        while (entries.Count < count)
        {
            var list = Lists[random.Next(Lists.Length)];
            var classes = Classes(map, list);
            var name = $"{starts[random.Next(starts.Length)]}{random.Next(count):D2}";
            if (names.Add($"{list}/{name}"))
                entries.Add(NewEntry(classes[random.Next(classes.Length)], name));
        }
        return entries;
    }

    private static (PropertyInfo Property, Type Target)[] ReferenceFields(IMsbEntry entry)
        => entry.GetType().GetProperties()
            .Select(p => (p, p.GetCustomAttribute<MSBReference>()?.ReferenceType)).Where(e => e.ReferenceType != null)
            .ToArray();

    /// <summary>Fills the reference fields, mostly with the names of entries that they can mean.</summary>
    private static void AddReferences(List<IMsbEntry> entries, Random random)
    {
        string Pick(Type target)
        {
            var list = MsbNaming.GetListOfType(target);
            var fitting = entries.Where(e => list?.IsInstanceOfType(e) == true).ToArray();
            return random.Next(10) switch
            {
                0 => null, 1 => "", 2 => "missing", 3 => entries[random.Next(entries.Count)].Name,
                _ => fitting.Length == 0 ? null : fitting[random.Next(fitting.Length)].Name
            };
        }
        foreach (var entry in entries)
        {
            foreach (var (property, target) in ReferenceFields(entry))
            {
                if (property.PropertyType == typeof(string))
                    property.SetValue(entry, Pick(target));
                else if (property.GetValue(entry) is string[] names)
                    for (var i = 0; i < Math.Min(names.Length, 3); i++)
                        names[i] = Pick(target);
                else if (property.GetValue(entry) is List<string> list)
                    list.AddRange([Pick(target) ?? "", Pick(target) ?? ""]);
            }
        }
    }

    private static IEnumerable<string> Slots(IMsbEntry entry)
    {
        foreach (var (property, _) in ReferenceFields(entry))
        {
            if (property.GetValue(entry) is string text)
            {
                if (text != "")
                    yield return $"{property.Name}={text}";
            }
            else if (property.GetValue(entry) is IList list)
            {
                for (var i = 0; i < list.Count; i++)
                    if (list[i] is string item && item != "")
                        yield return $"{property.Name}[{i}]={item}";
            }
        }
    }

    private static string Text(IMsbEntry entry) => string.Join("|",
        (string[])[ListOf(entry), entry.GetType().Name, entry.Name, .. Slots(entry)]);

    private static string[] Texts(IEnumerable<IMsbEntry> entries) => entries.Select(Text).ToArray();

    private static List<IMsbEntry> Copy(IEnumerable<IMsbEntry> entries) => entries.Select(entry =>
    {
        var copy = NewEntry(entry.GetType(), entry.Name);
        foreach (var (property, _) in ReferenceFields(entry))
        {
            var (value, target) = (property.GetValue(entry), property.GetValue(copy));
            if (value is List<string> list)
                ((List<string>)target).AddRange(list);
            else if (value is string[] names)
                names.CopyTo((string[])target, 0);
            else
                property.SetValue(copy, value);
        }
        return copy;
    }).ToList();

    /// <summary>The entries that differ, by their index.</summary>
    private static string Changed(string[] before, string[] after)
        => Join(after.Select((text, i) => $"{i}|{text}").Where((_, i) => after[i] != before[i]));

    // ---- References ----

    private static object References(ProjectType game, Type type, int seed, string temp)
    {
        var random = new Random(100 + seed);
        var world = new World(game, Path.Join(temp, $"references-{game}"));
        var entries = RandomEntries(type, random, 32);
        AddReferences(entries, random);
        var map = world.Load("m10_00_00_00", type, entries);
        entries = map.Objects.Select(o => (IMsbEntry)o.WrappedObject).ToList();
        var incoming = RandomEntries(type, random, 18);
        AddReferences(incoming, random);

        string Name((ReferenceSlot Slot, Entity Target) found)
            => $"{map.Objects.IndexOf(found.Slot.Referrer)}.{found.Slot.FieldName}>{map.Objects.IndexOf(found.Target)}";
        int[] Some(int count)
            => Enumerable.Range(0, map.Objects.Count).OrderBy(_ => random.Next()).Take(count).ToArray();
        object Find(int[] of, Func<ObjectContainer, IEnumerable<Entity>, List<(ReferenceSlot, Entity)>> find)
        {
            var found = find(map, of.Select(i => map.Objects[i]));
            return new
            {
                Of = string.Join(' ', of), Found = Join(found.Select(Name)), Text = MsbReferences.Describe(found)
            };
        }

        var made = Copy(incoming);
        var renamedCount = MsbNaming.MakeUniqueWithReferences(made, map);
        var prefixed = Copy(incoming);
        MsbUtils.PrefixNamesWithRefs(prefixed, "x_");
        var before = Texts(incoming);
        return new
        {
            Game = game.ToString(),
            Map = Join(Texts(entries)),
            To = new[] { 1, 1, 5, 32 }.Select(count => Find(Some(count), MsbReferences.FindReferencesTo)),
            From = new[] { 1, 5, 32 }.Select(count => Find(Some(count), MsbReferences.FindReferencesFrom)),
            Clashes = Join(Some(12).Select(i =>
            {
                var name = entries[random.Next(entries.Count)].Name;
                var found = MsbNaming.FindClashes(map, map.Objects[i], name);
                return $"{i}|{name}|{string.Join(' ', found.Select(e => map.Objects.IndexOf(e)))}";
            })),
            Incoming = Join(before),
            Unique = new { Count = renamedCount, Changed = Changed(before, Texts(made)) },
            Prefixed = Changed(before, Texts(prefixed)),
            Renamed = Enumerable.Range(0, 4).Select(_ =>
            {
                var renamed = Copy(incoming);
                var target = random.Next(renamed.Count);
                MsbUtils.RenameWithRefs(renamed, renamed[target], "a new name");
                return new { Target = target, Changed = Changed(before, Texts(renamed)) };
            }),
            Stripped = Enumerable.Range(0, 4).Select(_ =>
            {
                var kept = Enumerable.Range(0, incoming.Count).Where(_ => random.Next(2) == 0).ToArray();
                var stripped = Copy(incoming);
                foreach (var entry in stripped)
                    MsbUtils.StripMsbReference(kept.Select(i => incoming[i]), entry);
                return new { Kept = string.Join(' ', kept), Changed = Changed(before, Texts(stripped)) };
            }),
        };
    }

    // ---- Actions ----

    /// <summary>A view with maps, as far as the actions use it.</summary>
    private sealed class World
    {
        public readonly ProjectEntry Project;
        public readonly MapEditorView View = Uninitialized<MapEditorView>();
        public readonly List<MapContainer> Maps = [];

        public World(ProjectType game, string folder)
        {
            Directory.CreateDirectory(Path.Join(folder, "project"));
            Directory.CreateDirectory(Path.Join(folder, "game"));
            Project = new ProjectEntry
            {
                Descriptor = new ProjectDescriptor
                {
                    ProjectName = "Test", ProjectType = game,
                    ProjectPath = Path.Join(folder, "project"), DataPath = Path.Join(folder, "game")
                }
            };
            Project.VFS = new ProjectVFS(Project);
            Project.VFS.Initialize();
            Project.Locator = new ProjectFileLocator(Project);
            Project.Handler = new ProjectEditorHandler(Project);
            Project.Handler.ProjectData = new ProjectData(Project);
            Project.Handler.MapData = new MapData(Project);
            Project.Handler.MapData.PrimaryBank = new MapBank("Primary", Project, Project.VFS.FS);
            View.Project = Project;
            View.Universe = new MapUniverse(View, Project);
            View.Selection = new MapSelection(View, Project);
            View.ViewportSelection = new ViewportSelection();
            Project.Handler.MapData.LightAtlasBank = Uninitialized<LightAtlasBank>();
            Project.Handler.MapData.LightAtlasBank.Project = Project;
            View.ScrambleAction = Uninitialized<ScrambleAction>();
            View.ViewportHandler = Uninitialized<MapViewportHandler>();
            View.ViewportHandler.ActiveViewport = Uninitialized<ViewportWrapper>();
        }

        public MapContainer Load(string name, Type type, IEnumerable<IMsbEntry> entries)
        {
            var msb = (IMsb)Activator.CreateInstance(type);
            foreach (var entry in entries)
            {
                if (entry is IMsbPart part)
                    msb.Parts.Add(part);
                else if (entry is IMsbRegion region)
                    msb.Regions.Add(region);
                else
                    msb.Events.Add((IMsbEvent)entry);
            }
            var map = new MapContainer(View, name);
            map.LoadMSB(msb);
            var file = new FileDictionaryEntry { Filename = name, Path = $"/map/{name}.msb" };
            var wrapper = new MapWrapper(Project, file, Project.VFS.FS) { MapContainer = map };
            Project.Handler.MapData.PrimaryBank.Maps.Add(file, wrapper);
            Maps.Add(map);
            return map;
        }

        /// <summary>The names in their order, those of the tree if theirs is another one, and all texts.</summary>
        public MapState[] State() => Maps.Select(map =>
        {
            var names = string.Join('|', map.Objects.Select(o => o.Name));
            var children = map.RootObject.Children.Where(c => c != map.MapOffsetNode);
            var tree = string.Join('|', children.Select(o => o.Name));
            return new MapState(names, tree, Texts(map.Objects.Select(o => (IMsbEntry)o.WrappedObject)));
        }).ToArray();

        /// <summary>The objects and the children of each root.</summary>
        public List<(Entity[], Entity[])> Places()
            => Maps.Select(map => (map.Objects.ToArray(), map.RootObject.Children.ToArray())).ToList();

        public void Restore(List<(Entity[] Objects, Entity[] Children)> places)
        {
            foreach (var (map, (objects, children)) in Maps.Zip(places))
            {
                map.Objects.Clear();
                map.Objects.AddRange(objects);
                foreach (var child in children)
                    map.RootObject.RemoveChild(child);
                foreach (var child in children)
                    map.RootObject.AddChild(child);
            }
        }

        public string[] Selected() => View.ViewportSelection.GetSelection().Cast<MsbEntity>()
            .Select(e => $"{e.MapID}|{e.Name}").Order(StringComparer.Ordinal).ToArray();
    }

    private sealed record MapState(string Objects, string Tree, string[] Texts);

    private static T Uninitialized<T>() where T : class
    {
        var value = (T)RuntimeHelpers.GetUninitializedObject(typeof(T));
        GC.SuppressFinalize(value);
        return value;
    }

    /// <summary>Two or three of a few classes of each list, with names that only these have.</summary>
    private static List<IMsbEntry> SomeOfEach(Type map, Random random, int count, string prefix)
    {
        string[] parts = ["MapPiece", "Enemy", "Object", "Asset", "Collision"];
        var classes = Classes(map, "Part").Where(t => parts.Contains(t.Name)).ToList();
        classes.AddRange(Classes(map, "Region").Take(2));
        // Those that refer to others
        classes.AddRange(Classes(map, "Event").OrderByDescending(t => ReferenceFields(NewEntry(t, "")).Length).Take(2));
        var entries = new List<IMsbEntry>();
        foreach (var (at, type) in classes.Index())
        {
            // p0_03, r1_00
            var start = $"{prefix}{ListOf(NewEntry(type, ""))[..1].ToLowerInvariant()}{at}";
            entries.AddRange(Enumerable.Range(0, count).Select(i => NewEntry(type, $"{start}_{i * 3:D2}")));
        }
        AddReferences(entries, random);
        foreach (var entry in entries.Where(e => e is IMsbPart))
            ((IMsbPart)entry).ModelName = $"{entry.Name[..^3]}00";
        return entries;
    }

    /// <summary>Instead of the tree, when that is in the order of the objects.</summary>
    private const string SameOrder = "as Order";

    private static readonly Type[] Numbers =
        [typeof(int), typeof(uint), typeof(short), typeof(ushort), typeof(byte), typeof(sbyte)];

    private static PropertyInfo[] NumberFields(object entry) => entry.GetType().GetProperties()
        .Where(p => p.CanWrite && p.GetSetMethod() != null && Numbers.Contains(p.PropertyType)).ToArray();

    private static object Actions(ProjectType game, Type type, int seed, string temp)
    {
        var cases = new ActionCases(game, type, new Random(200 + seed), Path.Join(temp, $"actions-{game}"));
        cases.Objects();
        cases.Order();
        cases.Names();
        cases.Classes();
        cases.Fields();
        cases.PartNames();
        return new
        {
            Game = game.ToString(), Maps = cases.Start.Select(s => Join(s.Texts)), Created = Join(cases.Create()),
            StructGroups = cases.StructGroups(), cases.Cases
        };
    }

    /// <summary>Runs actions on two small maps and writes down what each did. Every one is undone again.</summary>
    private sealed class ActionCases
    {
        public readonly List<object> Cases = [];
        public readonly MapState[] Start;

        private readonly ProjectType _game;
        private readonly Type _type;
        private readonly Random _random;
        private readonly World _world;
        private readonly MapEditorView _view;
        private readonly MapContainer _map;
        private readonly MapContainer _other;
        private readonly MsbEntity[] _objects;
        private readonly List<(Entity[], Entity[])> _places;

        /// <summary>One part, two of different classes, one of each list, and two that follow each other.</summary>
        private readonly MsbEntity[] _one, _two, _mixed, _together;

        public ActionCases(ProjectType game, Type type, Random random, string folder)
        {
            (_game, _type, _random) = (game, type, random);
            _world = new World(game, folder);
            _view = _world.View;
            _map = _world.Load("m10_00_00_00", type, SomeOfEach(type, random, 3, ""));
            _other = _world.Load("m11_00_00_00", type, SomeOfEach(type, random, 1, "b_"));
            Start = _world.State();
            _places = _world.Places();
            _objects = _map.Objects.Cast<MsbEntity>().ToArray();
            _one = [Of("Part", 1)];
            _two = [Of("Part", 1), Of("Part", 4)];
            _mixed = [Of("Event", 1), Of("Part", 1), Of("Region", 0)];
            _together = [Of("Part", 1), Of("Part", 2)];
        }

        private MsbEntity Of(string list, int index)
            => _objects.Where(o => ListOf(o.WrappedObject) == list).ElementAt(index);

        private MsbEntity[] Parts => _objects.Where(o => o.WrappedObject is IMsbPart).ToArray();

        private static string Whole(MapState state)
            => $"{state.Objects}\n{state.Tree}\n{string.Join('\n', state.Texts)}";

        private void Add(string kind, MsbEntity[] of, ViewportAction action, Dictionary<string, object> with = null)
        {
            _view.ViewportSelection.ClearSelection();
            // Something else, to see what the action does with the selection
            _view.ViewportSelection.AddSelection(_other.Objects[^1]);
            var selected = Join(_world.Selected());
            action.Execute();
            var after = _world.State();
            var found = with ?? [];
            found["Kind"] = kind;
            found["Objects"] = string.Join(' ', of.Select(o => Array.IndexOf(_objects, o)));
            found["Text"] = MapHistory.Describe(action);
            // Only what differs, so that the file stays small
            void Note(string key, string value, string old = "")
            {
                if (value != old)
                    found[key] = value;
            }
            for (var i = 0; i < after.Length; i++)
            {
                var map = i == 0 ? "" : "Other";
                var old = Start[i].Objects.Split('|');
                string Numbers(string names) => Numbered(names.Split('|')
                    .Select(name => (Array.IndexOf(old, name) is >= 0 and var at ? at : (int?)null, name)));
                if (after[i].Objects != Start[i].Objects)
                    found[$"{map}Order"] = Numbers(after[i].Objects);
                if (after[i].Tree != Start[i].Tree)
                    found[$"{map}Tree"] = after[i].Tree == after[i].Objects ? SameOrder : Numbers(after[i].Tree);
                Note($"{map}Changed", Join(after[i].Texts.Except(Start[i].Texts)));
            }
            Note("Selected", Join(_world.Selected()), selected);
            action.Undo();
            Note("SelectedAfterUndo", Join(_world.Selected()), selected);
            if (!_world.State().Select(Whole).SequenceEqual(Start.Select(Whole)))
            {
                // The places of several moved objects are found while the others are already gone
                if (!kind.StartsWith("Move", StringComparison.Ordinal))
                    throw new InvalidOperationException($"{_game}: {kind} can't be undone");
                found["IsUndoWrong"] = true;
                _world.Restore(_places);
            }
            Cases.Add(found);
        }

        public void Objects()
        {
            var entry = NewEntry(MapActions.Classes(_type, "Part")[0], "added");
            var added = new MsbEntity(_view.Universe, _map, entry, MsbEntityType.Part);
            Add("Add", [], new EntAddAction(_view, _map, [added], _map.RootObject), new() { ["Entry"] = Text(entry) });

            foreach (var of in new[] { _one, _two, _mixed })
            {
                var broken = MsbReferences.FindReferencesTo(_map, of)
                    .Where(r => !of.Contains(r.Slot.Referrer)).ToList();
                Add("Delete", of, new EntDeleteAction(_view, [.. of], true));
                if (broken.Count > 0)
                    Add("DeleteAndClear", of, new ViewportCompoundAction(
                    [
                        new ClearReferencesAction(broken.Select(b => b.Slot)), new EntDeleteAction(_view, [.. of], true)
                    ]));
                Add("Duplicate", of, new EntDuplicateAction(_view, [.. of]));
                Add("DuplicateAtEnd", of, new EntDuplicateAction(_view, [.. of], placeAtListEnd: true));
                Add("DuplicateToMap", of, new EntDuplicateAction(_view, [.. of], _other, duplicateToMap: true));
                Add("Move", of, new EntMoveAction(_view, [.. of], true));
                Add("MoveToMap", of, new EntMoveAction(_view, [.. of], true, _other));
            }
            Add("Duplicate", _together, new EntDuplicateAction(_view, [.. _together]));
        }

        /// <summary>Two objects of every class, named by the Create tool. Half of the parts have a model.</summary>
        public string[] Create()
        {
            _view.ViewportActionManager = new ViewportActionManager();
            var tool = Uninitialized<CreateAction>();
            (tool.View, tool.Project) = (_view, _world.Project);
            var add = typeof(CreateAction).GetMethod("AddNewEntity", All);
            var created = new List<string>();
            foreach (var kind in new[] { MsbEntityType.Part, MsbEntityType.Region, MsbEntityType.Event })
                foreach (var (i, type) in MapActions.Classes(_type, $"{kind}").SelectMany(t => new[] { t, t }).Index())
                {
                    var model = kind == MsbEntityType.Part && i % 4 < 2 ? $"m{i / 8}" : null;
                    Action<object> setup = model == null ? null : entry => ((IMsbPart)entry).ModelName = model;
                    var made = (MsbEntity)add.Invoke(tool, [type, kind, _map, null, setup, true, false, true]);
                    created.Add($"{kind}|{type.Name}|{model}|{made.Name}");
                }
            while (_view.ViewportActionManager.CanUndo())
                _view.ViewportActionManager.UndoAction();
            return [.. created];
        }

        public void Order()
        {
            foreach (var direction in Enum.GetValues<TreeObjectOrderMovementType>())
                foreach (var of in new[] { _one, _mixed, [Of("Part", 1), Of("Part", 2)] })
                    Add("Reorder", of, new EntReorderAction(_view, [.. of], direction),
                        new() { ["Direction"] = direction.ToString() });
        }

        public void Names()
        {
            foreach (var follow in new[] { false, true })
                foreach (var of in new[] { _one, _two, _mixed })
                {
                    var names = of.Select((_, i) => $"renamed {i}").ToList();
                    Add("Rename", of, new EntRenameAction(_view, [.. of], names, follow),
                        new() { ["Names"] = names, ["Follow"] = follow });
                }
        }

        /// <summary>Objects with a number in every field, of which some are also in the other class.</summary>
        public void Classes()
        {
            foreach (var from in new[] { "Enemy", "Object", "Asset" })
            {
                var of = Parts.Where(o => o.WrappedObject.GetType().Name == from).Take(2).ToArray();
                var to = $"Dummy{from}";
                if (of.Length == 0 || _type.GetNestedType("Part").GetNestedType(to) == null)
                    continue;
                foreach (var o in of)
                    foreach (var field in NumberFields(o.WrappedObject))
                        field.SetValue(o.WrappedObject, Convert.ChangeType(_random.Next(1, 100), field.PropertyType));
                static string[] Values(MsbEntity o) => NumberFields(o.WrappedObject)
                    .Select(p => $"{p.Name}={p.GetValue(o.WrappedObject)}").ToArray();
                static string Name(string value) => value.Split('=')[0];
                var before = of.Select(Values).ToArray();
                var action = new EntChangeTypeAction(_view, _type, [.. of], [from], [to], "Part", true);
                action.Execute();
                var after = of.Select(Values).ToArray();
                action.Undo();
                Add("ChangeClass", of, action,
                    new()
                    {
                        ["Class"] = to, ["Values"] = before.Select(Join),
                        ["NewValues"] = after.Zip(before).Select(v => Join(v.First.Except(v.Second).Concat(
                            v.Second.Select(Name).Except(v.First.Select(Name)).Select(name => name + "="))))
                    });
            }
        }

        /// <summary>The first number of a part, and its first array of groups.</summary>
        public void Fields()
        {
            var parts = Parts;
            var number = NumberFields(parts[0].WrappedObject)[0];
            object As(int value) => Convert.ChangeType(value, number.PropertyType);
            Field("Set", parts[..1], number, 77,
                new PropChangeAction(parts[0], number, parts[0].WrappedObject, As(77)));
            Field("Set", parts[..3], number, 78, new PropMultChangeAction(_view, number, [.. parts[..3]], As(78)));

            var array = parts[0].WrappedObject.GetType().GetProperties()
                .FirstOrDefault(p => p.PropertyType == typeof(uint[]));
            if (array == null)
                return;
            uint[] Groups(MsbEntity o) => (uint[])array.GetValue(o.WrappedObject);
            Field("SetItem", parts[..1], array, 79,
                new PropChangeAction(parts[0], array, 1, parts[0].WrappedObject, 79u));
            Field("SetItem", parts[..2], array, 80, new PropMultChangeAction(_view, array, [.. parts[..2]], 80u, 1));
            var items = Groups(parts[0]).Select((_, i) => (uint)i + 5).ToArray();
            Field("CopyArray", parts[1..2], array, items, new PropArrayCopyAction(items, Groups(parts[1]), parts[1]));
            var changes = parts[..2].Select(o => new DisplayGroupEditAction.Change
            {
                Target = Groups(o), OldValues = (uint[])Groups(o).Clone(), NewValues = items, Owner = o
            });
            Field("SetGroups", parts[..2], array, items, new DisplayGroupEditAction(changes.ToList()));
        }

        private void Field(string kind, MsbEntity[] of, PropertyInfo field, object value, ViewportAction action)
        {
            static string Shown(object value) => value is uint[] items ? string.Join(' ', items) : value.ToString();
            string[] Read() => of.Select(o => Shown(field.GetValue(o.WrappedObject))).ToArray();
            var before = Read();
            action.Execute();
            var after = Read();
            action.Undo();
            if (!Read().SequenceEqual(before))
                throw new InvalidOperationException($"{_game}: {field.Name} can't be undone");
            Add(kind, of, action, new() { ["Field"] = field.Name, ["Value"] = Shown(value), ["Results"] = after });
        }

        /// <summary>
        /// Groups in a struct with one more group as its condition: the condition and the groups, what all of them
        /// are set to, and both afterwards. Empty for games without.
        /// </summary>
        public string StructGroups()
        {
            var type = MapActions.Classes(_type, "Part")
                .FirstOrDefault(t => t.GetProperty("DisplayGroupStruct") != null);
            return type == null ? "" : Join(Enumerable.Range(0, 12).Select(i =>
            {
                var part = NewEntry(type, "part");
                var held = type.GetProperty("DisplayGroupStruct").GetValue(part);
                var condition = held.GetType().GetProperty("Condition");
                var groups = (uint[])held.GetType().GetProperty("DispGroups").GetValue(held);
                condition.SetValue(held, i % 4 == 0 ? -1 : _random.Next(groups.Length * 32));
                for (var bit = 0; bit < i % 3; bit++)
                    groups[_random.Next(groups.Length)] |= 1u << _random.Next(32);
                var before = $"{condition.GetValue(held)}|{string.Join(' ', groups)}";

                var all = DisplayGroupFields.StructGroups(part);
                var values = (uint[])all.Clone();
                if (i % 2 == 1)
                    Array.Clear(values);
                if (i > 4)
                    values[_random.Next(values.Length)] ^= 1u << _random.Next(32);
                new DisplayGroupEditAction([new() { Target = all, OldValues = all, NewValues = values }]).Execute();
                return $"{before}|{string.Join(' ', values)}|{condition.GetValue(held)}|{string.Join(' ', groups)}";
            }));
        }

        /// <summary>The names that parts get after their models. The first part gives up its own.</summary>
        public void PartNames()
        {
            var parts = Parts;
            var numbers = new List<string>();
            foreach (var part in parts)
                foreach (var field in new[] { "InstanceID", "TypeIndex" })
                    if (part.WrappedObject.GetType().GetProperty(field) is { CanWrite: true } property)
                    {
                        var value = field == "InstanceID" ? 9000 + numbers.Count * 2 % 5 : numbers.Count % 7;
                        property.SetValue(part.WrappedObject, Convert.ChangeType(value, property.PropertyType));
                        numbers.Add($"{Array.IndexOf(_objects, part)}|{field}|{value}");
                    }
            var tool = typeof(MassCreateTool).GetNestedType("InstanceIdTracker", All);
            var tracker = Activator.CreateInstance(tool, All, null, [_game, _map, parts[..1]], null);
            var names = MsbNaming.GetNames(_map, parts[0].WrappedObject, parts[..1]);
            var models = parts.Select(p => ((IMsbPart)p.WrappedObject).ModelName).ToArray();
            var different = models.Distinct().ToArray();
            string[] order = [.. different, .. different.Select(m => m.ToUpperInvariant()), .. different];
            var made = order.Select(model =>
            {
                object[] arguments = [model, names];
                var (name, id, type) = ((string, int?, int?))tool.GetMethod("Reserve", All).Invoke(tracker, arguments);
                return $"{name}|{id}|{type}";
            }).ToArray();
            Cases.Add(new
            {
                Kind = "Reserve", Numbers = Join(numbers), Models = Join(models), Order = Join(order), Made = Join(made)
            });
        }
    }

    // ---- Copies, places and light atlases ----

    /// <summary>
    /// What the settings of the tools do to copies: numbers of their own, patterns and places. The maps have no
    /// references, which <see cref="ActionCases"/> is for.
    /// </summary>
    private sealed class CopyCases
    {
        /// <summary>Of all games, because these are long.</summary>
        public static readonly List<string> AllSettings = [];

        public readonly List<object> Cases = [];
        public readonly object[] Maps;

        private readonly ProjectType _game;
        private readonly Type _type;
        private readonly Random _random;
        private readonly World _world;
        private readonly MapContainer _map, _other;
        private readonly MsbEntity[] _parts, _regions;
        private readonly bool _hasAtlases;

        /// <summary>All objects as they are at the start, with their numbers: first those of the first map.</summary>
        private readonly Dictionary<Entity, int> _old = [];
        private readonly Dictionary<Entity, string> _atStart = [];
        private readonly (Entity Of, Entity[] Children)[] _children;
        private readonly Entity[][] _lists;

        public CopyCases(ProjectType game, Type type, Random random, string folder)
        {
            (_game, _type, _random) = (game, type, random);
            _hasAtlases = game is ProjectType.DS2S or ProjectType.BB or ProjectType.DS3;
            _world = new World(game, folder);
            _map = _world.Load("m10_00_00_00", type, Entries(3, ""));
            _other = _world.Load("m11_00_00_00", type, Entries(1, "b_"));
            Turn(_map, new(100, -20.5f, 300), new(0, 35, 0));
            Turn(_other, new(-7, 0, 12.25f), new(0, -110, 0));
            if (_hasAtlases)
            {
                _map.LoadBTAB("m10_00_00_00_0001", Atlas(12, "p0_00", "p0_03", "p1_00", "p1_06", "p2_00", "ghost_01"));
                _map.LoadBTAB("m10_00_00_00_0000", Atlas(6, "p1_03", "p1_00", "p0_06", "p1_77"));
                _other.LoadBTAB("m11_00_00_00_0000", Atlas(5, "b_p0_00", "p1_01", "p0_01"));
            }
            foreach (var entity in _world.Maps.SelectMany(m => m.Objects))
            {
                _old[entity] = _old.Count;
                _atStart[entity] = Detail(entity.WrappedObject);
            }
            _lists = _world.Maps.Select(m => m.Objects.ToArray()).ToArray();
            _children = _world.Maps.SelectMany(m => m.LightAtlasParents.Append(m.RootObject))
                .Select(e => (e, e.Children.ToArray())).ToArray();
            var objects = _map.Objects.Cast<MsbEntity>().ToArray();
            _parts = objects.Where(o => o.WrappedObject is IMsbPart).ToArray();
            _regions = objects.Where(o => o.WrappedObject is IMsbRegion).ToArray();
            Maps = _world.Maps.Select(m => (object)new
            {
                Objects = Join(m.Objects.Where(o => o.WrappedObject is IMsbEntry)
                    .Select(o => $"{Text((IMsbEntry)o.WrappedObject)}\t{_atStart[o]}")),
                Root = Detail(m.RootObject.WrappedObject),
                Atlases = m.LightAtlasParents.Select(p => $"{p.WrappedObject}\n" + Join(p.Children.Select(e =>
                {
                    var entry = (BTAB.Entry)e.WrappedObject;
                    return $"{entry.PartName}|{entry.MaterialName}|{entry.AtlasID}";
                })))
            }).ToArray();
        }

        private static void Turn(MapContainer map, Vector3 position, Vector3 rotation)
            => (((MapTransformNode)map.RootObject.WrappedObject).Position,
                ((MapTransformNode)map.RootObject.WrappedObject).Rotation) = (position, rotation);

        private int _material;

        private BTAB Atlas(int count, params string[] parts)
        {
            var btab = new BTAB { Entries = [] };
            for (var i = 0; i < count; i++)
                btab.Entries.Add(new BTAB.Entry
                {
                    PartName = parts[_random.Next(parts.Length)], MaterialName = $"m{_material++}", AtlasID = i % 4
                });
            return btab;
        }

        private List<IMsbEntry> Entries(int count, string prefix)
        {
            string[] parts = ["MapPiece", "Object", "Asset", "Enemy"];
            var classes = MapActions.Classes(_type, "Part").Where(t => parts.Contains(t.Name))
                .OrderBy(t => Array.IndexOf(parts, t.Name)).ToList();
            classes.Add(MapActions.Classes(_type, "Region")[0]);
            classes.Add(MapActions.Classes(_type, "Event")[0]);
            var entries = new List<IMsbEntry>();
            foreach (var (at, type) in classes.Index())
                foreach (var i in Enumerable.Range(0, count))
                {
                    var list = ListOf(NewEntry(type, ""))[..1].ToLowerInvariant();
                    var entry = NewEntry(type, $"{prefix}{list}{at}_{i * 3:D2}");
                    if (type.Name == "Asset")
                        entry.Name = $"{prefix}AEG001_002_{i * 3:D4}";
                    Fill(entry, i);
                    entries.Add(entry);
                }
            return entries;
        }

        // ---- What an object holds ----

        private static readonly string[] OwnNames =
        [
            "PartNames", "UnkT54PartName", "PartName1", "PartName2", "PartName3", "PartName4", "PartName5", "PartName6"
        ];

        /// <summary>Under the first of these names that the object has.</summary>
        private static (object Owner, PropertyInfo Property)? Find(object of, params string[] paths)
        {
            foreach (var path in paths)
            {
                var (owner, steps) = (of, path.Split('.'));
                foreach (var step in steps[..^1])
                    owner = owner?.GetType().GetProperty(step)?.GetValue(owner);
                if (owner?.GetType().GetProperty(steps[^1]) is { } property)
                    return (owner, property);
            }
            return null;
        }

        private static (object Owner, PropertyInfo Property)? Groups(object of)
            => Find(of, "EntityGroupIDs", "EntityGroups", "EntityData.EntityGroupIDs");

        private void Fill(IMsbEntry entry, int index)
        {
            float Number(int range) => _random.Next(-range * 8, range * 8) / 8f;
            Vector3 Three(int range) => new(Number(range), Number(range), Number(range));
            void Set(string name, object value)
            {
                if (entry.GetType().GetProperty(name) is { CanWrite: true } property &&
                    property.PropertyType == value.GetType())
                    property.SetValue(entry, value);
            }
            Set("Position", Three(100));
            Set("Rotation", Three(170));
            if (entry is IMsbPart part)
            {
                Set("Scale", new Vector3(1.5f, 1, 0.75f));
                part.ModelName = entry.Name[..entry.Name.LastIndexOf('_')];
            }
            // The first after another one, the last of the map and one of nowhere
            var first = _game switch
            {
                ProjectType.AC6 => 100, ProjectType.ER or ProjectType.NR => 10_000_000, _ => 1_000_000
            };
            var last = _game == ProjectType.AC6 ? 9998 : first + 9998;
            MsbEntityIds.Set(entry, _random.Next(6) switch { 0 => 0, 1 => last, 2 => 5, _ => first + _random.Next(4) });
            Set("InstanceID", _random.Next(4));
            Set("TypeIndex", _random.Next(4));
            if (Groups(entry) is var (owner, property) && property.GetValue(owner) is Array groups)
                for (var i = 0; i < _random.Next(4); i++)
                    groups.SetValue(Convert.ChangeType(_random.Next(1, 99), groups.GetType().GetElementType()!), i);
            if (entry.GetType().Name == "Asset")
            {
                // Its own name, another one of its model, and one of another model
                string[] names = [entry.Name, "AEG001_002_7000", null, "aeg999_002_0000", "x AEG001_002"];
                foreach (var name in OwnNames)
                    if (entry.GetType().GetProperty(name) is { } field)
                    {
                        if (field.GetValue(entry) is string[] items)
                            for (var i = 0; i < items.Length; i++)
                                items[i] = names[(index + i) % names.Length];
                        else
                            field.SetValue(entry, names[(index + name[^1]) % names.Length]);
                    }
            }
        }

        private static string Shown(Vector3 v) => $"{v.X} {v.Y} {v.Z}";

        /// <summary>`P` is the position and so on, each in a word of its own.</summary>
        private static string Detail(object of)
        {
            var words = new List<string>();
            if (of is BTAB.Entry atlas)
                return $"A={atlas.PartName}";
            foreach (var name in new[] { "Position", "Rotation", "Scale" })
                if (of.GetType().GetProperty(name)?.GetValue(of) is Vector3 vector)
                    words.Add($"{name[0]}={Shown(vector)}");
            if (MsbEntityIds.TryGet(of, out var id))
                words.Add($"E={id}");
            if (of is IMsbPart part)
            {
                words.Add($"M={part.ModelName}");
                if (Find(of, "InstanceID", "TypeIndex") is var (_, number) && number.GetValue(of) is int instance)
                    words.Add($"I={instance}");
            }
            if (Groups(of) is var (owner, property) && property.GetValue(owner) is Array groups)
                words.Add($"G={string.Join(' ', groups.Cast<object>())}");
            var own = OwnNames.Select(of.GetType().GetProperty).Where(p => p != null).Select(p => p.GetValue(of));
            var names = own.SelectMany(v => v is string[] items ? items : new[] { v as string ?? "" }).ToArray();
            if (of.GetType().Name == "Asset" && names.Length > 0)
                words.Add($"N={string.Join('/', names)}");
            return string.Join('|', words);
        }

        /// <summary>The words that differ.</summary>
        private static string Differing(string before, string after)
            => string.Join('|', after.Split('|').Except(before.Split('|')));

        // ---- What an action did ----

        private string Shown(IEnumerable<Entity> entities) => Numbered(entities.Select(entity =>
            _old.TryGetValue(entity, out var number) ? (number, null) : ((int?)null,
                entity.WrappedObject is BTAB.Entry e ? $"{e.PartName}:{e.MaterialName}" : entity.Name)));

        private string[] Orders() => _world.Maps.Select(m => Shown(m.Objects)).ToArray();

        private string[] Trees() => _world.Maps.SelectMany(m => m.LightAtlasParents.Append(m.RootObject))
            .Select(e => Shown(e.Children.Where(c => _world.Maps.All(m => m.MapOffsetNode != c)))).ToArray();

        private string Whole() => Join([
            .. Orders(), .. Trees(),
            .. _world.Maps.SelectMany(m => m.Objects).Select(o => $"{o.Name} {Detail(o.WrappedObject)}")
        ]);

        /// <summary>Settings by the names that both have, as `name=value`. The rest is as at first.</summary>
        private static void Use(string settings)
        {
            var fresh = new MapEditorSettings { MapEditor_MapContentGroup_AutoAdjustName = false };
            foreach (var field in typeof(MapEditorSettings).GetFields(BindingFlags.Instance | BindingFlags.Public))
                field.SetValue(CFG.Current.MapEditor, field.GetValue(fresh));
            foreach (var setting in settings.Split(' ', StringSplitOptions.RemoveEmptyEntries))
            {
                var (name, value) = (setting.Split('=')[0], setting.Split('=')[1]);
                var field = typeof(MapEditorSettings).GetField(name) ?? throw new InvalidOperationException(name);
                field.SetValue(CFG.Current.MapEditor, Convert.ChangeType(value, field.FieldType));
            }
        }

        /// <param name="make">Gives the action. One that a tool runs itself gives null.</param>
        /// <param name="copies">The copies with their originals, when it makes some.</param>
        private void Add(string kind, MsbEntity[] of, string settings, Func<ViewportAction> make,
            Func<ViewportAction, IEnumerable<(Entity Source, Entity Clone)>> copies = null, object with = null)
        {
            Use(settings);
            var before = Whole();
            var manager = _world.View.ViewportActionManager = new ViewportActionManager();
            _world.View.ViewportSelection.ClearSelection();
            var action = make();
            // With the names from before
            var text = action == null ? null : MapHistory.Describe(action);
            if (action != null)
                manager.ExecuteAction(action);
            else
                action = manager.PeekUndoAction();
            var made = copies?.Invoke(action).ToArray() ?? of.Select(o => ((Entity)o, (Entity)o)).ToArray();
            var renamed = _old.Keys.Where(o => o.WrappedObject is BTAB.Entry
                && Detail(o.WrappedObject) != _atStart[o] && _world.Maps.Any(m => m.Objects.Contains(o)));
            if (!AllSettings.Contains(settings))
                AllSettings.Add(settings);
            var found = new Dictionary<string, object>
            {
                ["Kind"] = kind, ["Objects"] = string.Join(' ', of.Select(o => _old[o])),
                ["Settings"] = AllSettings.IndexOf(settings), ["Text"] = text ?? MapHistory.Describe(action)
            };
            if (with != null)
                found["With"] = with;
            void Note(string key, string value, string old)
            {
                if (value != old)
                    found[key] = value;
            }
            Note("Order", Join(Orders()), Join(_lists.Select(Shown)));
            if (Join(Trees()) != Join(Orders()))
                Note("Tree", Join(Trees()), Join(_children.Select(c => Shown(c.Children.Where(_old.ContainsKey)))));
            else if (found.ContainsKey("Order"))
                found["Tree"] = SameOrder;
            Note("Changed", Join(made.Select(m => Differing(
                m.Item1 is { } source && _atStart.TryGetValue(source, out var old) ? old : "",
                Detail(m.Item2.WrappedObject)))), "");
            Note("Renamed", string.Join(' ', renamed.Select(o => $"{_old[o]}:{Detail(o.WrappedObject)[2..]}")), "");
            manager.UndoAction();
            if (Whole() != before)
            {
                // These are known to come back wrong
                if (kind is not ("MoveToMap" or "SetNameAndModel"))
                    throw new InvalidOperationException($"{_game}: {kind} can't be undone\n{before}\n\n{Whole()}");
                foreach (var (map, list) in _world.Maps.Zip(_lists))
                {
                    map.Objects.Clear();
                    map.Objects.AddRange(list);
                }
                foreach (var (entity, children) in _children)
                {
                    foreach (var child in children)
                        child.Parent?.RemoveChild(child);
                    foreach (var child in children)
                        entity.AddChild(child);
                }
                foreach (var (entity, detail) in _atStart.Where(e => e.Key.WrappedObject is BTAB.Entry))
                    ((BTAB.Entry)entity.WrappedObject).PartName = detail[2..];
                if (Whole() != before)
                    throw new InvalidOperationException($"{_game}: {kind} can't be restored\n{before}\n\n{Whole()}");
            }
            Cases.Add(found);
        }

        private T Tool<T>() where T : class
        {
            var tool = Uninitialized<T>();
            typeof(T).GetField("View")!.SetValue(tool, _world.View);
            return tool;
        }

        private static IEnumerable<(Entity, Entity)> Pairs(ViewportAction action)
        {
            static IEnumerable<Entity> Private(object of, string field)
                => (IEnumerable<Entity>)of.GetType().GetField(field, All)!.GetValue(of);
            return action switch
            {
                EntDuplicateAction duplicate
                    => duplicate.CreatedPairs.Select(p => ((Entity)p.Source, (Entity)p.Clone)),
                ViewportCompoundAction compound => Pairs(compound.Children.First()),
                EntReplicateAction replicate => Private(replicate, "CloneSources").Zip(Private(replicate, "Clones")),
                _ => throw new InvalidOperationException()
            };
        }

        /// <summary>Another object or asset with a neighbour, a map piece, an enemy and a region.</summary>
        private MsbEntity[] Some => [_parts[4], _parts[0], _regions[1], _parts[^1], _parts[3]];

        public void Copies()
        {
            void Duplicate(MsbEntity[] of, string settings) => Add("Duplicate", of, settings, () =>
            {
                foreach (var o in of)
                    _world.View.ViewportSelection.AddSelection(o);
                Tool<DuplicateAction>().ApplyDuplicate();
                return null;
            }, Pairs);
            const string ids = "Toolbar_Duplicate_Increment_Entity_ID=true Toolbar_Duplicate_Increment_PartNames=true";
            Duplicate(Some, ids);
            Duplicate(Some, "Toolbar_Duplicate_Clear_Entity_ID=true Toolbar_Duplicate_Increment_InstanceID=false " +
                "Toolbar_Duplicate_Place_at_List_End=true");
            // Only the parts of some games have their groups where the C# looks for them
            if (_game is ProjectType.DS3 or ProjectType.SDT or ProjectType.ER or ProjectType.AC6)
                Duplicate(_parts[..4], "Toolbar_Duplicate_Clear_Entity_Group_IDs=true");
            foreach (var settings in new[] { ids, "MapEditor_Keep_World_Position_Across_Maps=false" })
                Add("DuplicateToMap", Some, settings, () =>
                {
                    Tool<DuplicateToMapAction>().DuplicateToMap([.. Some], _other, null);
                    return null;
                }, Pairs);
        }

        /// <summary>Every pattern in one game after the other, and all in two.</summary>
        public void Replicas(int seed)
        {
            string[] patterns =
            [
                "Line=true Line_Clone_Amount=3 Line_Position_Offset=7 Line_Position_Offset_Axis_Z=true",
                "Line=true Line_Clone_Amount=2 Line_Position_Offset_Axis_X=false Line_Position_Offset_Axis_Y=true " +
                    "Line_Offset_Direction_Flipped=true Clear_Entity_ID=true",
                "Circle=true Circle_Size=7 Circle_Radius=3.3 Increment_Entity_ID=true Increment_PartNames=true",
                "Square=true Square_Size=3 Square_Width=5.1 Square_Depth=7.7 Increment_InstanceID=false",
                "Square=true Increment_Entity_ID=true",
            ];
            foreach (var (i, pattern) in patterns.Index())
            {
                if (_game is not (ProjectType.DS3 or ProjectType.ER) && i != seed % patterns.Length)
                    continue;
                var settings = string.Join(' ', pattern.Split(' ').Select(s
                    => s.IndexOf('=') is var at && s[..at] is "Line" or "Circle" or "Square"
                        ? $"Replicator_Mode_{s}" : $"Replicator_{s}"));
                // The C# goes around one square with all objects
                var of = pattern.StartsWith("Square", StringComparison.Ordinal) ? Some[..1] : Some[..3];
                Add("Replicate", of, $"Replicator_Mode_Group=false {settings}",
                    () => new EntReplicateAction(_world.View, [.. of]), Pairs);
            }

            // One number is as good as all when the least is also the greatest
            string Always(string what, string axes, params float[] values) => string.Join(' ', "XYZ".Select((axis, i)
                => $"Scrambler_Randomise{what}_{axis}={axes.Contains(axis)} " +
                    $"Scrambler_OffsetMin_{what}_{axis}={values[i]} Scrambler_OffsetMax_{what}_{axis}={values[i]}"));
            // An event has no rotation, which the C# needs
            foreach (var settings in new[]
                {
                    $"{Always("Position", "XZ", 1.5f, 2, -3.3f)} {Always("Rotation", "XY", 12, 77, 5)} " +
                        $"{Always("Scale", "YZ", 1.7f, 2, 3)} Replicator_Group_Clone_Amount=2",
                    $"{Always("Position", "Y", 1, 0.1f, 1)} {Always("Rotation", "", 12, 77, 5)} " +
                        $"{Always("Scale", "XY", 1.7f, 2, 3)} Scrambler_RandomiseScale_SharedScale=true"
                })
                Add("Replicate", Some, settings, () => new EntReplicateAction(_world.View, [.. Some]), Pairs);
        }

        private const string AsInTheMap = "MapEditor_Keep_World_Position_Across_Maps=false";

        public void Places()
        {
            foreach (var settings in new[] { "", AsInTheMap })
                Add("MoveToMap", Some, settings, () =>
                {
                    Tool<MoveToMapAction>().MoveToMap([.. Some], _other, null);
                    return null;
                });
            var point = new Vector3(3.5f, -70, 11.1f);
            foreach (var of in new[] { Some, Some[..1] })
                Add("MoveToPoint", of, "", () => PullToCameraAction.BuildMoveToPointAction(of, point),
                    with: Shown(point));
            foreach (var what in new[] { "Position", "Rotation", "Scale" })
            {
                // Only parts have a scale
                var of = what == "Scale" ? _parts[..2] : Some[..3];
                var value = new Vector3(1, 2.5f, -3);
                Add($"Saved{what}", of, "", () =>
                {
                    typeof(MapEditorSettings).GetField($"Saved{what}")!.SetValue(CFG.Current.MapEditor, value);
                    var apply = typeof(Entity).GetMethod($"ApplySaved{what}")!;
                    return new ViewportCompoundAction(of.Select(o => (ViewportAction)apply.Invoke(o, null)).ToList());
                }, with: Shown(value));
            }

            // As they come from a prefab. The groups of other parts aren't where the C# looks for them
            var hasGroups = _game is ProjectType.DS3 or ProjectType.SDT or ProjectType.ER or ProjectType.AC6;
            var group = hasGroups ? "Prefab_ApplySpecificEntityGroupID=true Prefab_SpecificEntityGroupID=1234" : "";
            foreach (var settings in new[] { "", $"Prefab_ApplyUniqueEntityID=true {group}" })
            {
                // Two of one model, the second with the number before that of the first, and one of another
                var entries = Entries(2, "new_").Where(e => e is IMsbPart).SkipLast(1).TakeLast(3).ToArray();
                foreach (var (i, entry) in entries[..2].Index())
                    if (Find(entry, "InstanceID", "TypeIndex") is var (_, number) && number.PropertyType == typeof(int))
                        number.SetValue(entry, 3 - i);
                Add("Add", [], settings, () => new EntAddAction(_world.View, _map,
                        entries.Select(e => new MsbEntity(_world.View.Universe, _map, e, MsbEntityType.Part)).ToList(),
                        _map.RootObject), action => ((List<MsbEntity>)action.GetType().GetField("Added", All)!
                        .GetValue(action))!.Select(e => ((Entity)null, (Entity)e)),
                    Join(entries.Select(e => $"{Text(e)}\t{Detail(e)}")));
            }
        }

        /// <summary>The entries of parts in the light atlases, with each of the settings turned off, too.</summary>
        public void Atlases()
        {
            if (!_hasAtlases)
                return;
            PropertyInfo Of(string field) => _parts[0].WrappedObject.GetType().GetProperty(field);
            PropChangeAction Set(MsbEntity of, string name, string model)
            {
                var action = new PropChangeAction(of, of.WrappedObject);
                if (name != null)
                    action.AddPropertyChange(Of("Name"), name);
                if (model != null)
                    action.AddPropertyChange(Of("ModelName"), model);
                return action;
            }
            const string automatic = "MapEditor_LightAtlas_Automatic";
            foreach (var settings in new[] { "", $"{automatic}Add=false", $"{automatic}Delete=false" })
            {
                Add("Delete", _parts[..5], settings, () => new EntDeleteAction(_world.View, [.. _parts[..5]], true));
                // Pieces get the model of the objects, one after the other
                Add("SetModel", _parts[..3], settings, () => new PropMultChangeAction(_world.View, Of("ModelName"),
                    [.. _parts[..3]], "p1"), with: "p1");
                if (settings != "")
                    Add("MoveToMap", _parts[..4], $"{AsInTheMap} {settings}",
                        () => new EntMoveAction(_world.View, [.. _parts[..4]], true, _other));
            }
            foreach (var settings in new[] { "", $"{automatic}Adjust=false" })
            {
                string[] names = ["p1_50", "renamed"];
                Add("Rename", _parts[..2], settings,
                    () => new EntRenameAction(_world.View, [.. _parts[..2]], [.. names], false),
                    with: string.Join(' ', names));
                Add("SetName", _parts[..1], settings, () => Set(_parts[0], "p1_50", null), with: "p1_50");
            }
            Add("SetNameAndModel", _parts[..1], "", () => Set(_parts[0], "p1_50", "p1"), with: "p1_50 p1");
        }
    }

    /// <summary>
    /// The entity IDs that objects get, by map: the names say the numbers that they can have. Every one that is given
    /// out is taken for the next.
    /// </summary>
    private static object[] EntityIds(ProjectType game, Type type, int seed, string temp)
    {
        var random = new Random(300 + seed);
        string[] names = ["m10_00_00_00", "m60_42_36_00", "m61_47_40_02", "m18_01_00_00"];
        return names.Select(name =>
        {
            var world = new World(game, Path.Join(temp, $"ids-{game}-{name}"));
            var part = Classes(type, "Part")[0];
            var map = world.Load(name, type, []);
            MsbEntity New(long id)
            {
                var entry = NewEntry(part, "part");
                MsbEntityIds.Set(entry, id);
                var entity = new MsbEntity(world.View.Universe, map, entry, MsbEntityType.Part);
                map.Objects.Add(entity);
                return entity;
            }
            // Where the numbers begin is what the first free one is after an ID beyond the last
            long Made(long id, UniqueIdCache cache)
            {
                var entity = New(id);
                MapEditorActionHelper.SetUniqueEntityID(world.View, entity, map, cache);
                MsbEntityIds.TryGet(entity.WrappedObject, out var made);
                return made;
            }
            var first = Made(int.MaxValue - 1, null);
            map.Objects.Clear();
            var used = new List<long> { first, first + 1, first + 3, first + 9995, first + 9998, 5, 100, 10000, 10002 };
            used.ForEach(id => New(id));
            var given = new long[] { 0, first, first + 9990, first + 9994, first + 9995, first + 9998, 5, first + 7, 1,
                first + 9999, 99, 10001, first - 1, first, 123456789 };
            var cache = new UniqueIdCache();
            return (object)new
            {
                Map = name, Used = string.Join(' ', used), Given = string.Join(' ', given),
                Made = string.Join(' ', given.Select((id, i) => Made(id, i < 7 ? null : cache)))
            };
        }).ToArray();
    }

    private static object CopiesOf(ProjectType game, Type type, int seed, string temp)
    {
        var cases = new CopyCases(game, type, new Random(400 + seed), Path.Join(temp, $"copies-{game}"));
        cases.Copies();
        cases.Replicas(seed);
        cases.Places();
        cases.Atlases();
        return new { Game = game.ToString(), cases.Maps, Ids = EntityIds(game, type, seed, temp), cases.Cases };
    }
}
