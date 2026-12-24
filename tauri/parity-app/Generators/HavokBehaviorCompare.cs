using System.Collections;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using Havok;
using Havok.Files;
using Havok.Formats;
using Havok.Reflection;
using Smithbox.Parity;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.HavokEditor;
using StudioCore.Interface;
using Table = StudioCore.Editors.HavokEditor.HavokBehaviorNameTables.Table;

namespace Smithbox.ParityApp.HavokBehaviorCompare;

/// <summary>
/// What is wrong with the shared behavior files (HavokBehaviorFiles makes them), what they change against each other, also
/// after random edits, and what the application adds to the game's name tables.
/// </summary>
public sealed class HavokBehaviorCompare : IFixtureGenerator
{
    private static readonly (string Name, HavokProfile Profile, ProjectType Project)[] Games =
    [
        ("er", HavokProfile.ER, ProjectType.ER), ("ds3", HavokProfile.DS3, ProjectType.DS3), ("sdt", HavokProfile.SDT, ProjectType.SDT)
    ];

    /// <summary>The changed file, and the one that it is compared with.</summary>
    private static readonly (string Ours, string Theirs)[] Pairs = [("_mod", ""), ("", "_mod"), ("", ""), ("_odd", ""), ("_odd", "_odd")];

    /// <summary>What has to be as long as a list of names.</summary>
    private static readonly string[] Lists = ["m_eventInfos", "m_variableInfos", "m_variableBounds", "m_characterPropertyInfos", "m_wordVariableValues"];

    /// <summary>What a binding can lead to: fields that the game makes itself, and names like theirs.</summary>
    private static readonly string[] Runtime = ["isActive", "currentStateId", "ISACTIVE", "CurrentStateID", "m_isActive", "isActive ", "currentState", "currentStateId/x"];

    private static readonly BindingFlags Private = BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.Instance;

    public string Crate => "ed-havok";

    public void Generate(Fixtures fixtures)
    {
        LinkAssets();
        Startup.Current ??= new Startup();
        Startup.Current.SetProgramLanguage = true;
        Startup.Current.Program_Language = "English";
        LOC.Setup();
        LOC.Load();
        foreach (var (game, profile, projectType) in Games)
        {
            var project = Project(projectType);
            Behavior Read(string variant) => new(project, profile, File.ReadAllBytes(Path.Join(fixtures.Directory, "behavior", $"{game}{variant}.hkx")));
            fixtures.Json($"behavior_compare/{game}.json", new
            {
                Files = new[] { "", "_mod", "_odd" }.ToDictionary(variant => game + variant, variant => new { Problems = Read(variant).Problems(), Names = Read(variant).Names() }),
                Changes = Pairs.Select(pair => new { Ours = game + pair.Ours, Theirs = game + pair.Theirs, Changes = Read(pair.Ours).Against(Read(pair.Theirs)) }).ToList(),
                Edits = Enumerable.Range(0, 5).Select(seed =>
                {
                    var variant = seed % 3 == 2 ? "_odd" : "_mod";
                    var ours = Read(variant);
                    var edits = ours.Edit(new Random(seed * 31 + game[0]), 12);
                    if (seed == 0) edits.AddRange(ours.UseOtherCopies());
                    return new { File = game + variant, Edits = edits, Changes = ours.Against(Read(variant)), Problems = ours.Problems() };
                }).ToList(),
                Lengths = Lists.SelectMany(list => new[] { false, true }.Select(all => Lengths(Read, list, all))).ToList(),
                Bindings = Runtime.Select(path => Binding(Read, path)).ToList(),
                Nameless = Nameless(Read("_mod"), Read("_mod"), game[0]),
                Enums = Enums(profile, Read("").Classes)
            });
        }
        fixtures.Json("behavior_compare/values.json", new { Floats = Floats(), Others = Others() });
        fixtures.Json("behavior_compare/name_tables.json", NameTables().ToList());
    }

    /// <summary>The problems that come when the last element of a list goes, or all of them.</summary>
    private static List<string> Lengths(Func<string, Behavior> read, string list, bool all)
    {
        var file = read("");
        file.Shorten(list, all);
        return file.Problems().Except(read("").Problems()).ToList();
    }

    /// <summary>The problems that come when the first binding of a file leads to a path.</summary>
    private static List<string> Binding(Func<string, Behavior> read, string path)
    {
        var file = read("");
        file.Bind(path);
        return file.Problems().Except(read("").Problems()).ToList();
    }

    /// <summary>Without names of their own, all objects are parts of one, down to the depth where the application stops.</summary>
    private static object Nameless(Behavior ours, Behavior theirs, int seed)
    {
        ours.TakeNames();
        theirs.TakeNames();
        var edits = ours.Edit(new Random(seed), 45);
        return new { Edits = edits, Changes = ours.Against(theirs) };
    }

    private static void LinkAssets()
    {
        var root = typeof(HavokBehaviorCompare).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var assets = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data", "Assets"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside)) Directory.CreateSymbolicLink(beside, assets);
    }

    private static ProjectEntry Project(ProjectType type)
    {
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = type } };
        project.Handler = (ProjectEditorHandler)RuntimeHelpers.GetUninitializedObject(typeof(ProjectEditorHandler));
        project.Handler.CommonData = new CommonData(project);
        if (!project.Handler.CommonData.SetupHavokMeta().Result) throw new InvalidOperationException();
        return project;
    }

    /// <summary>A behavior file, whose objects have the numbers that they are found in.</summary>
    private sealed class Behavior
    {
        private readonly ProjectEntry _project;
        private readonly object _root;
        private readonly HavokTypeRegistry _registry;
        private readonly Func<Type, FieldInfo[]> _saved;

        public Behavior(ProjectEntry project, HavokProfile profile, byte[] data)
        {
            _project = project;
            _root = HavokFile.Read(data, profile).Root;
            var cache = new HavokPropertyCache { ProfileSource = () => profile };
            _registry = HavokFile.ClassSetFor(profile).Registry;
            // The classes have fields that no file has
            _saved = type =>
            {
                var saved = _registry.GetType(type) is { } t ? t.Fields.Where(f => !f.NonSerializable).Select(f => "m_" + f.Name).ToHashSet() : [];
                return cache.GetCachedHavokFields(type).Where(f => saved.Contains(f.Name)).ToArray();
            };
        }

        public Assembly Classes => _root.GetType().Assembly;

        private HavokBehaviorSymbols Symbols() => HavokBehaviorSymbols.Build(_root, _saved);

        private List<object> Objects() => HavokTreeSearch.FindAll<object>(_root, _saved).Where(o => o?.GetType() is { IsClass: true, Name: not "hkPropertyBag" } type &&
            type.Namespace?.StartsWith("Havok.hk", StringComparison.Ordinal) == true).ToList();

        private Dictionary<object, int> Numbers()
        {
            var numbers = new Dictionary<object, int>(ReferenceEqualityComparer.Instance);
            foreach (var o in Objects()) numbers.Add(o, numbers.Count);
            return numbers;
        }

        public List<string> Problems()
        {
            var numbers = Numbers();
            return HavokBehaviorValidator.Run(_project, Symbols()).Select(p => $"{numbers[p.Target]}|{p.Message}").ToList();
        }

        public Dictionary<Table, List<string>> Names()
        {
            var names = new Dictionary<Table, List<string>>();
            HavokBehaviorNameTables.CollectNames(Symbols(), names);
            return names;
        }

        /// <summary>The changes with their fields, and the colours of the objects, events and variables that have one.</summary>
        public List<string> Against(Behavior other)
        {
            var (symbols, numbers, vanilla) = (Symbols(), Numbers(), other.Symbols());
            var diff = HavokBehaviorDiff.Build(_project, symbols, vanilla, _saved);
            var lines = new List<string>();
            foreach (var change in diff.Changes)
            {
                lines.Add($"{change.Kind}|{change.Status}|{change.TypeName}|{change.Name}|{(change.Live == null ? "-" : numbers[change.Live])}");
                lines.AddRange(change.Fields.Select(f =>
                {
                    var target = "-";
                    if (f.Revertable) target = $"{numbers[f.Owner]}.{f.Field.Name}:{f.Index}={HavokBehaviorDiff.GetRevertValue(symbols, f) switch { null => "null", Enum e => e.ToString("D"), var value => value }}";
                    return $" {f.Path}|{f.OldText}|{f.NewText}|{target}";
                }));
            }
            var index = (HavokBehaviorChangeIndex)RuntimeHelpers.GetUninitializedObject(typeof(HavokBehaviorChangeIndex));
            typeof(HavokBehaviorChangeIndex).GetField("VanillaSymbols", Private).SetValue(index, vanilla);
            typeof(HavokBehaviorChangeIndex).GetProperty("Diff").SetValue(index, diff);
            typeof(HavokBehaviorChangeIndex).GetMethod("BuildStatuses", Private).Invoke(index, [symbols]);
            string Statuses(string kind, IEnumerable<VanillaStatus> statuses) => $"{kind} {string.Join(" ", statuses.Select((s, i) => (s, i)).Where(p => p.s is not (VanillaStatus.None or VanillaStatus.Unchanged)).Select(p => $"{p.i}{p.s.ToString()[0]}"))}";
            lines.Add(Statuses("Objects", numbers.Keys.Select(index.ObjectStatus)));
            lines.Add(Statuses("Events", Enumerable.Range(0, symbols.EventNames.Count).Select(index.EventStatus)));
            lines.Add(Statuses("Variables", Enumerable.Range(0, symbols.VariableNames.Count).Select(index.VariableStatus)));
            return lines;
        }

        /// <summary>Changes values, references and lists anywhere. Each edit is given as `number.field:index=value`, or with - for an element that goes.</summary>
        public List<string> Edit(Random random, int count)
        {
            var (objects, numbers) = (Objects(), Numbers());
            var edits = new List<string>();
            var removed = new HashSet<object>(ReferenceEqualityComparer.Instance);
            while (edits.Count < count)
            {
                var number = random.Next(objects.Count);
                var owner = objects[number];
                var fields = _saved(owner.GetType());
                if (fields.Length == 0) continue;
                var field = fields[random.Next(fields.Length)];
                if (field.GetValue(owner) is IList { IsReadOnly: false } list and not Array)
                {
                    // One edit for a list, so that an index means the same before and after
                    if (list.Count == 0 || !removed.Add(list)) continue;
                    var index = random.Next(list.Count);
                    if (random.Next(2) == 0)
                    {
                        list.RemoveAt(index);
                        edits.Add($"{number}.{field.Name}:{index}-");
                    }
                    else if (IsPointer(field) == list[index] is not (null or string or ValueType) && Value(random, field.FieldType.GetGenericArguments()[0], list[index], objects, numbers) is { } changed)
                    {
                        list[index] = changed.Value;
                        edits.Add($"{number}.{field.Name}:{index}={changed.Text}");
                    }
                }
                else if ((!field.FieldType.IsClass || field.FieldType == typeof(string) || IsPointer(field)) && Value(random, field.FieldType, field.GetValue(owner), objects, numbers) is { } changed)
                {
                    field.SetValue(owner, changed.Value);
                    edits.Add($"{number}.{field.Name}:-1={changed.Text}");
                }
            }
            return edits;
        }

        /// <summary>Gives each use of an event whose name is there several times the number of the next one with that name.</summary>
        public List<string> UseOtherCopies()
        {
            var names = Symbols().EventNames.Cast<string>().ToList();
            var edits = new List<string>();
            foreach (var (o, number) in Numbers())
            {
                foreach (var field in _saved(o.GetType()).Where(f => f.Name is "m_eventId" or "m_id" && f.FieldType == typeof(int)))
                {
                    if ((int)field.GetValue(o) is not (>= 0 and var id) || id >= names.Count) continue;
                    var copies = Enumerable.Range(0, names.Count).Where(i => names[i] == names[id]).ToList();
                    if (copies.Count == 1) continue;
                    var next = copies[(copies.IndexOf(id) + 1) % copies.Count];
                    field.SetValue(o, next);
                    edits.Add($"{number}.{field.Name}:-1={next}");
                }
            }
            return edits;
        }

        public void Shorten(string name, bool all)
        {
            foreach (var list in Objects().Select(o => HavokBehaviorSymbols.GetValue(o, name)).OfType<IList>().Where(list => list.Count > 0))
            {
                if (all) list.Clear();
                else list.RemoveAt(list.Count - 1);
            }
        }

        public void Bind(string path)
        {
            var binding = Objects().First(o => HavokBehaviorSymbols.GetValue(o, "m_memberPath") is string);
            binding.GetType().GetField("m_memberPath").SetValue(binding, path);
        }

        /// <summary>Only the first state machine keeps its name.</summary>
        public void TakeNames()
        {
            foreach (var o in Objects().Where(o => HavokBehaviorSymbols.GetValue(o, "m_name") is string and not "Root_SM")) o.GetType().GetField("m_name").SetValue(o, null);
        }

        private bool IsPointer(FieldInfo field)
        {
            var member = _registry.GetType(field.DeclaringType).Fields.First(f => "m_" + f.Name == field.Name).Type;
            return (member.Kind == HavokType.TypeKind.Array ? member.SubType : member).Kind == HavokType.TypeKind.Pointer;
        }

        private (object Value, string Text)? Value(Random random, Type type, object old, List<object> objects, Dictionary<object, int> numbers)
        {
            if (type == typeof(string)) return random.Next(5) == 0 ? (null, "null") : $"New {random.Next(4)}" is var text ? (text, $"\"{text}") : null;
            if (type == typeof(bool)) return (!(bool)old, old is true ? "0" : "1");
            if (type == typeof(float)) return random.Next(9) switch { 0 => (float.NaN, "NaN"), 1 => (-0f, "-0"), _ => (float)(random.Next(-9999, 9999) / 1000.0) is var f ? (f, f.ToString("R")) : null };
            if (type.IsEnum || type == typeof(int) || type == typeof(short) || type == typeof(sbyte) || type == typeof(byte) || type == typeof(ushort) || type == typeof(uint))
            {
                // An enum can be stored without a sign
                var signed = type == typeof(int) || type == typeof(short) || type == typeof(sbyte);
                var number = random.Next(signed ? -1 : 0, random.Next(3) == 0 ? 120 : 14);
                return (type.IsEnum ? Enum.ToObject(type, number) : Convert.ChangeType(number, type), number.ToString());
            }
            if (!type.IsClass || old == null) return null;
            if (random.Next(3) == 0) return (null, "null");
            var others = objects.Where(o => o.GetType() == old.GetType()).ToList();
            var other = others[random.Next(others.Count)];
            return (other, $"#{numbers[other]}");
        }
    }

    private static string Text(object value) => (string)typeof(HavokBehaviorDiff).GetMethod("Text", Private).Invoke(null, [value]);

    /// <summary>The texts of the values of each enum that a class of a behavior has, by one field that has it.</summary>
    private static List<string> Enums(HavokProfile profile, Assembly classes)
    {
        var seen = new HashSet<(Type, string)>();
        var registry = HavokFile.ClassSetFor(profile).Registry;
        var lines = new List<string>();
        var types = classes.GetTypes().Select(t => (Type: registry.GetType(t), Class: t));
        foreach (var type in types.Where(t => t.Type != null && (t.Type.Name.StartsWith("hkb") || t.Type.Name.StartsWith("Custom"))).OrderBy(t => t.Type.Identity, StringComparer.Ordinal))
        {
            foreach (var member in type.Type.Fields.Where(f => !f.NonSerializable))
            {
                var field = type.Class.GetField("m_" + member.Name)?.FieldType;
                // A number in C# whose type in the file is an enum has no name either
                if (field == null || !(field.IsEnum || field.IsPrimitive && member.Type.TemplateParameters.Any(p => p.Name is "ENUM" or "BITS")) || !seen.Add((field, field.IsEnum ? "" : member.Type.Identity))) continue;
                object Value(long v) => field.IsEnum ? Enum.ToObject(field, v) : Convert.ChangeType(v, field);
                var values = field.IsEnum ? Enum.GetValues(field).Cast<object>().Select(v => Convert.ToInt64(v)).Distinct().ToList() : [1, 2, 4];
                var others = values.Concat([0, 3, 77, -1, values.Where(v => v > 0).Aggregate(0L, (a, b) => a | b)]).Distinct().Where(v => Fits(field, v));
                lines.Add($"{type.Type.Identity}.{member.Name}|{string.Join(";", others.Select(v => $"{v}={Text(Value(v))}"))}");
            }
        }
        return lines;
    }

    private static bool Fits(Type type, long value)
    {
        try { return Convert.ChangeType(value, type.IsEnum ? Enum.GetUnderlyingType(type) : type) != null; }
        catch (OverflowException) { return false; }
    }

    private static List<string> Floats()
    {
        var random = new Random(5);
        var values = new List<float>
        {
            0, -0f, 1, -1, 0.5f, 1.5f, 0.000005f, 0.0000049f, 0.000015f, -0.000001f, 0.1f, 0.3f, 1e-10f, 1e10f, 123456789, 1234567.5f, 12345.678f, 99999.995f, 9999999, 0.99999f, 0.999995f, 0.9999999f,
            16777217, 0.12345675f, 1.0000005f, 2.5e-5f, 3.5e-5f, float.MaxValue, float.MinValue, float.Epsilon, float.NaN, float.PositiveInfinity, float.NegativeInfinity, 0.033333335f, 100, 1000000, 10000000
        };
        for (var i = 0; i < 200; i++) values.Add((float)((random.NextDouble() * 2 - 1) * Math.Pow(10, random.Next(-7, 12))));
        for (var i = 0; i < 150; i++) values.Add(random.Next(0, 2000000) / 65536f / (1 << random.Next(8)));
        return values.Select(v => $"{BitConverter.SingleToUInt32Bits(v)}={Text(v)}").ToList();
    }

    private static List<string> Others() =>
    [
        Text(new System.Numerics.Vector4(1, -2.5f, 0.1f, float.NaN)), Text(new System.Numerics.Vector4(1e10f, 1e-7f, 123456.78f, -0f)), Text(new System.Numerics.Quaternion(0, 0.70710677f, -0f, 1)),
        Text(new System.Numerics.Matrix4x4(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 0.5f)), Text(true), Text(false), Text("a \"b\""), Text(0.1), Text(1e20), Text(null), Text((byte)200), Text((sbyte)-3)
    ];

    private static IEnumerable<object> NameTables()
    {
        var comment = new byte[] { (byte)'#', 0x83, 0x43, 0x83, 0x78, 0x83, 0x93, 0x83, 0x67, 0x96, 0xBC };
        var usual = "\nNum  = 3\n1    = \"W_Idle\"\n2    = \"W_Move\"\n3    = \"名前\"\n";
        string[] names = ["W_Idle", "W_New", "", "名前", "新しい", "W_New", "w_idle", "Quote\"d", "W_Move", "Spaced name "];
        List<byte[]> tables =
        [
            Join(comment, usual), Join(comment, usual.Replace("\n", "\r\n")), Join(comment, usual.TrimEnd('\n')), Join(comment, usual.Replace("\n", "\r\n").TrimEnd()),
            Join(comment, "\nNum = 3\r\n1 = \"A\"\n"), Join([], "1 = \"A\"\n2 = \"B\"\nNum = 2\n"), Join([], "1 = \"A\"\nNum = 2\n2 = \"B\"\n# end\n"), Join([], "1 = \"A\"\nNum = 2"),
            Join(comment, "\n"), [], Join([], "Num = 0"), Join([], "Num = 0\n"), Join([], "Num=7\nNum=9\n8=\"W_New\"\n"), Join([], "num = 3\n1 = \"A\"\n"), Join([], "Num = -3\n"),
            Join([], "Num = 5\n-1 = \"Low\"\n 12\t=\t\"High\"  \n3 = \"Mid\" x\n4 = Mid\n5 \"Mid\"\n"), Join([], "Num = 5\n1 = \"a\"b\"\n2 = \"\"\n3 = \"\n4 = \"x\" \"\n"),
            Join([], "Num = 12abc\n1 = \"A\"\n"), Join([], "Num = 99999\n12345 = \"A\"\n\n\n"), Join([], "Num = 2\r1 = \"A\"\r\n2 = \"B\"\r\r\n"), [.. Join([], "Num = 1\n1"), 0xA0, .. Join([], "= \"W_Idle\""), 0xA0, 0x85, .. Join([], "\n")],
            [.. Join([], "Num = 1\n1 = \"bad "), 0xFF, 0xC3, .. Join([], "\"\n")], Join([], "Num = 99999999999\n"), Join([], "Num = 1\n99999999999 = \"A\"\n"), Join([], "Num = 1\n99999999999 = \"A\n"), Join([], "\f\vNum = 1\n\f1 = \"W_Idle\"\v\n"),
        ];
        string[][] wanted = [names, ["W_Idle"], []];
        foreach (var (raw, i) in tables.Select((t, i) => (t, i)))
        {
            foreach (var list in i == 0 ? wanted : wanted[..1])
            {
                List<string> missing = [];
                byte[] result = null;
                var failed = false;
                try { result = HavokBehaviorNameTableText.Append(raw, list, out missing); }
                catch (OverflowException) { failed = true; }
                yield return new { Table = Convert.ToHexString(raw), Names = list, Result = result == null ? null : Convert.ToHexString(result), Added = result == null ? [] : missing, Failed = failed };
            }
        }
    }

    private static byte[] Join(byte[] start, string text) => [.. start, .. Encoding.UTF8.GetBytes(text)];
}
