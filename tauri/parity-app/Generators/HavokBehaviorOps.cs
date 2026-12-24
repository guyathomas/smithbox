using System.Collections;
using System.Reflection;
using System.Runtime.CompilerServices;
using Havok;
using Havok.Files;
using Havok.Formats;
using Havok.Reflection;
using Smithbox.Parity;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.HavokEditor;
using StudioCore.Interface;

namespace Smithbox.ParityApp.HavokBehaviorOps;

/// <summary>
/// What the operations of the Behavior Editor make of the files of HavokBehaviorFiles, which has to run first. Each case is one
/// step: one or more operations with random but mostly sensible arguments, what each answers, and a hash of the saved file.
/// </summary>
public sealed class HavokBehaviorOps : IFixtureGenerator
{
    private static readonly (string Name, HavokProfile Profile, ProjectType Project)[] Games =
    [
        ("er", HavokProfile.ER, ProjectType.ER), ("ds3", HavokProfile.DS3, ProjectType.DS3), ("sdt", HavokProfile.SDT, ProjectType.SDT)
    ];

    public string Crate => "ed-havok";

    public void Generate(Fixtures fixtures)
    {
        LinkAssets();
        Startup.Current ??= new Startup();
        Startup.Current.SetProgramLanguage = true;
        Startup.Current.Program_Language = "English";
        LOC.Setup();
        LOC.Load();
        foreach (var (name, profile, projectType) in Games)
        {
            var project = Project(projectType);
            foreach (var variant in new[] { "", "_odd" })
            {
                var data = File.ReadAllBytes(Path.Join(fixtures.Directory, "behavior", $"{name}{variant}.hkx"));
                var random = new Random(name[0] + variant.Length);
                var cases = Enumerable.Range(0, variant == "" ? 220 : 80).Select(_ => new Case(data, profile, project, random).Make()).ToList();
                fixtures.Json($"behavior_ops/{name}{variant}.json", cases);
            }
        }
    }

    private static void LinkAssets()
    {
        var root = typeof(HavokBehaviorOps).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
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
    private sealed class Case
    {
        private readonly HavokDocument _document;
        private readonly HavokBehaviorSymbols _symbols;
        private readonly Func<List<object>> _find;
        private readonly List<object> _objects;
        // Those of _objects that are still in the file
        private List<object> _left;
        private readonly HavokBehaviorContext _context;
        private readonly Random _random;
        private readonly List<string> _character = ["a000_000000", "A000_003000", "a020_000000"];
        private int _new;

        public Case(byte[] data, HavokProfile profile, ProjectEntry project, Random random)
        {
            _random = random;
            _document = HavokFile.Read(data, profile);
            var cache = new HavokPropertyCache { ProfileSource = () => profile };
            var registry = HavokFile.ClassSetFor(profile).Registry;
            FieldInfo[] Saved(Type type)
            {
                var saved = registry.GetType(type) is { } t ? t.Fields.Where(f => !f.NonSerializable).Select(f => "m_" + f.Name).ToHashSet() : [];
                return cache.GetCachedHavokFields(type).Where(f => saved.Contains(f.Name)).ToArray();
            }

            _find = () => HavokTreeSearch.FindAll<object>(_document.Root, Saved).Where(value => value?.GetType() is { IsClass: true, Name: not "hkPropertyBag" } type &&
                type.Namespace?.StartsWith("Havok.hk", StringComparison.Ordinal) == true).ToList();
            _objects = _find();
            _symbols = HavokBehaviorSymbols.Build(_document.Root, Saved);
            var file = new HavokFileWrapper("behavior") { Document = _document };
            var character = new HavokFileWrapper("character") { Document = _document };
            _context = new HavokBehaviorContext(file, _symbols, project) { Character = () => new HavokCharacterAnimationList(character, _character) };
        }

        public object Make()
        {
            var steps = new List<object>();
            var answers = new List<string>();
            var builders = Enumerable.Range(0, _random.Next(3) == 0 ? _random.Next(2, 6) : 1).Select(_ => (Func<(EditorAction, string)>)(() =>
            {
                var (step, make) = Choose();
                steps.Add(step);
                var (action, error) = make();
                answers.Add(action == null ? error : "");
                return (action, error);
            })).ToList();
            var action = HavokBehaviorOperations.Sequence(_context, builders, out var _);
            action?.Execute();
            return new { Steps = steps, Answers = answers, Hash = action == null ? null : Hash(HavokFile.Write(_document)), Character = _character.Skip(3).ToList() };
        }

        private object Any(params string[] classes)
        {
            var found = _left.Where(o => classes.Contains(o.GetType().Name)).ToList();
            return found.Count == 0 ? _objects[0] : found[_random.Next(found.Count)];
        }

        private int Number(object o) => o == null ? -1 : _objects.FindIndex(other => ReferenceEquals(other, o));

        /// <summary>A text of its own, as one that is typed in the app: a file has a text that two objects share once.</summary>
        private string Name(params string[] others) => new((_random.Next(6) is var kind && kind < others.Length ? others[kind] : $"New{++_new}").AsSpan());

        private (object[] Step, Func<(EditorAction, string)> Make) Choose()
        {
            string error;
            var now = _find().ToHashSet(ReferenceEqualityComparer.Instance);
            _left = _objects.Where(now.Contains).ToList();
            var machine = Any("hkbStateMachine");
            switch (_random.Next(7))
            {
                case 0:
                {
                    var name = Name(" ", "W_Idle");
                    return (["add_event", name], () => (HavokBehaviorOperations.AddEvent(_context, name, out _, out error), error));
                }
                case 1:
                {
                    var selector = Any("CustomManualSelectorGenerator");
                    var category = (long)_random.Next(0, 5) * 10;
                    var template = _random.Next(3) == 0 ? Any("hkbClipGenerator") : null;
                    return (["add_animation", Number(selector), category, Number(template)], () => (HavokBehaviorOperations.AddAnimation(_context, selector, category, out _, out error, template), error));
                }
                case 2:
                {
                    var states = ((IList)HavokBehaviorSymbols.GetValue(machine, "m_states")).Cast<object>().Where(s => Number(s) >= 0).ToList();
                    if (states.Count == 0) goto case 0;
                    var state = states[_random.Next(states.Count)];
                    var name = Name("", "Idle", "Same");
                    var copyShared = _random.Next(2) == 0;
                    return (["clone_state", Number(machine), Number(state), name, copyShared], () => (HavokBehaviorOperations.CloneState(_context, machine, state, name, copyShared, out _, out error), error));
                }
                case 3:
                {
                    var state = _random.Next(3) == 0 ? null : Any("StateInfo");
                    if (state != null) machine = _symbols.FindOwningStateMachine(state);
                    var name = _random.Next(3) == 0 ? Name("W_Move", " ") : null;
                    var index = _random.Next(-1, 24);
                    var to = _random.Next(10);
                    return (["add_transition", Number(machine), Number(state), name, index, to], () => (HavokBehaviorOperations.AddTransition(_context, machine, state, index, name, to, out _, out error), error));
                }
                case 4:
                {
                    var child = _objects[_random.Next(1, _objects.Count)];
                    var parents = _symbols.GetParents(child);
                    var parent = _random.Next(8) == 0 ? _objects[_random.Next(_objects.Count)] : parents[_random.Next(parents.Count)];
                    // What is stored in another object can't be null
                    var isStored = HavokBehaviorSymbols.FindFieldSegment(parent, child) is { } segment && !segment.Contains(':') && !IsReferenced(child.GetType());
                    if (isStored) goto case 0;
                    return (["unlink", Number(parent), Number(child)], () => (HavokBehaviorOperations.Unlink(_context, parent, child, out error), error));
                }
                case 5:
                {
                    var generator = Any("CustomManualSelectorGenerator", "CustomManualSelectorGenerator", "hkbStateMachine", "hkbClipGenerator", "hkbLayerGenerator");
                    var placements = HavokBehaviorOperations.FindPlacements(_symbols, generator);
                    if (placements.Count == 0) goto case 0;
                    var at = _random.Next(placements.Count);
                    var (name, stateName, copyShared) = (Name(" "), Name("", "Move"), _random.Next(2) == 0);
                    long? animation = _random.Next(3) == 0 ? null : _random.Next(4) == 0 ? 3000 : _random.Next(5000, 5010);
                    long? category = _random.Next(3) == 0 ? _random.Next(3) * 20 : null;
                    return (["duplicate", Number(generator), at, name, stateName, copyShared, animation, category], () =>
                        (HavokBehaviorOperations.DuplicateGenerator(_context, generator, placements[at], name, stateName, copyShared, animation, out _, out error, category), error));
                }
                default:
                {
                    var state = HavokBehaviorOperations.FindTemplateState(_symbols, _random.Next(3) == 0 ? _objects[_random.Next(_objects.Count)] : Any("CustomManualSelectorGenerator", "hkbClipGenerator"));
                    if (state == null) goto case 0;
                    var (stateName, selectorName) = (Name(" Idle ") + " ", " " + Name());
                    var animation = _random.Next(6000, 6020);
                    var addWildcard = _random.Next(3) > 0;
                    var eventName = _random.Next(2) == 0 ? Name("AttackEnd") + " " : null;
                    var index = _random.Next(-1, 22);
                    return (["new_action", Number(state), stateName, selectorName, animation, addWildcard, eventName, index], () =>
                        (HavokBehaviorOperations.NewAction(_context, state, stateName, selectorName, animation, addWildcard, eventName, index, out _, out error), error));
                }
            }
        }

        private static bool IsReferenced(Type type)
        {
            for (var t = type; t != null; t = t.BaseType)
                if (t.Name == "hkReferencedObject") return true;
            return false;
        }
    }

    private static string Hash(byte[] data)
    {
        var hash = 2166136261;
        foreach (var b in data) hash = (hash ^ b) * 16777619;
        return hash.ToString("x8");
    }
}
