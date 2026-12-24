using System.Collections;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using Havok;
using Havok.Files;
using Havok.Formats;
using Havok.Reflection;
using Smithbox.Parity;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.HavokEditor;
using StudioCore.Interface;

namespace Smithbox.ParityApp.HavokBehaviorOpsVariables;

/// <summary>
/// What the operations of the Behavior Editor on variables, bindings and modifiers and its deletions make of the files of
/// HavokBehaviorFiles, which has to run first. Each case changes a few numbers of a file and then does one step: one or more
/// operations with random but mostly sensible arguments, what each answers, and a hash of the saved file.
/// </summary>
public sealed class HavokBehaviorOpsVariables : IFixtureGenerator
{
    private static readonly (string Name, HavokProfile Profile, ProjectType Project)[] Games =
    [
        ("er", HavokProfile.ER, ProjectType.ER), ("ds3", HavokProfile.DS3, ProjectType.DS3), ("sdt", HavokProfile.SDT, ProjectType.SDT)
    ];

    private static readonly JsonSerializerOptions Options = new() { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    public string Crate => "ed-havok";

    public void Generate(Fixtures fixtures)
    {
        LinkAssets();
        Startup.Current ??= new Startup();
        Startup.Current.SetProgramLanguage = true;
        Startup.Current.Program_Language = "English";
        LOC.Setup();
        LOC.Load();
        var files = Games.SelectMany(game => new[] { "", "_mod", "_odd" }.Select(variant => (Name: game.Name + variant, game.Profile, game.Project)))
            .Select(file => (file.Name, file.Profile, file.Project, Data: File.ReadAllBytes(Path.Join(fixtures.Directory, "behavior", $"{file.Name}.hkx")))).ToList();
        var sources = files.ToDictionary(file => file.Name, file => new BehaviorFile(file.Data, file.Profile).Symbols);
        foreach (var game in files.GroupBy(file => file.Project))
        {
            var project = Project(game.Key);
            foreach (var (name, profile, _, data) in game)
            {
                var random = new Random(name.Sum(c => c));
                var others = sources.Where(source => source.Key.Split('_')[0] == name.Split('_')[0] || source.Key is "er" or "ds3").ToList();
                var cases = Enumerable.Range(0, name.Contains('_') ? 70 : 100).Select(_ => new Case(new(data, profile), project, others, random).Make()).ToList();
                // A line for each, so that the files are small
                var lines = cases.Prepend(new BehaviorFile(data, profile).Shown()).Select(line => JsonSerializer.Serialize(line, Options));
                fixtures.Bytes($"behavior_ops_variables/{name}.jsonl", Encoding.UTF8.GetBytes(string.Concat(lines.Select(line => line + "\n"))));
            }
        }
    }

    private static void LinkAssets()
    {
        var root = typeof(HavokBehaviorOpsVariables).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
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
    private sealed class BehaviorFile
    {
        public readonly HavokDocument Document;
        public readonly HavokBehaviorSymbols Symbols;
        public readonly List<object> Objects;
        private readonly HavokTypeRegistry _registry;
        private readonly HavokPropertyCache _cache;

        public BehaviorFile(byte[] data, HavokProfile profile)
        {
            Document = HavokFile.Read(data, profile);
            _cache = new HavokPropertyCache { ProfileSource = () => profile };
            _registry = HavokFile.ClassSetFor(profile).Registry;
            Objects = Find();
            Symbols = HavokBehaviorSymbols.Build(Document.Root, Saved);
        }

        private FieldInfo[] Saved(Type type)
        {
            var saved = _registry.GetType(type) is { } t ? t.Fields.Where(f => !f.NonSerializable).Select(f => "m_" + f.Name).ToHashSet() : [];
            return _cache.GetCachedHavokFields(type).Where(f => saved.Contains(f.Name)).ToArray();
        }

        public List<object> Find() => HavokTreeSearch.FindAll<object>(Document.Root, Saved).Where(value => value?.GetType() is { IsClass: true, Name: not "hkPropertyBag" } type &&
            type.Namespace?.StartsWith("Havok.hk", StringComparison.Ordinal) == true).ToList();

        public int Number(object o) => o == null ? -1 : Objects.FindIndex(other => ReferenceEquals(other, o));

        /// <summary>Without those that only other games have, which the port doesn't offer.</summary>
        public List<FieldInfo> Members(object o)
        {
            var known = _registry.GetType(o.GetType()) is { } type ? AllFields(type) : [];
            return HavokBehaviorOperations.GetBindableMembers(o).Where(f => known.Contains(f.Name)).ToList();
        }

        private static HashSet<string> AllFields(HavokType type)
        {
            var names = new HashSet<string>();
            for (var t = type; t != null; t = t.Parent) names.UnionWith(t.Fields.Select(f => "m_" + f.Name));
            return names;
        }

        /// <summary>What the user interface asks of a file.</summary>
        public object Shown()
        {
            static string Suitable(Type type) => string.Concat(HavokBehaviorOperations.VariableTypeNames.Select((name, i) => HavokBehaviorOperations.IsSuitableVariableType(type, name) ? $"{i}" : ""));
            var words = HavokBehaviorOperations.VariableTypeNames.Where(HavokBehaviorOperations.IsWordVariableType);
            return new
            {
                Types = HavokBehaviorOperations.VariableTypeNames, Words = words,
                Variables = Enumerable.Range(-1, 15).Select(i => HavokBehaviorOperations.GetVariableTypeName(Symbols, i)).ToList(),
                Members = Objects.DistinctBy(o => o.GetType()).Select(o => new object[] { Number(o), HavokBehaviorOperations.IsBindable(o),
                    string.Join(' ', Members(o).Select(f => $"{HavokBehaviorOperations.MemberPathOf(f)}:{f.FieldType.Name}:{Suitable(f.FieldType)}")) }).ToList(),
                Bindings = Objects.Select(o => (o, Own: HavokBehaviorOperations.GetOwnBindings(o))).Where(o => o.Own.Count > 0).Select(o => new[] { Number(o.o) }.Concat(o.Own.Select(Number))).ToList(),
                Modifiers = Symbols.Modifiers.Select(m => (m, Holders: HavokBehaviorOperations.FindModifierHolders(Symbols, m)))
                    .Select(m => new object[] { Number(m.m), m.Holders.Lists.Select(Number), Number(m.Holders.Generator), HavokBehaviorOperations.IsModifierEnabled(m.m) }).ToList(),
                Templates = HavokBehaviorOperations.GetModifierTemplates(Symbols).Select(Number).ToList()
            };
        }
    }

    private sealed class Case
    {
        private readonly BehaviorFile _file;
        // The objects that the file had before that are still in it
        private List<object> _left;
        private readonly HavokBehaviorContext _context;
        private readonly List<KeyValuePair<string, HavokBehaviorSymbols>> _sources;
        private readonly Random _random;
        private readonly List<object[]> _changes = [];
        private int _new;

        public Case(BehaviorFile file, ProjectEntry project, List<KeyValuePair<string, HavokBehaviorSymbols>> sources, Random random)
        {
            (_file, _sources, _random) = (file, sources, random);
            var wrapper = new HavokFileWrapper("behavior") { Document = file.Document };
            _context = new HavokBehaviorContext(wrapper, file.Symbols, project) { Character = () => null };
            _left = file.Objects;
            for (var i = _random.Next(6); i > 0; i--) Change();
        }

        private void Change()
        {
            var variable = _random.Next(_file.Symbols.VariableNames.Count);
            var (o, field, value) = _random.Next(5) switch
            {
                0 => (Any("hkbStateMachine"), "syncVariableIndex", _random.Next(-1, 14)),
                1 => (Any("hkbVariableBindingSet"), "indexOfBindingToEnable", _random.Next(-1, 4)),
                2 or 3 => (_file.Symbols.GetVariableInfo(variable), "type", _random.Next(5, 9)),
                _ => (_file.Symbols.GetVariableInitialValue(variable), "value", _random.Next(-1, 5))
            };
            if (o.GetType().GetField("m_" + field) is not { } info) return;
            info.SetValue(o, info.FieldType.IsEnum ? Enum.ToObject(info.FieldType, value) : Convert.ChangeType(value, info.FieldType));
            _changes.Add([_file.Number(o), field, value]);
        }

        public object Make()
        {
            var steps = new List<object>();
            var answers = new List<string>();
            var builders = Enumerable.Range(0, _random.Next(3) == 0 ? _random.Next(2, 6) : 1).Select(_ => (Func<(EditorAction, string)>)(() =>
            {
                var (step, make) = Choose();
                steps.Add(step);
                var (action, answer) = make();
                answers.Add(answer);
                return (action, answer);
            })).ToList();
            var action = HavokBehaviorOperations.Sequence(_context, builders, out var _);
            action?.Execute();
            return new { Changes = _changes, Steps = steps, Answers = answers, Hash = action == null ? null : Hash(HavokFile.Write(_file.Document)) };
        }

        private object Any(params string[] classes) => Any(_left.Where(o => classes.Contains(o.GetType().Name)).ToList());

        private object Any(List<object> of) => of.Count == 0 ? _file.Objects[0] : of[_random.Next(of.Count)];

        /// <summary>A text of its own, as one that is typed in the app: a file has a text that two objects share once.</summary>
        private string Name(params string[] others) => new((_random.Next(6) is var kind && kind < others.Length ? others[kind] : $"New{++_new}").AsSpan());

        private int Variable() => _random.Next(8) == 0 ? _random.Next(-1, 16) : _random.Next(_file.Symbols.VariableNames.Count);

        private int Event() => _random.Next(8) == 0 ? _random.Next(-1, 26) : _random.Next(_file.Symbols.EventNames.Count);

        private static string Answer(EditorAction action, string error, object told = null) => action == null ? error : $"{told}";

        private (object[] Step, Func<(EditorAction, string)> Make) Choose()
        {
            var (symbols, objects) = (_file.Symbols, _file.Objects);
            var now = _file.Find().ToHashSet(ReferenceEqualityComparer.Instance);
            _left = objects.Where(now.Contains).ToList();
            var (index, variable) = (0, Variable());
            string error;
            EditorAction action;
            switch (_random.Next(18))
            {
                case 0 or 1:
                {
                    var name = Name(" ", "TargetPos");
                    var type = _random.Next(9);
                    double[] values = [0, 1, 1.5, -3.7, 1e12, 0.1, -1e300, 255];
                    var initial = values[_random.Next(values.Length)];
                    return (["add_variable", name, type, initial], () =>
                    {
                        action = HavokBehaviorOperations.AddVariable(_context, name, HavokBehaviorOperations.VariableTypeNames[type], initial, out index, out error);
                        return (action, Answer(action, error, index));
                    });
                }
                case 2 or 3:
                {
                    var name = Name("", "TargetPos");
                    return (["duplicate_variable", variable, name], () =>
                    {
                        action = HavokBehaviorOperations.DuplicateVariable(_context, variable, name, out index, out error);
                        return (action, Answer(action, error, index));
                    });
                }
                case 4 or 5:
                {
                    var (source, from) = _random.Next(4) == 0 ? new("self", symbols) : _sources[_random.Next(_sources.Count)];
                    var number = _random.Next(from.VariableNames.Count);
                    var snapshot = HavokBehaviorOperations.SnapshotVariable(from, number);
                    // C# fails with an exception
                    if (snapshot.ExtraValue == null && IsQuad(snapshot.TypeName)) return Choose();
                    return (["paste_variable", source, number], () =>
                    {
                        action = HavokBehaviorOperations.PasteVariable(_context, snapshot, out index, out error);
                        return (action, Answer(action, error, index));
                    });
                }
                case 6 or 7:
                {
                    // C# takes the value from the other variable too
                    if (SharesValue(variable)) return Choose();
                    return (["delete_variable", variable], () =>
                    {
                        var (bindings, fields) = HavokBehaviorOperations.DescribeDeleteVariable(_context, variable);
                        var told = bindings.Select(b => $"{_file.Number(b.Bindable)}/{_file.Number(b.Binding)}").Concat(fields.Select(f => $"{_file.Number(f.Obj)}.{f.Field.Name[2..]}"));
                        action = HavokBehaviorOperations.DeleteVariable(_context, variable, out error);
                        return (action, Answer(action, error, string.Join(' ', told)));
                    });
                }
                case 8 or 9:
                {
                    var o = _random.Next(5) == 0 ? Any(_left) : Any(_left.Where(HavokBehaviorOperations.IsBindable).ToList());
                    var members = _file.Members(o);
                    if (members.Count == 0) return Choose();
                    var member = members[_random.Next(members.Count)];
                    return (["bind_variable", _file.Number(o), HavokBehaviorOperations.MemberPathOf(member), variable], () =>
                    {
                        action = HavokBehaviorOperations.BindVariable(_context, o, member, variable, out error);
                        return (action, Answer(action, error));
                    });
                }
                case 10 or 11:
                {
                    var o = _random.Next(8) == 0 ? Any(_left) : Any(_left.Where(o => HavokBehaviorOperations.GetOwnBindings(o).Count > 0).ToList());
                    var most = _random.Next(1, 4);
                    var bindings = HavokBehaviorOperations.GetOwnBindings(o).Where(b => _file.Number(b) >= 0 && _random.Next(most) == 0).ToList();
                    if (_random.Next(5) == 0) bindings.Add(Any("Binding"));
                    if (bindings.Count == 0 && _random.Next(4) > 0) return Choose();
                    return (["remove_bindings", _file.Number(o), bindings.Select(_file.Number).ToList()], () =>
                    {
                        action = HavokBehaviorOperations.RemoveBindings(_context, o, bindings, out error);
                        return (action, Answer(action, error));
                    });
                }
                case 12:
                {
                    var events = Enumerable.Range(0, _random.Next(2) == 0 ? 1 : _random.Next(2, 6)).Select(_ => Event()).ToList();
                    return (["delete_events", events], () =>
                    {
                        var told = events.Distinct().Order().Select(e => (e, Deleted: HavokBehaviorOperations.DescribeDeleteEvent(_context, e))).Where(e => e.e >= 0 && e.e < symbols.EventNames.Count)
                            .Select(e => $"{e.e}:{Uses(e.Deleted.Transitions)}:{Uses(e.Deleted.Fields)}").ToList();
                        action = events.Count == 1 ? HavokBehaviorOperations.DeleteEvent(_context, events[0], out error) : HavokBehaviorOperations.DeleteEvents(_context, events, out error);
                        return (action, Answer(action, error, string.Join(' ', told)));
                    });
                }
                case 13:
                {
                    var transition = _random.Next(6) == 0 ? _file.Objects[_random.Next(_file.Objects.Count)] : Any("TransitionInfo");
                    return (["delete_transition", _file.Number(transition)], () =>
                    {
                        action = HavokBehaviorOperations.DeleteTransition(_context, transition, out error);
                        return (action, Answer(action, error));
                    });
                }
                case 14 or 15:
                {
                    var generators = Enumerable.Range(0, _random.Next(3) == 0 ? _random.Next(2, 5) : 1).Select(_ => _random.Next(6) == 0 ? Any(_left) :
                        Any("CustomManualSelectorGenerator", "hkbStateMachine", "hkbClipGenerator", "hkbClipGenerator", "hkbLayerGenerator", "hkbModifierGenerator", "hkbScriptGenerator")).Distinct().ToList();
                    // C# counts a place twice, or leaves one of them
                    var places = generators.SelectMany(g => HavokBehaviorOperations.FindPlacements(symbols, g)).Where(p => p.Kind == HavokBehaviorOperations.PlacementKind.List)
                        .SelectMany(p => ((IList)HavokBehaviorSymbols.GetValue(p.Holder, "m_generators")).Cast<object>().Where(g => ReferenceEquals(g, p.Chain[0])).Select(g => (p.Holder, g))).ToList();
                    if (places.Distinct().Count() < places.Count) return Choose();
                    return (["delete_generators", generators.Select(_file.Number).ToList()], () =>
                    {
                        var told = HavokBehaviorOperations.DescribeDeleteGenerators(symbols, generators, out error);
                        action = HavokBehaviorOperations.DeleteGenerators(_context, generators, out error);
                        return (action, Answer(action, error, string.Join('\n', told ?? [])));
                    });
                }
                case 16:
                {
                    var modifiers = symbols.Modifiers.Where(_left.Contains).ToList();
                    if (modifiers.Count == 0) return Choose();
                    var modifier = Any(modifiers);
                    switch (_random.Next(3))
                    {
                        case 0:
                            if (_random.Next(5) == 0) modifier = Any(_left);
                            return (["duplicate_modifier", _file.Number(modifier)], () =>
                            {
                                action = HavokBehaviorOperations.DuplicateModifier(_context, modifier, out var _, out error);
                                return (action, Answer(action, error));
                            });
                        case 1:
                            return (["delete_modifier", _file.Number(modifier)], () =>
                            {
                                action = HavokBehaviorOperations.DeleteModifier(_context, modifier, out error);
                                return (action, Answer(action, error));
                            });
                        default:
                            var list = _random.Next(5) == 0 ? Any(_left) : Any("hkbModifierList");
                            return (["add_modifier", _file.Number(list), _file.Number(modifier)], () =>
                            {
                                action = HavokBehaviorOperations.AddModifier(_context, list, modifier, out var _, out error);
                                return (action, Answer(action, error));
                            });
                    }
                }
                default:
                {
                    var machine = Any("hkbStateMachine");
                    var states = ((IList)HavokBehaviorSymbols.GetValue(machine, "m_states")).Cast<object>().Where(s => _file.Number(s) >= 0).ToList();
                    if (states.Count == 0) return Choose();
                    var (state, name, copyShared) = (Any(states), Name("", "Idle"), _random.Next(2) == 0);
                    return (["clone_state", _file.Number(machine), _file.Number(state), name, copyShared], () =>
                    {
                        action = HavokBehaviorOperations.CloneState(_context, machine, state, name, copyShared, out _, out error);
                        return (action, Answer(action, error));
                    });
                }
            }
        }

        private string Uses(List<HavokEventUse> uses) => string.Join(',', uses.Select(use => $"{_file.Number(use.Owner)}.{use.Field.Name[2..]}"));

        private static bool IsQuad(string type) => type.EndsWith("VECTOR3") || type.EndsWith("VECTOR4") || type.EndsWith("QUATERNION");

        private bool SharesValue(int variable)
        {
            var symbols = _file.Symbols;
            (string, object)? Value(int i) => HavokBehaviorOperations.GetVariableTypeName(symbols, i) is var type && IsQuad(type) || type.EndsWith("POINTER")
                ? (IsQuad(type) ? "quad" : "variant", HavokBehaviorSymbols.GetValue(symbols.GetVariableInitialValue(i), "m_value")) : null;
            return Value(variable) is { } value && Enumerable.Range(0, symbols.VariableNames.Count).Any(i => i != variable && value.Equals(Value(i)));
        }
    }

    private static string Hash(byte[] data)
    {
        var hash = 2166136261;
        foreach (var b in data) hash = (hash ^ b) * 16777619;
        return hash.ToString("x8");
    }
}
