using System.Collections;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.RegularExpressions;
using Havok;
using Havok.Files;
using Havok.Formats;
using Havok.Formats.Packfile;
using Havok.Formats.Tagfile;
using Havok.Reflection;
using Smithbox.Parity;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.HavokEditor;

namespace Smithbox.ParityApp.HavokDocCheck;

/// <summary>
/// The names of the Havok classes and the order that the application goes through their fields in, and what it finds in files
/// made here: trees, searches, comparisons, descriptions and edits.
/// </summary>
public sealed class HavokDocCheck : IFixtureGenerator
{
    /// <summary>One for each registry: DS2S uses DS3's and DB uses ER's.</summary>
    private static readonly (string Name, HavokProfile Profile)[] Profiles =
    [
        ("des", HavokProfile.DES), ("des_51", HavokProfile.DES_51), ("ds1", HavokProfile.DS1), ("ds2", HavokProfile.DS2),
        ("ds3", HavokProfile.DS3), ("bb", HavokProfile.BB), ("ds1r", HavokProfile.DS1R), ("sdt", HavokProfile.SDT),
        ("er", HavokProfile.ER), ("nr", HavokProfile.NR), ("db_nt", HavokProfile.DB_NT), ("ac6", HavokProfile.AC6)
    ];

    public string Crate => "ed-havok";

    public void Generate(Fixtures fixtures)
    {

        Out.Directory = Environment.GetEnvironmentVariable("CHECK_OUT");
        WriteChains();
        Probe.Run();
        if (Environment.GetEnvironmentVariable("CHECK_PROBE") != null) { Probe2.Run(); return; }
        var from = int.Parse(Environment.GetEnvironmentVariable("CHECK_FROM") ?? "0");
        var count = int.Parse(Environment.GetEnvironmentVariable("CHECK_COUNT") ?? "4");
        for (var seed = from; seed < from + count; seed++)
        foreach (var (name, profile) in Profiles.Where(p => Environment.GetEnvironmentVariable("CHECK_GAMES") is not { } games || games.Split(',').Contains(p.Name)))
        {
            try { new Files(name, profile, seed).Write(); }
            catch (Exception e) { Console.WriteLine($"{name} {seed}: {e.GetType().Name} {e.Message.Split('\n')[0]} {e.StackTrace.Split('\n')[0]}"); }
        }
    }

    /// <summary>
    /// The table that the crate includes, and for each class a hash of its name and of its fields in both orders.
    /// </summary>
    private static void WriteClasses(Fixtures fixtures)
    {
        var names = new SortedDictionary<string, string>(StringComparer.Ordinal);
        var namespaces = new SortedSet<string>(StringComparer.Ordinal);
        var hashes = new Dictionary<string, string>();
        foreach (var (name, profile) in Profiles)
        {
            var cache = new HavokPropertyCache { ProfileSource = () => profile };
            var text = new StringBuilder();
            foreach (var type in HavokFile.ClassSetFor(profile).Registry.Types.Where(t => t.Kind == HavokType.TypeKind.Record)
                         .DistinctBy(t => t.Identity))
            {
                if (type.Type is not { } clr) continue;
                var space = clr.Namespace.Split('.').Skip(2).ToArray();
                // Of the one class that has two names, that of the older SDK
                var fullName = names.GetValueOrDefault(type.Identity);
                if (fullName == null || clr.Namespace.Contains("hk2018"))
                    fullName = clr.FullName.Split('[')[0].Split('.', 3)[2];
                names[type.Identity] = fullName;
                if (space.Length > 0 && !type.Identity.Contains('<')) namespaces.Add(string.Join("::", space));

                // C# also shows fields that this game never saves, when another game with the same classes does
                var saved = type.Fields.Where(f => !f.NonSerializable).Select(f => "m_" + f.Name).ToHashSet();
                var shown = cache.GetCachedHavokFields(clr).Where(f => saved.Contains(f.Name)).ToList();
                var declared = clr.GetFields(BindingFlags.Instance | BindingFlags.Public).Where(shown.Contains);
                text.Append(Hash($"{type.Identity}|{fullName}|{Names(shown)}|{Names(declared)}"));
            }

            hashes.Add(name, text.ToString());
        }

        fixtures.Json("doc_model/classes.json", hashes);

        var table = new StringBuilder();
        foreach (var space in namespaces) table.Append(space).Append('\n');
        foreach (var (identity, name) in names)
            if (Usual(identity) != name) table.Append(identity).Append('\t').Append(name).Append('\n');
        File.WriteAllText(Path.GetFullPath(Path.Join(fixtures.Directory, "..", "..", "src", "doc_model", "class_names.txt")), table.ToString());

        string Usual(string identity)
        {
            var parts = identity.Split("::");
            var count = Enumerable.Range(0, parts.Length).Reverse().FirstOrDefault(n => namespaces.Contains(string.Join("::", parts.Take(n))));
            return string.Concat(parts.Select((part, i) => i == 0 ? part : (i <= count ? "." : "+") + part));
        }

        static string Names(IEnumerable<FieldInfo> fields) => string.Join(",", fields.Select(f => f.Name));
    }

    /// <summary>A hash of the description of each class that has one, for each registry.</summary>
    private static void WriteDescriptions(Fixtures fixtures)
    {
        var root = typeof(HavokDocCheck).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var assets = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data", "Assets"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside)) Directory.CreateSymbolicLink(beside, assets);

        var hashes = new Dictionary<string, string>();
        foreach (var (name, profile) in Profiles)
        {
            var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = Enum.Parse<ProjectType>(name.Split('_')[0] == "db" ? "DB_NT" : name.Split('_')[0], true) } };
            project.Handler = (ProjectEditorHandler)RuntimeHelpers.GetUninitializedObject(typeof(ProjectEditorHandler));
            project.Handler.CommonData = new CommonData(project);
            if (!project.Handler.CommonData.SetupHavokMeta().Result) throw new InvalidOperationException();

            var text = new StringBuilder();
            foreach (var type in HavokFile.ClassSetFor(profile).Registry.Types.Where(t => t.Kind == HavokType.TypeKind.Record && t.Type != null).DistinctBy(t => t.Identity))
            {
                if (HavokMetaHelper.GetMeta(project, type.Type) is not { } meta) continue;
                var fields = meta.Fields.Select(f => string.Join("|", f.Field, f.Name, f.Description, f.ParamRef, f.ClipGeneratorFlags, f.AnimationInternalID, f.AnimationName,
                    f.AnimationID, HavokMetaHelper.IsRawData(meta, f.Field), HavokMetaHelper.GetIndexRole(meta, f.Field), HavokMetaHelper.IsFieldInProject(meta, f.Field, project)));
                text.Append(Hash($"{type.Identity}|{meta.Type}|{meta.NameField}|{meta.SupportVariableBindings}\n{string.Join("\n", fields)}"));
            }

            hashes.Add(name, text.ToString());
        }

        fixtures.Json("doc_model/descriptions.json", hashes);
    }

    private static void WriteChains()
    {
        var all = new Dictionary<string, Dictionary<string, string>>();
        var fields = new Dictionary<string, Dictionary<string, string>>();
        foreach (var (name, profile) in Profiles)
        {
            var chains = new Dictionary<string, string>();
            var types = new Dictionary<string, string>();
            foreach (var type in HavokFile.ClassSetFor(profile).Registry.Types.Where(t => t.Kind == HavokType.TypeKind.Record).DistinctBy(t => t.Identity))
            {
                if (type.Type is not { } clr) { chains[type.Identity] = null; continue; }
                var chain = new List<string>();
                for (var t = clr; t != null && t != typeof(object); t = t.BaseType) chain.Add(t.Name);
                chains[type.Identity] = string.Join(",", chain);
                types[type.Identity] = string.Join(",", type.Fields.Where(f => !f.NonSerializable).Select(f => clr.GetField("m_" + f.Name)).Where(f => f != null).Select(f => f.Name + "=" + f.FieldType));
            }
            all[name] = chains;
            fields[name] = types;
        }
        Out.Json("chains.json", all);
        Out.Json("fields.json", fields);
    }

    /// <summary>FNV-1a, 32 bits, in 8 digits.</summary>
    private static string Hash(string text)
    {
        return Hash(Encoding.UTF8.GetBytes(text));
    }

    /// <summary>
    /// Files of a game with random objects, and what the application finds in them. Objects are called by the number that they have
    /// when the application goes through the file, which includes those that are stored in others.
    /// </summary>
    private sealed class Files(string game, HavokProfile profile, int seed)
    {
        private readonly string name = game + "_" + seed;
        private bool IsPackfile => profile.DefaultContainer == HavokContainer.Packfile;
        private bool Broad => seed % 2 == 1;
        private readonly HavokPropertyCache _cache = new() { ProfileSource = () => profile };
        private readonly IHavokClassSet _set = HavokFile.ClassSetFor(profile);
        private readonly Random _random = new(seed * 100 + 7);
        private readonly List<HavokType> _types = [];

        private int _objectsLeft = int.Parse(Environment.GetEnvironmentVariable("CHECK_OBJECTS") ?? "120");

        /// <summary>Pointers to set once all that is nearer to the root is made.</summary>
        private readonly Queue<Action> _later = new();
        private readonly List<object> _made = [];

        public void Write()
        {
            foreach (var type in _set.Registry.Types.Where(t => t.Kind == HavokType.TypeKind.Record && (IsPackfile || t.Hash != null)).DistinctBy(t => t.Identity))
            {
                if (!IsPackfile && !CanBeWritten(type)) continue;
                if (type.Type == null || type.Type.IsAbstract || _set.Registry.GetType(type.Type) != type) continue;
                if (!Regex.IsMatch(type.Identity, Broad && !IsPackfile ? "^(hkb|Custom|hka[^i]|hkp|hknp|hkx|hkReferencedObject$|fsnp)" : Broad ? "^(hkb|Custom|hka|hkai|hkp|hknp|hkx|hkc|hkReferencedObject$|fsnp)" : "^(hkb|Custom|hkaSkeleton|hkaAnimationC|hkReferencedObject$)") || type.Identity.Contains('<')) continue;
                _types.Add(type);
            }

            var vanilla = WriteFile(MakeRoot());
            Out.Bytes($"{name}_vanilla.hkx", vanilla);

            // The project's file is the game's with some changes
            var ours = HavokFile.Read(vanilla, profile);
            _made.Clear();
            _made.AddRange(Walk(ours.Root).Where(o => _types.Any(t => t.Type == o.GetType())));
            for (var i = 0; i < 15; i++) Edit(ours, 1, true);
            var bytes = HavokFile.Write(ours);
            Out.Bytes($"{name}.hkx", bytes);

            Out.Json($"{name}.json", new
            {
                Tree = Tree(HavokFile.Read(bytes, profile)),
                Outline = Outline(HavokFile.Read(bytes, profile)),
                Compared = Compare(HavokFile.Read(bytes, profile), HavokFile.Read(vanilla, profile)),
                Edits = Enumerable.Range(0, 12).Select(n =>
                {
                    var document = HavokFile.Read(bytes, profile);
                    var steps = Edit(document, 1 + n * 2);
                    var edited = HavokFile.Write(document);
                    if (Environment.GetEnvironmentVariable("CHECK_EDITED") != null) Out.Bytes($"{name}_edit{n}.hkx", edited);
                    return new { Steps = steps, Hash = Hash(edited) };
                }).ToList()
            });
        }

        /// <summary>The writer needs a hash for what lists hold.</summary>
        private static bool CanBeWritten(HavokType type) => type.Fields.All(f => f.Type.Kind switch
        {
            HavokType.TypeKind.Record => CanBeWritten(f.Type),
            HavokType.TypeKind.Array when f.Type.SubType is { Kind: HavokType.TypeKind.Pointer or HavokType.TypeKind.Record } item =>
                item.Hash != null && (item.Kind == HavokType.TypeKind.Pointer || CanBeWritten(item)),
            _ => true
        });

        private byte[] WriteFile(object root) => IsPackfile
            ? new HavokPackfileSerializer(_set).Write(root)
            : new HavokTagfileSerializer(_set, HavokFile.DialectFor(profile.Sdk)).Write(root);

        private FieldInfo[] Saved(Type type)
        {
            var saved = _set.Registry.GetType(type) is { } t ? t.Fields.Where(f => !f.NonSerializable).Select(f => "m_" + f.Name).ToHashSet() : [];
            return _cache.GetCachedHavokFields(type).Where(f => saved.Contains(f.Name)).ToArray();
        }

        private List<object> Walk(object root) => HavokTreeSearch.FindAll<object>(root, Saved).Where(IsHavok).ToList();

        private static bool IsHavok(object value) => value?.GetType() is { IsClass: true, Name: not "hkPropertyBag" } type &&
            type.Namespace?.StartsWith("Havok.hk", StringComparison.Ordinal) == true;

        // ---- random objects

        private object MakeRoot()
        {
            var type = _set.Registry.GetType("hkRootLevelContainer");
            object root;
            if (IsPackfile && profile.Sdk != HavokSdk.Hk2014)
            {
                var dir = typeof(HavokDocCheck).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
                root = HavokFile.Read(File.ReadAllBytes(Path.Join(dir, "..", "crates", "sb-havok", "tests", "fixtures", "packfile", game + ".hkx")), profile).Root;
            }
            else root = New(type);
            var list = (IList)root.GetType().GetField("m_namedVariants").GetValue(root);
            list.Clear();
            var variantField = list.GetType().GetGenericArguments()[0].GetField("m_variant");
            var inObject = variantField.FieldType.Name == "hkVariant";
            var candidates = _types.Where(t => inObject || variantField.FieldType.IsAssignableFrom(t.Type)).ToList();
            string[] targets = !Broad ? ["hkbBehaviorGraph", "hkbStateMachine", "hkaAnimationContainer", "hkbClipGenerator", "hkbCharacterStringData"]
                : [];
            targets = [.. targets, .. Enumerable.Range(0, candidates.Count == 0 ? 0 : 10).Select(_ => candidates[_random.Next(candidates.Count)].Identity)];
            foreach (var target in targets)
            {
                if (_types.All(t => t.Identity != target)) continue;
                var variant = Activator.CreateInstance(list.GetType().GetGenericArguments()[0]);
                variant.GetType().GetField("m_name").SetValue(variant, _random.Next(3) == 0 ? "" : target + " data");
                variant.GetType().GetField("m_className").SetValue(variant, target);
                var made = New(_types.First(t => t.Identity == target));
                if (inObject)
                {
                    var holder = Activator.CreateInstance(variantField.FieldType);
                    variantField.FieldType.GetField("m_object").SetValue(holder, made);
                    made = holder;
                }
                variantField.SetValue(variant, made);
                list.Add(variant);
            }

            while (_later.TryDequeue(out var set)) set();
            return root;
        }

        private object New(HavokType type)
        {
            var made = _set.Instantiate(type).Object;
            if (_types.Contains(type)) _made.Add(made);
            Fill(made, type);
            return made;
        }

        private void Fill(object made, HavokType type)
        {
            foreach (var member in type.Fields.Where(f => !f.NonSerializable))
            {
                var field = made.GetType().GetField("m_" + member.Name);
                if (field == null) continue;
                if (member.Type.Kind == HavokType.TypeKind.Pointer)
                    _later.Enqueue(() => field.SetValue(made, Pointer(member.Type.SubType, field.FieldType, made)));
                else if (Make(member.Type, field.FieldType, made, out var value))
                    field.SetValue(made, value);
            }
        }

        private object Pointer(HavokType target, Type type, object owner)
        {
            var known = _made.Where(o => type.IsInstanceOfType(o) && !IsCircle(owner, o)).ToList();
            var kind = _random.Next(10);
            if (kind == 0 || target is not { Kind: HavokType.TypeKind.Record }) return null;
            if (kind < 4) return known.Count == 0 ? null : known[_random.Next(known.Count)];
            var types = _types.Where(t => type.IsAssignableFrom(t.Type)).ToList();
            if (_objectsLeft == 0 || types.Count == 0) return null;
            _objectsLeft--;
            return New(types[_random.Next(types.Count)]);
        }

        /// <summary>The reader of tagfiles makes a reference null when it goes back to an object that is still being read. Rust keeps it.</summary>
        private bool IsCircle(object owner, object target) =>
            !IsPackfile && HavokTreeSearch.FindAll<object>(target).Any(o => ReferenceEquals(o, owner));

        /// <returns>False to leave the value as it is</returns>
        private bool Make(HavokType type, Type clr, object owner, out object value)
        {
            value = null;
            switch (type.Kind)
            {
                case HavokType.TypeKind.Bool:
                    value = _random.Next(2) == 0;
                    return clr == typeof(bool);
                case HavokType.TypeKind.Int:
                    value = Integer(clr, _random.Next(100));
                    return value != null;
                case HavokType.TypeKind.Float:
                    value = _random.Next(-50, 50) * 0.25f;
                    return clr == typeof(float);
                case HavokType.TypeKind.String:
                    value = _random.Next(6) == 0 ? null : $"Text {_random.Next(1000)}";
                    return clr == typeof(string);
                case HavokType.TypeKind.Record:
                    if (type.Identity.Contains('<') || _set.Registry.GetType(clr) == null) return false;
                    value = _set.Instantiate(type).Object;
                    Fill(value, type);
                    return true;
                case HavokType.TypeKind.Array when clr == typeof(Vector4):
                    value = new Vector4(_random.Next(9), _random.Next(9), _random.Next(9), _random.Next(9));
                    return true;
                case HavokType.TypeKind.Array when clr.IsGenericType && clr.GetGenericTypeDefinition() == typeof(List<>):
                    var element = clr.GetGenericArguments()[0];
                    var list = (IList)Activator.CreateInstance(clr);
                    value = list;
                    for (var i = _random.Next(5) + (_made.Count < 50 ? 1 : 0); i > 0; i--)
                    {
                        if (type.SubType.Kind == HavokType.TypeKind.Pointer)
                        {
                            list.Add(null);
                            var index = list.Count - 1;
                            _later.Enqueue(() => list[index] = Pointer(type.SubType.SubType, element, owner));
                        }
                        else if (Make(type.SubType, element, owner, out var item)) list.Add(item);
                    }

                    return true;
                default:
                    return false;
            }
        }

        private static object Integer(Type clr, int value)
        {
            if (clr.IsEnum) return Enum.ToObject(clr, value);
            return clr.IsPrimitive && clr != typeof(bool) ? Convert.ChangeType(value, clr) : null;
        }

        // ---- what the application finds

        private object Tree(HavokDocument document)
        {
            var objects = Walk(document.Root);
            var numbers = Numbers(objects);
            string List(IEnumerable<object> found) => string.Join(",", found.Select(o => numbers[o]));
            return new
            {
                // Each object with those that it leads to
                Objects = objects.Select(o => $"{o.GetType().Name}:{List(Below(o))}").ToList(),
                Declared = List(HavokTreeSearch.FindAll<object>(document.Root, type => type.GetFields(BindingFlags.Instance | BindingFlags.Public)
                    .Where(Saved(type).Contains).ToArray()).Where(IsHavok)),
                Found = new[] { "hkbGenerator", "hkbNode", "hkbStateMachine", "StateInfo", "TransitionInfo", "hkbEventProperty", "hkReferencedObject", "NamedVariant", "None" }
                    .ToDictionary(c => c, c => List(HavokTreeSearch.FindAllOfClass(document.Root, c, Saved)))
            };
        }

        private static Dictionary<object, int> Numbers(List<object> objects) =>
            objects.Select((o, i) => (o, i)).ToDictionary(p => p.o, p => p.i, ReferenceEqualityComparer.Instance as IEqualityComparer<object>);

        private IEnumerable<object> Below(object of) => Saved(of.GetType()).Select(f => f.GetValue(of)).SelectMany(Items).Where(IsHavok);

        private static IEnumerable<object> Items(object value) => value is IList list ? list.Cast<object>().SelectMany(Items) : [value];

        private object Outline(HavokDocument document)
        {
            var numbers = Numbers(Walk(document.Root));
            var outline = HavokFileOutline.Build(document.Root, Saved);
            return numbers.Where(p => outline.Contains(p.Key)).OrderBy(p => p.Value).Select(p =>
                $"{p.Value} {outline.GetLabel(p.Key)}: {string.Join(",", outline.GetChildren(p.Key).Select(c => numbers[c]))}").ToList();
        }

        /// <summary>For each object its status, then those of its fields, and behind a list those of its elements.</summary>
        private List<string> Compare(HavokDocument ours, HavokDocument vanilla)
        {
            var wrapper = new HavokFileWrapper(name) { Document = ours };
            var binder = new FileDictionaryEntry();
            var compare = new HavokFieldCompare(null);
            var state = Activator.CreateInstance(typeof(HavokFieldCompare).GetNestedType("FileState", BindingFlags.NonPublic));
            state.GetType().GetField("Vanilla").SetValue(state, vanilla);
            state.GetType().GetField("Loaded").SetValue(state, true);
            ((IDictionary)typeof(HavokFieldCompare).GetField("States", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(compare)).Add(wrapper, state);

            // What it finds for objects in a circle depends on what it was asked before
            char Status(Func<VanillaStatus> ask)
            {
                compare.Invalidate();
                return ask().ToString()[0];
            }

            return Walk(ours.Root).Select(o =>
            {
                var text = new StringBuilder().Append(Status(() => compare.ObjectStatus(wrapper, binder, false, Saved, o))).Append(' ');
                foreach (var field in Saved(o.GetType()))
                {
                    text.Append(Status(() => compare.FieldStatus(wrapper, binder, false, Saved, o, field)));
                    if (field.GetValue(o) is not IList list) continue;
                    text.Append('[');
                    for (var i = 0; i < list.Count; i++) text.Append(Status(() => compare.FieldStatus(wrapper, binder, false, Saved, o, field, i)));
                    text.Append(']');
                }

                return text.ToString();
            }).ToList();
        }

        // ---- edits

        /// <summary>Makes a number of random edits, then does them in one step as the application does.</summary>
        private List<object[]> Edit(HavokDocument document, int count, bool canBeRead = false)
        {
            var objects = Walk(document.Root);
            var numbers = Numbers(objects);
            var known = document.Objects.Where(o => numbers.ContainsKey(o) && _types.Any(t => t.Type == o.GetType())).ToList();
            var wrapper = new HavokFileWrapper(name) { Document = document };
            var counts = new Dictionary<(object, FieldInfo), int>();
            var actions = new List<EditorAction>();
            var steps = new List<object[]>();
            // Few objects, so that several edits are of the same lists
            var chosen = Enumerable.Range(0, 1 + count / 3).Select(_ => objects[_random.Next(objects.Count)]).ToList();
            chosen.AddRange(chosen.SelectMany(o => Below(o).Where(numbers.ContainsKey)).Take(count).ToList());

            for (var attempt = 0; steps.Count < count && attempt < 5000; attempt++)
            {
                var target = _random.Next(20) == 0 ? objects[_random.Next(objects.Count)] : chosen[_random.Next(chosen.Count)];
                var members = _set.Registry.GetType(target.GetType()).Fields.Where(f => !f.NonSerializable).ToList();
                if (_random.Next(5) < 3) members = members.Where(f => f.Type.Name == "hkArray").ToList();
                if (members.Count == 0) continue;
                var member = members[_random.Next(members.Count)];
                var field = target.GetType().GetField("m_" + member.Name);
                if (field == null || !ReferenceEquals(PropFinderUtil.FindFieldObject(field, target), target)) continue;
                var at = numbers[target];
                var allowed = canBeRead ? known.Where(o => !IsCircle(target, o)).ToList() : known;

                if (field.GetValue(target) is IList list && field.FieldType.IsGenericType)
                {
                    var element = field.FieldType.GetGenericArguments()[0];
                    var length = counts.GetValueOrDefault((target, field), list.Count);
                    if (length > 0 && _random.Next(3) == 0)
                    {
                        var index = _random.Next(length);
                        actions.Add(new HavokRemoveListEntry(wrapper, field, target, index));
                        steps.Add(["remove", at, field.Name, index]);
                        counts[(target, field)] = length - 1;
                    }
                    else if (Choose(member.Type.SubType, element, allowed, numbers, out var value, out var text))
                    {
                        var index = _random.Next(length + 1);
                        if (index < Math.Min(length, list.Count) && _random.Next(4) == 0)
                        {
                            actions.Add(new HavokChangeField(wrapper, field, target, value, index));
                            steps.Add(["item", at, field.Name, index, text]);
                            continue;
                        }

                        actions.Add(new HavokAddListEntry(wrapper, field, target, value, index));
                        steps.Add(["insert", at, field.Name, index, text]);
                        counts[(target, field)] = length + 1;
                    }
                }
                else if (field.GetValue(target) is not IList && Choose(member.Type, field.FieldType, allowed, numbers, out var value, out var text))
                {
                    actions.Add(new HavokChangeField(wrapper, field, target, value));
                    steps.Add(["set", at, field.Name, text]);
                }
            }

            new HavokCompoundAction(wrapper, actions).Execute();
            return steps;
        }

        /// <summary>A new value, and how the fixture has it.</summary>
        private bool Choose(HavokType type, Type clr, List<object> known, Dictionary<object, int> numbers, out object value, out object text)
        {
            value = null;
            text = null;
            switch (type.Kind)
            {
                case HavokType.TypeKind.Pointer:
                    var targets = known.Where(clr.IsInstanceOfType).ToList();
                    var types = _types.Where(t => clr.IsAssignableFrom(t.Type)).ToList();
                    if (_random.Next(5) == 0) text = "null";
                    else if (targets.Count > 0 && _random.Next(2) == 0)
                    {
                        value = targets[_random.Next(targets.Count)];
                        text = new { Ref = numbers[value] };
                    }
                    else if (types.Count > 0)
                    {
                        var chosen = types[_random.Next(types.Count)];
                        value = _set.Instantiate(chosen).Object;
                        text = new { New = chosen.Identity };
                    }

                    return text != null;
                case HavokType.TypeKind.Record:
                    if (type.Identity.Contains('<') || _set.Registry.GetType(clr) == null) return false;
                    value = _set.Instantiate(type).Object;
                    text = new { Record = type.Identity };
                    return true;
                case HavokType.TypeKind.Array:
                    if (clr != typeof(Vector4)) return false;
                    value = new Vector4(_random.Next(9), _random.Next(9), _random.Next(9), _random.Next(9));
                    text = new { Vector = ((Vector4)value).X + "," + ((Vector4)value).Y + "," + ((Vector4)value).Z + "," + ((Vector4)value).W };
                    return true;
                default:
                    var number = _random.Next(100);
                    if (type.Kind == HavokType.TypeKind.Int && (value = Integer(clr, number)) != null) text = new { Int = number };
                    else if (Make(type, clr, null, out value))
                        text = value switch { bool b => new { Bool = b }, float f => new { Float = f }, string s => new { String = s }, null => new { String = (string)null }, _ => null };
                    return text != null;
            }
        }
    }

    private static string Hash(byte[] data)
    {
        var hash = 2166136261;
        foreach (var b in data) hash = (hash ^ b) * 16777619;
        return hash.ToString("x8");
    }
}

internal static class Out
{
    public static string Directory;
    private static readonly System.Text.Json.JsonSerializerOptions Options = new()
    {
        WriteIndented = false, IncludeFields = true, Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        NumberHandling = System.Text.Json.Serialization.JsonNumberHandling.AllowNamedFloatingPointLiterals
    };
    public static void Bytes(string name, byte[] data) => File.WriteAllBytes(Path.Join(Directory, name), data);
    public static void Json(string name, object value) => File.WriteAllText(Path.Join(Directory, name), System.Text.Json.JsonSerializer.Serialize(value, Options));
}

internal static class Probe
{
    public static void Run()
    {
        var nan = float.NaN;
        Console.WriteLine($"float nan {Equals((object)nan, (object)nan)} zero {Equals((object)0f, (object)-0f)}");
        var other = BitConverter.Int32BitsToSingle(0x7fc00001);
        Console.WriteLine($"float other nan {Equals((object)nan, (object)other)}");
        Console.WriteLine($"v4 nan {Equals((object)new Vector4(nan, 1, 2, 3), (object)new Vector4(nan, 1, 2, 3))} zero {Equals((object)new Vector4(0f), (object)new Vector4(-0f))}");
        Console.WriteLine($"quat nan {Equals((object)new Quaternion(nan, 1, 2, 3), (object)new Quaternion(nan, 1, 2, 3))} zero {Equals((object)new Quaternion(0, 0, 0, 0), (object)new Quaternion(-0f, 0, 0, 0))}");
        var m = Matrix4x4.Identity; m.M12 = nan; var m2 = m;
        Console.WriteLine($"m4 nan {Equals((object)m, (object)m2)}");
        var z = Matrix4x4.Identity; z.M12 = -0f;
        Console.WriteLine($"m4 zero {Equals((object)z, (object)Matrix4x4.Identity)}");
        var a = (Havok.Matrix3x3)m; var b = (Havok.Matrix3x3)m2;
        Console.WriteLine($"m3 nan {Equals((object)a, (object)b)}");
        Console.WriteLine($"m3 zero {Equals((object)(Havok.Matrix3x3)z, (object)(Havok.Matrix3x3)Matrix4x4.Identity)}");
    }
}

internal static class Probe2
{
    private static FieldInfo F(object o, string n) => o.GetType().GetField(n);
    private static HavokDocument Doc(IHavokObject r) => new(r, HavokProfile.ER, HavokFile.Read(File.ReadAllBytes("/home/user/wt-doc-check-behaviour/tauri/crates/ed-havok/tests/fixtures/doc_model/er.hkx"), HavokProfile.ER).Source);

    public static void Run()
    {
        // A: two views (each with its own ActionManager), one document
        var root = new Havok.hk2018.hkRootLevelContainer();
        foreach (var n in new[] { "N0", "N1", "N2" }) root.m_namedVariants.Add(new() { m_name = n });
        string Names() => string.Join(",", root.m_namedVariants.Select(v => v.m_name));
        var (view0, view1) = (new ActionManager(), new ActionManager());
        view0.ExecuteAction(new HavokChangeField(null, F(root.m_namedVariants[1], "m_name"), root.m_namedVariants[1], "X"));
        view1.ExecuteAction(new HavokRemoveListEntry(null, F(root, "m_namedVariants"), root, 0));
        Console.WriteLine($"A before undo {Names()}");
        view0.UndoAction();
        Console.WriteLine($"A after undo  {Names()}");
        view0.RedoAction();
        Console.WriteLine($"A after redo  {Names()}");

        // F: lists of lists of records, a file against its own copy
        Havok.hk2018.hkRootLevelContainer Make()
        {
            var t = new Havok.hk2018.hclStateTransition { m_name = "T" };
            t.m_simClothTransitionConstraints.Add(new() { new Havok.hk2018.hkHandle<uint> { m_value = 1 } });
            var r = new Havok.hk2018.hkRootLevelContainer();
            r.m_namedVariants.Add(new() { m_name = "a", m_className = "hclStateTransition", m_variant = t });
            return r;
        }
        var (a, b) = (Make(), Make());
        var cache = new HavokPropertyCache { ProfileSource = () => HavokProfile.ER };
        var wrapper = new HavokFileWrapper("er") { Document = Doc(a) };
        var state = Activator.CreateInstance(typeof(HavokFieldCompare).GetNestedType("FileState", BindingFlags.NonPublic));
        state.GetType().GetField("Vanilla").SetValue(state, Doc(b));
        state.GetType().GetField("Loaded").SetValue(state, true);
        var compare = new HavokFieldCompare(null);
        ((IDictionary)typeof(HavokFieldCompare).GetField("States", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(compare)).Add(wrapper, state);
        Func<Type, FieldInfo[]> fields = t => t.GetFields();
        var tr = a.m_namedVariants[0].m_variant;
        var binder = new FileDictionaryEntry();
        Console.WriteLine($"F root {compare.ObjectStatus(wrapper, binder, false, fields, a)} transition {compare.ObjectStatus(wrapper, binder, false, fields, tr)} field {compare.FieldStatus(wrapper, binder, false, fields, tr, F(tr, "m_simClothTransitionConstraints"))}");
        Directory.CreateDirectory(Out.Directory);
        foreach (var (n, r) in new[] { ("probe_a.hkx", a) })
            try { File.WriteAllBytes(Path.Combine(Out.Directory, n), HavokFile.Write(Doc(r))); } catch (Exception e) { Console.WriteLine(e.Message); }

        // I: the parents of an object, in the order of HavokBehaviorSymbols
        var clip = new Havok.hk2018.hkbClipGenerator { m_name = "Clip" };
        var inner = new Havok.hk2018.hkbStateMachine { m_name = "Inner" };
        inner.m_states.Add(new() { m_name = "InnerState", m_generator = clip });
        var selector = new Havok.hk2018.CustomManualSelectorGenerator { m_name = "Selector" };
        selector.m_generators.Add(clip);
        selector.m_generators.Add(inner);
        var graph = new Havok.hk2018.hkbBehaviorGraph { m_name = "Graph", m_rootGenerator = selector, m_data = new() { m_stringData = new() } };
        var all = new Havok.hk2018.hkRootLevelContainer();
        all.m_namedVariants.Add(new() { m_name = "g", m_className = "hkbBehaviorGraph", m_variant = graph });
        var symbols = HavokBehaviorSymbols.Build(all, cache.GetCachedHavokFields);
        string Name(object o) => (string)F(o, "m_name")?.GetValue(o) ?? o.GetType().Name;
        Console.WriteLine($"I parents of Clip: {string.Join(", ", symbols.GetParents(clip).Select(Name))}");
        Console.WriteLine($"I objects: {string.Join(", ", symbols.Objects.Select(Name))}");
        File.WriteAllBytes(Path.Combine(Out.Directory, "parents.hkx"), HavokFile.Write(Doc(all)));

        // H: null in the alias file
        foreach (var text in new[] { "{\"Path\":\"p\",\"Aliases\":[{\"ID\":\"1\",\"Name\":null},{\"ID\":\"2\",\"Name\":\"b\"}]}", "{\"Path\":null,\"Aliases\":[]}" })
            try { var e = (HavokAliasFileEntry)System.Text.Json.JsonSerializer.Deserialize(text, typeof(HavokAliasFileEntry), (System.Text.Json.Serialization.JsonSerializerContext)typeof(HavokAliasFileEntry).Assembly.GetType("StudioCore.Application.HavokJsonSerializerContext", false)?.GetProperty("Default").GetValue(null) ?? throw new Exception("no context")); Console.WriteLine($"H {e.Aliases.Count}"); }
            catch (Exception e) { Console.WriteLine($"H {e.GetType().Name} {e.Message}"); }
    }
}
