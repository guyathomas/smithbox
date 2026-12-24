using System.Collections;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.RegularExpressions;
using Havok;
using Havok.Files;
using Havok.Formats;
using Havok.Formats.Tagfile;
using Smithbox.Parity;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.HavokEditor;
using StudioCore.Interface;

namespace Smithbox.ParityApp.HavokBehaviorOpsPaste;

/// <summary>
/// Copies of generators pasted within the files of HavokBehaviorFiles, which has to run first, and from one into another. Each
/// case is one step: what the application says that a paste would add, what it answers, and a hash of the saved file.
/// </summary>
public sealed class HavokBehaviorOpsPaste : IFixtureGenerator
{
    private static readonly (string Name, string[] Files, int Cases)[] Groups =
    [
        ("er", ["er", "er_mod", "er_odd", "nr"], 240), ("ds3", ["ds3", "ds3_mod", "ds3_odd"], 150), ("sdt", ["sdt", "sdt_mod", "sdt_odd"], 150)
    ];

    private static readonly Dictionary<string, (HavokProfile Profile, ProjectEntry Project)> Games = [];

    public string Crate => "ed-havok";

    public void Generate(Fixtures fixtures)
    {
        LinkAssets();
        Startup.Current ??= new Startup();
        Startup.Current.SetProgramLanguage = true;
        Startup.Current.Program_Language = "English";
        LOC.Setup();
        LOC.Load();
        Games["er"] = (HavokProfile.ER, Project(ProjectType.ER));
        Games["nr"] = (HavokProfile.NR, Project(ProjectType.NR));
        Games["ds3"] = (HavokProfile.DS3, Project(ProjectType.DS3));
        Games["sdt"] = (HavokProfile.SDT, Project(ProjectType.SDT));
        fixtures.Bytes("behavior_ops_paste/nr.hkx", Nightreign(File.ReadAllBytes(Path.Join(fixtures.Directory, "behavior", "er.hkx"))));
        OpenFile Open(string name) => new(name, File.ReadAllBytes(Path.Join(fixtures.Directory, name == "nr" ? "behavior_ops_paste" : "behavior", $"{name}.hkx")));
        foreach (var (name, files, count) in Groups)
        {
            var random = new Random(name[0]);
            string Any() => files[random.Next(files.Length)];
            var cases = new List<string>();
            while (cases.Count < count)
            {
                var from = Open(Any());
                var isWithin = cases.Count % 3 == 0;
                var into = isWithin || random.Next(4) == 0 ? from.Name : Any();
                var made = new Case(from, into == from.Name ? from : Open(into), random);
                if ((isWithin ? made.Within() : made.Between()) is { } line) cases.Add(Line(line));
            }

            // Files of another version of Havok
            foreach (var other in Games.Keys.Where(other => !files.Contains(other)))
                cases.Add(Line(new Case(Open(other), Open(name), random).Between()));
            fixtures.Bytes($"behavior_ops_paste/{name}.jsonl", Encoding.UTF8.GetBytes(string.Concat(cases)));
        }
    }

    private static readonly JsonSerializerOptions Options = new() { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    private static string Line(object made) => JsonSerializer.Serialize(made, Options) + "\n";

    /// <summary>Nightreign has the classes of Elden Ring, with one field more. Here half of the selectors have it set.</summary>
    private static byte[] Nightreign(byte[] data)
    {
        var root = HavokBehaviorCloner.CloneAll(HavokFile.Read(data, HavokProfile.ER).Root, out _);
        foreach (var (selector, index) in HavokTreeSearch.FindAll<object>(root).Where(o => o.GetType().Name == "CustomManualSelectorGenerator").Distinct().Select((o, i) => (o, i)))
            HavokBehaviorSymbols.GetField(selector.GetType(), "m_isBasePoseAnim").SetValue(selector, index % 2 == 0);
        return new HavokTagfileSerializer(HavokFile.ClassSetFor(HavokProfile.NR), HavokFile.DialectFor(HavokSdk.Hk2018)).Write(root);
    }

    private static void LinkAssets()
    {
        var root = typeof(HavokBehaviorOpsPaste).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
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

    /// <summary>Objects are called by their number in the file, as in HavokBehaviorFiles.</summary>
    private sealed class OpenFile
    {
        private readonly HavokPropertyCache _cache;
        private readonly HashSet<string> _none = [];
        private readonly Dictionary<Type, HashSet<string>> _saved = [];
        private readonly HavokProfile _profile;

        public OpenFile(string name, byte[] data)
        {
            Name = name;
            (_profile, Project) = Games[name.Split('_')[0]];
            Document = HavokFile.Read(data, _profile);
            _cache = new HavokPropertyCache { ProfileSource = () => _profile };
            Objects = Find();
        }

        public string Name { get; }
        public ProjectEntry Project { get; }
        public HavokDocument Document { get; }
        public List<object> Objects { get; }
        public List<string> Character { get; } = ["a000_000000", "A000_003000", "a020_000000"];
        public HavokBehaviorSymbols Symbols => HavokBehaviorSymbols.Build(Document.Root, Saved);

        public HavokBehaviorContext Context => new(new HavokFileWrapper("behavior") { Document = Document }, Symbols, Project)
        {
            Character = () => new HavokCharacterAnimationList(new HavokFileWrapper("character") { Document = Document }, Character)
        };

        private FieldInfo[] Saved(Type type)
        {
            if (!_saved.TryGetValue(type, out var saved))
                _saved[type] = saved = HavokFile.ClassSetFor(_profile).Registry.GetType(type) is { } t ? t.Fields.Where(f => !f.NonSerializable).Select(f => "m_" + f.Name).ToHashSet() : _none;
            return _cache.GetCachedHavokFields(type).Where(f => saved.Contains(f.Name)).ToArray();
        }

        public List<object> Find() => HavokTreeSearch.FindAll<object>(Document.Root, Saved).Where(value => value?.GetType() is { IsClass: true, Name: not "hkPropertyBag" } type &&
            type.Namespace?.StartsWith("Havok.hk", StringComparison.Ordinal) == true).ToList();

        public int Number(object o) => o == null ? -1 : Objects.FindIndex(other => ReferenceEquals(other, o));
    }

    private sealed class Case(OpenFile from, OpenFile into, Random random)
    {
        private static readonly string[] Clip = ["hkbClipGenerator"];
        private static readonly string[] Holders = ["CustomManualSelectorGenerator", "hkbStateMachine"];
        // The user interface copies only selectors and state machines, but any generator can be put where one of them is
        private static readonly string[] Others = ["hkbModifierGenerator", "hkbLayerGenerator", "hkbBlenderGenerator", "hkbManualSelectorGenerator", "hkbScriptGenerator", "hkbBehaviorReferenceGenerator"];

        private T Of<T>(IReadOnlyList<T> all) => all[random.Next(all.Count)];

        /// <summary>One of some classes, each class as often as the others.</summary>
        private object Any(IEnumerable<object> all, string[] classes)
        {
            var found = all.Where(o => classes.Contains(o.GetType().Name)).GroupBy(o => o.GetType()).ToList();
            return found.Count == 0 ? null : Of(Of(found).ToList());
        }

        private List<object> Sources(OpenFile file, out bool isClip)
        {
            var clips = isClip = random.Next(3) == 0;
            return Enumerable.Range(0, random.Next(3) == 0 ? random.Next(2, 4) : 1).Select(_ => Any(file.Objects, (random.Next(10) == 0 ? !clips : clips) ? Clip : random.Next(4) == 0 ? Others : Holders)).ToList();
        }

        private object Target(bool isClip) => random.Next(24) switch
        {
            0 => null, 1 => Of(into.Objects), 2 => Any(into.Objects, [.. Holders, .. Clip]),
            _ => Any(into.Objects, isClip ? [Holders[0], .. Clip] : Holders)
        };

        /// <summary>
        /// Whether the port makes another file on purpose. The application adds an animation twice when two of the copies play it, and
        /// the path that it makes of one with a negative number has that number once more. And all copies of what has no name get one
        /// instance of a text, because an empty text joined with a constant is that constant.
        /// </summary>
        private bool IsOther() =>
            into.Symbols.AnimationNames?.Cast<string>().GroupBy(name => Regex.Replace(name ?? "", "(-1)+", "-1"), StringComparer.OrdinalIgnoreCase).Any(same => same.Count() > 1) == true ||
            into.Find().Count(o => HavokBehaviorSymbols.GetValue(o, "m_name") is "_Copy") > 1;

        /// <summary>What the menu item Paste does in the file that something was copied from. Null for a case that <see cref="IsOther"/>.</summary>
        public object Within()
        {
            var sources = Sources(into, out var isClip);
            // The same thing twice
            if (random.Next(6) == 0) sources.Add(sources[0]);
            var before = Before(sources[0]);
            var context = into.Context;
            var build = typeof(HavokBehaviorActionsView).GetMethod("BuildPaste", BindingFlags.Instance | BindingFlags.NonPublic);
            var view = RuntimeHelpers.GetUninitializedObject(typeof(HavokBehaviorActionsView));
            var pastes = sources.Select(source => (Source: source, Target: Target(isClip))).ToList();
            var created = new List<object>();
            var action = HavokBehaviorOperations.Sequence(context, pastes.Select(paste => (Func<(EditorAction, string)>)(() =>
                ((EditorAction, string))build.Invoke(view, [context, paste.Source, paste.Target, created]))), out var errors);
            var made = Result(created, errors, action);
            if (IsOther()) return null;

            made["Within"] = pastes.Select(paste => new[] { into.Number(paste.Source), into.Number(paste.Target) }).ToList();
            made["Before"] = before;
            return Short(made);
        }

        /// <summary>
        /// What the dialog for a paste from another file does. The two can be one, which is changed after the copy. Null for a case
        /// that <see cref="IsOther"/>.
        /// </summary>
        public object Between()
        {
            var sources = Sources(from, out var isClip);
            var before = Before(sources[0]);
            var symbols = from.Symbols;
            var snapshots = sources.Select(source => HavokBehaviorOperations.SnapshotGenerator(from.Project, symbols, source)).ToList();
            var target = Target(isClip);
            var after = new List<object[]>();
            while (random.Next(5) < 2) after.Add(After(sources[0]));
            var context = into.Context;
            var plan = HavokBehaviorOperations.PlanCrossPaste(context.Symbols, snapshots);
            var events = plan.MissingEvents.Where(_ => random.Next(4) > 0).ToHashSet();
            var variables = plan.MissingVariables.Where(_ => random.Next(4) > 0).ToHashSet();
            if (random.Next(10) == 0) events.Add("W_Idle");
            if (random.Next(10) == 0) variables.Add("IsNowhere");
            var created = new List<object>();
            var errors = new List<string>();
            var action = plan.Error != null ? null : HavokBehaviorOperations.CrossPaste(context, snapshots, target, events, variables, created, out errors);
            var made = Result(created, errors, action);
            if (IsOther()) return null;

            made["Copied"] = sources.Select(from.Number).ToList();
            made["Before"] = before;
            made["Target"] = into.Number(target);
            made["After"] = after;
            made["Plan"] = plan.Error ?? (object)new object[] { plan.MissingEvents, plan.MissingVariables, plan.MissingCharacterProperties, plan.AnimationsToAdd, plan.EffectsReused };
            made["Events"] = events.ToList();
            made["Variables"] = variables.ToList();
            return Short(made);
        }

        /// <summary>Sets some values in and below what will be copied, which the files don't have or not there.</summary>
        private List<object[]> Before(object copied)
        {
            var below = HavokTreeSearch.FindAll<object>(copied).ToHashSet(ReferenceEqualityComparer.Instance);
            var objects = from.Objects.Where(below.Contains).ToList();
            var sets = new List<object[]>();
            while (random.Next(3) > 0)
            {
                (string[], string, object) set = random.Next(9) switch
                {
                    0 => (["TransitionInfo", "hkbStateMachineTransitionInfo"], "m_eventId", random.Next(-1, 24)),
                    1 or 2 => (["hkbStateMachine"], "m_syncVariableIndex", random.Next(-1, 13)),
                    3 => (["hkbVariableBindingSet"], "m_indexOfBindingToEnable", random.Next(-1, 5)),
                    4 => (["Binding", "hkbVariableBindingSetBinding"], "m_variableIndex", random.Next(-1, 13)),
                    5 => (Clip, "m_name", Of(["Custom", null, "", "x_a000_003000-A000_003000"])),
                    6 => (Clip, "m_animationName", Of(["A020_003000", "a000_777777", "a1_22", "odd", null, "a020_003001"])),
                    7 => (["hkbBlendingTransitionEffect", "hkbGeneratorTransitionEffect"], "m_name", Of(["Other", null])),
                    _ => (Holders, "m_name", Of(["Idle_CMSG", "Twice", null, ""])),
                };
                var (classes, field, value) = set;
                if (Any(objects, classes) is not { } found) continue;
                // A text of its own, as one that is typed in the application
                if (value is string text) value = new string(text.AsSpan());
                HavokBehaviorSymbols.GetField(found.GetType(), field).SetValue(found, value);
                sets.Add([from.Number(found), field, value]);
            }

            return sets;
        }

        /// <summary>Changes the file to paste into. When it is the one that something was copied from, the copy must not change with it.</summary>
        private object[] After(object copied)
        {
            var name = new string($"New{random.Next(100)}");
            if (random.Next(4) == 0 && ReferenceEquals(from, into))
            {
                HavokBehaviorSymbols.GetField(copied.GetType(), "m_name").SetValue(copied, name);
                return ["rename", into.Number(copied), name];
            }

            var context = into.Context;
            var clip = Any(into.Objects, [.. Clip, .. Holders]);
            if (random.Next(4) == 0 && context.Symbols.GetParents(clip).FirstOrDefault() is { } parent)
            {
                HavokBehaviorOperations.Unlink(context, parent, clip, out _).Execute();
                return ["unlink", into.Number(parent), into.Number(clip)];
            }

            var field = Of(["m_eventNames", "m_variableNames", "m_characterPropertyNames"]);
            var names = (IList)HavokBehaviorSymbols.GetValue(context.Symbols.StringData, field);
            var index = random.Next(names.Count);
            names[index] = name;
            return ["name", field, index, name];
        }

        private Dictionary<string, object> Result(List<object> created, List<string> errors, EditorAction action)
        {
            action?.Execute();
            var after = action == null ? [] : into.Find();
            return new()
            {
                ["From"] = from.Name, ["Into"] = into.Name, ["Errors"] = errors, ["Created"] = created.Select(o => after.FindIndex(other => ReferenceEquals(other, o))).ToList(),
                ["Hash"] = action == null ? null : Hash(HavokFile.Write(into.Document)), ["Character"] = into.Character.Skip(3).ToList()
            };
        }

        /// <summary>Without what is empty.</summary>
        private static object Short(Dictionary<string, object> made) => made.Where(part => part.Value is not (null or IList { Count: 0 })).ToDictionary();
    }

    private static string Hash(byte[] data)
    {
        var hash = 2166136261;
        foreach (var b in data) hash = (hash ^ b) * 16777619;
        return hash.ToString("x8");
    }
}
