using System.Collections;
using System.Reflection;
using System.Runtime.CompilerServices;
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
using StudioCore.Interface;

namespace Smithbox.ParityApp.HavokBehaviorFiles;

/// <summary>
/// Behavior files with the structure that the game's have, and what the application's behavior tab reads from them. Other
/// generators for behaviors read these files from the fixtures: GAME.hkx is the game's, GAME_mod.hkx a project's version of it,
/// and GAME_odd.hkx has what no good file has (missing names, references to nothing, wrong bindings, several graphs).
/// </summary>
public sealed class HavokBehaviorFiles : IFixtureGenerator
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
            foreach (var variant in new[] { "", "_mod", "_odd" })
            {
                var maker = new Maker(profile, name[0]);
                var root = variant == "_odd" ? maker.Odd() : maker.Game();
                if (variant == "_mod") maker.Change();
                var bytes = maker.Write(root);
                fixtures.Bytes($"behavior/{name}{variant}.hkx", bytes);
                if (variant != "_mod") fixtures.Json($"behavior/{name}{variant}.json", new Answers(HavokFile.Read(bytes, profile), profile, project).All(() => HavokFile.Read(bytes, profile)));
            }
        }
    }

    private static void LinkAssets()
    {
        var root = typeof(HavokBehaviorFiles).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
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

    /// <summary>Makes the files. The same seed gives the same file, so that a project's version starts as a copy of the game's.</summary>
    private sealed class Maker(HavokProfile profile, int seed)
    {
        private readonly IHavokClassSet _set = HavokFile.ClassSetFor(profile);
        private readonly Random _random = new(seed);
        private readonly List<string> _events = [];
        private readonly List<string> _animations = [];
        private readonly List<(string Name, int Type, int Value)> _variables =
        [
            ("IsAttacking", 0, 0), ("MoveSpeedLevel", 4, BitConverter.SingleToInt32Bits(1.5f)), ("MoveType", 3, 2), ("TurnAngle", 4, 0),
            ("TwistGain", 4, BitConverter.SingleToInt32Bits(0.25f)), ("TargetPos", 7, 0), ("LockOn", 0, 1), ("SubState", 2, -3),
            ("MoveType", 3, 5), ("Aim", 8, 1), ("Held", 5, 0), ("SelectorIndex", 3, 0)
        ];
        private object _graph, _root, _data, _strings, _blend;
        private int _userData;

        public object Game()
        {
            _events.AddRange(["", "W_Idle", "W_Move", "W_Turn", "AttackEnd", "State00_WC", "State01_WC", "State00_WC", "MoveEnd", "State00_WC", "FootStep", "Sound"]);
            _blend = New("hkbBlendingTransitionEffect", ("m_name", "TaeBlend"), ("m_duration", 0.2f));
            var shared = Selector("Shared", 9000, [0, 20]);
            var locomotion = Machine("Locomotion_SM",
            [
                State("Idle", 0, Selector("Idle_CMSG", 0, [0, 20, 30]), Go("W_Move", 1), Go("W_Turn", 2)),
                State("Move", 1, Blend("Move_Blend", 2000, 2001, 2010), Go("W_Idle", 0), Go("AttackEnd", 0)),
                State("Turn", 2, Twisted(Layers("Turn_Layer", shared)), Go("MoveEnd", 0))
            ], Go("State00_WC", 1));
            Bind(Get(Get(locomotion, "m_states", 1), "m_generator"), ("blendParameter", 1, 0));

            var states = Enumerable.Range(0, 8).Select(i => State($"Attack{3000 + i}", i * (i > 5 ? 3 : 1), Selector($"Attack{3000 + i}_CMSG", 3000 + i, i % 3 == 0 ? [0, 20, 21] : [0]),
                Enumerable.Range(0, _random.Next(3)).Select(n => Go(n == 0 ? "AttackEnd" : $"W_Attack{3000 + _random.Next(8)}", _random.Next(6))).ToArray())).ToArray();
            var attack = Machine("Attack_SM", states, states.Select((s, i) => Go($"W_Attack{3000 + i}", (int)Get(s, "m_stateId"))).ToArray());
            Bind(attack, ("syncVariableIndex", 2, 0));

            var effectMachine = Machine("Effect_SM", [State("EffectA", 0, Clip(4000, 0)), State("EffectB", 1, Clip(4001, 0))]);
            // Sekiro has no effect with a generator
            var effect = Exists("hkbGeneratorTransitionEffect") ? New("hkbGeneratorTransitionEffect", ("m_name", "GenEffect"), ("m_transitionGenerator", effectMachine)) : null;
            var choice = New("hkbManualSelectorTransitionEffect", ("m_name", "Choice"), ("m_transitionEffects", new[] { effect, _blend }));
            Bind(choice, ("selectedIndex", 11, 0));
            var special = Machine("Event_SM",
            [
                State("Event60000", 60, Selector("Event60000_CMSG", 60000, [0]), Go("W_Event60000", 61, choice)),
                State("Event60001", 61, New("hkbManualSelectorGenerator", ("m_name", "Pick"), ("m_generators", new[] { shared, Clip(60010, 0), Selector("Event60001_CMSG", 60001, [0]) }), ("m_selectedGeneratorIndex", 1)), Go("AttackEnd", 60)),
                State("Reference", 62, New("hkbBehaviorReferenceGenerator", ("m_name", "Weapon"), ("m_behaviorName", "Behaviors\\c9997.hkx")))
            ], Go("W_Event60000", 60), Go("W_Event60001", 61, choice));

            _root = Machine("Root_SM",
            [
                State("Locomotion", 0, locomotion, Go("W_Attack3000", 1)), State("Attack", 1, attack, Go("AttackEnd", 0)),
                State("Event", 2, New("hkbScriptGenerator", ("m_name", "Event_Script"), ("m_child", special), ("m_onActivateScript", "act(1)")), Go("AttackEnd", 0))
            ], Go("W_Idle", 0));
            return Root(Graph("Behavior", _root));
        }

        /// <summary>What a project could have changed. Indices move, so that a comparison has to look at names.</summary>
        public void Change()
        {
            var machines = ((IList)Get(_root, "m_states")).Cast<object>().Select(s => Get(s, "m_generator")).ToList();
            var attack = machines[1];
            var states = (IList)Get(attack, "m_states");
            // An action of its own, with a new event and animation at the end of the lists
            Animation(3050, 20);
            var added = State("Attack3050", 30, Selector("Attack3050_CMSG", 3050, [0, 20]), Go("AttackEnd", 0));
            states.Add(added);
            ((IList)Get(Get(attack, "m_wildcardTransitions"), "m_transitions")).Add(Go("W_Attack3050", 30));
            Set(states[1], "m_name", "Attack3001_New");
            Set(Get(states[2], "m_generator"), "m_animId", 3999);
            Set(Get(Get(states[3], "m_generator"), "m_generators", 0), "m_playbackSpeed", 1.25f);
            states.RemoveAt(4);
            Set(((IList)Get(Get(attack, "m_wildcardTransitions"), "m_transitions"))[0], "m_toStateId", 2);
            // A shared generator that only one place uses now, and a list in another order
            var special = Get(machines[2], "m_child");
            var pick = Get(Get(special, "m_states", 1), "m_generator");
            ((IList)Get(pick, "m_generators")).RemoveAt(0);
            var idle = (IList)Get(Get(Get(machines[0], "m_states", 0), "m_generator"), "m_generators");
            (idle[0], idle[2]) = (idle[2], idle[0]);
            Set(Get(machines[0], "m_states", 1), "m_transitions", null);
            // Names in the middle: all that comes after them has another index than in the game's file
            Shift("W_Move", "W_MoveNew");
            _variables.Add(("NewVariable", 4, BitConverter.SingleToInt32Bits(3)));
            WriteData();
        }

        /// <summary>Puts an event before another, and moves the index of all that names a later one.</summary>
        private void Shift(string before, string name)
        {
            var at = _events.IndexOf(before);
            _events.Insert(at, name);
            foreach (var o in HavokTreeSearch.FindAll<object>(_graph).Distinct(ReferenceEqualityComparer.Instance))
            {
                foreach (var field in new[] { "m_eventId", "m_id" })
                    if (o.GetType().GetField(field) is { } f && f.FieldType == typeof(int) && (int)f.GetValue(o) is var id && id >= at) f.SetValue(o, id + 1);
            }
        }

        public object Odd()
        {
            _events.AddRange(["W_A", null, "", "W_A", "W_B", "End"]);
            _variables.RemoveRange(4, 8);
            _variables[3] = ("", 200, 7);
            _blend = New("hkbBlendingTransitionEffect", ("m_name", ""));
            var clip = Clip(100, 0);
            var clips = new[] { Clip(100, 0), null, Clip(100, 1), clip };
            Set(clips[2], "m_name", null);
            if (Has(clips[2], "m_animationInternalId")) Set(clips[2], "m_animationInternalId", 77);
            Set(clip, "m_animationName", "strange");
            Set(clip, "m_name", "other");
            var selector = New("CustomManualSelectorGenerator", ("m_name", null), ("m_generators", clips), ("m_animId", -1));
            Bind(selector, ("generators:3", 1, 0), ("GENERATORS:9", 0, 0), ("nothing", 2, 0), ("animId:1", 9, 0), ("variableBindingSet/bindings:1/memberPath", 1, 1), ("generatorChangedTransitionEffect/duration", 1, 0));
            var empty = New("hkbStateMachine", ("m_name", null), ("m_startStateId", 5));
            var twice = Machine("Twice",
            [
                State("Same", 3, selector, Go("W_A", 3), Go("End", 99, null), Raw(400, 3), Raw(-1, 3)), State("Same", 3, selector), null, State("", 4, null, Go("W_B", 3)),
                State("Deep", 5, empty)
            ], Raw(1, 4), Raw(2, 5));
            var modified = Twisted(twice);
            Set(modified, "m_name", "Twisted");
            var other = Graph("Second", Machine("Second_SM", [State("Only", 0, modified, Go("End", 0))]));
            var root = Root(Graph("First", twice), other);
            return root;
        }

        public byte[] Write(object root) => profile.Sdk == HavokSdk.Hk2014
            ? new HavokPackfileSerializer(_set).Write(root)
            : new HavokTagfileSerializer(_set, HavokFile.DialectFor(profile.Sdk)).Write(root);

        // ---- parts

        private object Root(params object[] graphs) => New("hkRootLevelContainer", ("m_namedVariants", graphs.Select(graph =>
            New("hkRootLevelContainer::NamedVariant", ("m_name", "hkbBehaviorGraph"), ("m_className", "hkbBehaviorGraph"), ("m_variant", graph))).ToArray()));

        private object Graph(string name, object root)
        {
            if (_data == null)
            {
                _strings = New("hkbBehaviorGraphStringData");
                _data = New("hkbBehaviorGraphData", ("m_stringData", _strings));
                WriteData();
            }

            return _graph = New("hkbBehaviorGraph", ("m_name", name), ("m_rootGenerator", root), ("m_data", _data));
        }

        private void WriteData()
        {
            Set(_strings, "m_eventNames", _events);
            Set(_strings, "m_variableNames", _variables.Select(v => v.Name).ToArray());
            Set(_strings, "m_characterPropertyNames", new[] { "IsHuman", "Weight", "IsHuman" });
            if (Has(_strings, "m_animationNames")) Set(_strings, "m_animationNames", _animations);
            Set(_data, "m_eventInfos", _events.Select(_ => New("hkbEventInfo")).ToArray());
            Set(_data, "m_variableInfos", _variables.Select(v => New("hkbVariableInfo", ("m_type", v.Type))).ToArray());
            Set(_data, "m_characterPropertyInfos", new[] { New("hkbVariableInfo", ("m_type", 0)), New("hkbVariableInfo", ("m_type", 4)), New("hkbVariableInfo") });
            Set(_data, "m_variableBounds", _variables.Select(v => New("hkbVariableBounds", ("m_min", New("hkbVariableValue")), ("m_max", New("hkbVariableValue", ("m_value", v.Type * 10))))).ToArray());
            Set(_data, "m_variableInitialValues", New("hkbVariableValueSet", ("m_wordVariableValues", _variables.Select(v => New("hkbVariableValue", ("m_value", v.Value))).ToArray()),
                ("m_quadVariableValues", new[] { new System.Numerics.Vector4(1, 2, 3, 0), new System.Numerics.Vector4(0, 0, 0, 1) }), ("m_variantVariableValues", new object[] { null })));
        }

        private object Machine(string name, object[] states, params object[] wildcards)
        {
            var machine = New("hkbStateMachine", ("m_name", name), ("m_states", states), ("m_startStateId", states[0] == null ? 0 : Get(states[0], "m_stateId")),
                ("m_returnToPreviousStateEventId", Event("AttackEnd", 4)), ("m_randomTransitionEventId", -1), ("m_transitionToNextHigherStateEventId", -1),
                ("m_transitionToNextLowerStateEventId", -1), ("m_syncVariableIndex", -1), ("m_maxSimultaneousTransitions", 32), ("m_userData", ++_userData));
            if (wildcards.Length > 0)
            {
                foreach (var wildcard in wildcards) Set(wildcard, "m_flags", 512 | 1024 | 2048);
                Set(machine, "m_wildcardTransitions", New("hkbStateMachine::TransitionInfoArray", ("m_transitions", wildcards)));
            }

            return machine;
        }

        private object State(string name, int id, object generator, params object[] transitions)
        {
            var state = New("hkbStateMachine::StateInfo", ("m_name", name), ("m_stateId", id), ("m_generator", generator), ("m_probability", 1f), ("m_enable", true));
            if (transitions.Length > 0) Set(state, "m_transitions", New("hkbStateMachine::TransitionInfoArray", ("m_transitions", transitions)));
            if (id % 2 == 0 && Exists("hkbStateMachine::EventPropertyArray")) Set(state, "m_enterNotifyEvents", New("hkbStateMachine::EventPropertyArray", ("m_events", new[] { New("hkbEventProperty", ("m_id", Event("FootStep"))) })));
            return state;
        }

        private object Go(string name, int to, object effect = null) => Raw(Event(name), to, effect);

        private object Raw(int id, int to, object effect = null)
        {
            var none = New("hkbStateMachine::TimeInterval", ("m_enterEventId", -1), ("m_exitEventId", -1));
            return New("hkbStateMachine::TransitionInfo", ("m_eventId", id), ("m_toStateId", to), ("m_transition", effect ?? _blend), ("m_triggerInterval", none),
                ("m_initiateInterval", New("hkbStateMachine::TimeInterval", ("m_enterEventId", to % 3 == 0 ? Event("Sound", -1) : -1), ("m_exitEventId", -1))),
                ("m_condition", to % 4 == 1 && Exists("hkbExpressionCondition") ? New("hkbExpressionCondition", ("m_expression", "IsAttacking == 1")) : null));
        }

        /// <summary>The index of an event, which is added when there is none with the name.</summary>
        private int Event(string name, int otherwise = -2)
        {
            if (_events.IndexOf(name) is var known and >= 0) return known;
            if (otherwise != -2) return otherwise;
            _events.Add(name);
            return _events.Count - 1;
        }

        private object Selector(string name, int animation, int[] categories)
        {
            var selector = New("CustomManualSelectorGenerator", ("m_name", name), ("m_animId", animation), ("m_generators", categories.Select(c => Clip(animation, c)).ToArray()),
                ("m_enableScript", true), ("m_enableTae", true), ("m_checkAnimEndSlotNo", -1), ("m_userData", ++_userData));
            if (categories.Length > 1) Bind(selector, ("animId", 2, 1), ("enableTae", 0, 0));
            return selector;
        }

        private object Clip(int animation, int category)
        {
            var name = $"a{category:D3}_{animation:D6}";
            var clip = New("hkbClipGenerator", ("m_name", animation % 2 == 0 ? name : $"{name}_Clip"), ("m_animationName", name), ("m_playbackSpeed", 1f), ("m_userData", ++_userData));
            if (Has(clip, "m_animationInternalId")) Set(clip, "m_animationInternalId", Animation(animation, category));
            if (animation % 5 == 0 && Exists("hkbClipTriggerArray"))
                Set(clip, "m_triggers", New("hkbClipTriggerArray", ("m_triggers", new[] { New("hkbClipTrigger", ("m_localTime", 0.5f), ("m_event", New("hkbEventProperty", ("m_id", Event("Sound", 2))))) })));
            return clip;
        }

        private int Animation(int animation, int category)
        {
            var path = $"..\\..\\..\\..\\Model\\chr\\c0000\\hkx\\a{category:D3}\\a{category:D3}_{animation:D6}.hkx";
            if (!_animations.Contains(path)) _animations.Add(path);
            return _animations.IndexOf(path);
        }

        private object Blend(string name, params int[] animations)
        {
            var children = animations.Select((a, i) => New("hkbBlenderGeneratorChild", ("m_generator", Clip(a, 0)), ("m_weight", i * 0.5f), ("m_worldFromModelWeight", 1f))).ToArray();
            Bind(children[1], ("weight", 3, 0));
            return New("hkbBlenderGenerator", ("m_name", name), ("m_children", children), ("m_maxCyclicBlendParameter", 1f));
        }

        private object Layers(string name, object generator)
        {
            // DS3's layers have the blending in themselves
            var isOwn = _set.Registry.GetType("hkbEventDrivenBlendingObject") == null;
            var layers = new[] { generator, Clip(2100, 0), Selector("Layer_CMSG", 2101, [0]) }.Select((g, i) =>
            {
                (string, object)[] blending = [("m_weight", 1f), ("m_onEventId", i == 1 ? 1 : -1), ("m_offEventId", i == 1 ? 2 : -1)];
                return New("hkbLayer", [("m_generator", g), ("m_useMotion", i == 0), .. isOwn ? blending : [("m_blendingControlData", New("hkbEventDrivenBlendingObject", blending))]]);
            }).ToArray();
            Bind(layers[2], (isOwn ? "weight" : "blendingControlData/weight", 1, 0));
            return New("hkbLayerGenerator", ("m_name", name), ("m_layers", layers));
        }

        private object Twisted(object generator)
        {
            var look = New("CustomLookAtTwistModifier", ("m_name", "LookAt"), ("m_ModifierID", 3), ("m_enable", true), ("m_twistParam", new[]
            {
                New("CustomLookAtTwistModifier::TwistParam", ("m_startBoneIndex", 1), ("m_endBoneIndex", 2), ("m_onGain", 0.5f)), New("CustomLookAtTwistModifier::TwistParam", ("m_onGain", 0.25f))
            }));
            Bind(look, ("twistParam:0/onGain", 4, 0), ("twistParam:1/offGain", 4, 0), ("enable", 6, 0), ("twistParam:7/onGain", 4, 0));
            var twist = New("hkbTwistModifier", ("m_name", "Twist"), ("m_enable", true), ("m_twistAngle", 10f), ("m_startBoneIndex", 3));
            Bind(twist, ("twistAngle", 3, 0));
            var list = New("hkbModifierList", ("m_name", "Modifiers"), ("m_enable", true), ("m_modifiers", new[] { look, twist }));
            return New("hkbModifierGenerator", ("m_name", "Turn_Modifier"), ("m_modifier", list), ("m_generator", generator));
        }

        private void Bind(object bindable, params (string Path, int Index, int Type)[] bindings) => Set(bindable, "m_variableBindingSet", New("hkbVariableBindingSet",
            ("m_bindings", bindings.Select(b => New("hkbVariableBindingSet::Binding", ("m_memberPath", b.Path), ("m_variableIndex", b.Index), ("m_bitIndex", -1), ("m_bindingType", b.Type))).ToArray()),
            ("m_indexOfBindingToEnable", -1)));

        // ---- objects

        private object New(string identity, params (string Name, object Value)[] fields)
        {
            var type = _set.Registry.GetType(identity) ?? throw new InvalidOperationException($"{profile.Sdk} has no {identity}");
            var made = _set.Instantiate(type).Object;
            foreach (var (name, value) in fields) Set(made, name, value);
            return made;
        }

        /// <summary>Whether the game has it, and the writer can write it (it can't write some of Sekiro's classes).</summary>
        private bool Exists(string identity) => _set.Registry.GetType(identity)?.Hash != null;

        private static bool Has(object made, string name) => made.GetType().GetField(name) != null;

        private static object Get(object of, string name, int index = -1)
        {
            var value = (of.GetType().GetField(name) ?? throw new InvalidOperationException($"{of.GetType().Name} has no {name}")).GetValue(of);
            return index < 0 ? value : ((IList)value)[index];
        }

        private static void Set(object made, string name, object value)
        {
            var field = made.GetType().GetField(name);
            // Some fields are only in some of the games
            if (field == null && name is "m_checkAnimEndSlotNo" or "m_enableScript" or "m_enableTae" or "m_ModifierID" or "m_onActivateScript") return;
            if (field == null) throw new InvalidOperationException($"{made.GetType().FullName} has no {name}");
            if (value is not string && value is IEnumerable items && field.FieldType.IsGenericType)
            {
                var list = (IList)Activator.CreateInstance(field.FieldType);
                foreach (var item in items) list.Add(item);
                field.SetValue(made, list);
            }
            else field.SetValue(made, value == null || field.FieldType.IsInstanceOfType(value) ? value : field.FieldType.IsEnum
                ? Enum.ToObject(field.FieldType, value) : Convert.ChangeType(value, field.FieldType));
        }
    }

    /// <summary>
    /// What the application reads from a file. Objects are called by the number that they have when it goes through the file, which
    /// includes those that are stored in others.
    /// </summary>
    private sealed class Answers
    {
        private readonly ProjectEntry _project;
        private readonly HavokBehaviorSymbols _symbols;
        private readonly List<object> _objects;
        private readonly Dictionary<object, int> _numbers = new(ReferenceEqualityComparer.Instance);
        private readonly Func<Type, FieldInfo[]> _saved;

        public Answers(HavokDocument document, HavokProfile profile, ProjectEntry project)
        {
            _project = project;
            var cache = new HavokPropertyCache { ProfileSource = () => profile };
            var registry = HavokFile.ClassSetFor(profile).Registry;
            _saved = type =>
            {
                var saved = registry.GetType(type) is { } t ? t.Fields.Where(f => !f.NonSerializable).Select(f => "m_" + f.Name).ToHashSet() : [];
                return cache.GetCachedHavokFields(type).Where(f => saved.Contains(f.Name)).ToArray();
            };
            _objects = HavokTreeSearch.FindAll<object>(document.Root, _saved).Where(IsHavok).ToList();
            foreach (var o in _objects) _numbers.Add(o, _numbers.Count);
            _symbols = HavokBehaviorSymbols.Build(document.Root, _saved);
        }

        private static bool IsHavok(object value) => value?.GetType() is { IsClass: true, Name: not "hkPropertyBag" } type &&
            type.Namespace?.StartsWith("Havok.hk", StringComparison.Ordinal) == true;

        private string List(IEnumerable<object> found) => string.Join(",", found.Select(Number));

        private string Number(object found) => found == null ? "-" : _numbers.TryGetValue(found, out var number) ? number.ToString() : "?";

        public object All(Func<HavokDocument> again) => new
        {
            Lists = new[] { List([_symbols.StringData, _symbols.GraphData]), List(_symbols.BindingSets), List(_symbols.Selectors), List(_symbols.Clips), List(_symbols.Modifiers), List(_symbols.BehaviorGraphs) },
            Names = Enum.GetValues<HavokIndexRole>().Select(Names).ToList(),
            Objects = _objects.Select(Describe).ToList(),
            Bindings = Bindings().ToList(),
            Paths = Paths().ToList(),
            BoundTo = Enumerable.Range(-1, 15).SelectMany(i => new[] { false, true }.Select(p => string.Join(" ", _symbols.FindBindingsTo(i, p).Select(f => $"{Number(f.Bindable)}:{Number(f.Binding)}")))).ToList(),
            Variables = Enumerable.Range(-1, 15).Select(i => List([_symbols.GetVariableInfo(i), _symbols.GetVariableBounds(i), _symbols.GetVariableInitialValue(i)])).ToList(),
            // In the order of a set of objects, so sorted
            Events = _symbols.BuildEventUses(_project).Select(uses => uses.OrderBy(u => _numbers[u.Owner]).ThenBy(u => u.Field.Name, StringComparer.Ordinal).Select(u =>
                $"{Number(u.Owner)}.{u.Field.Name} {u.Kind} {List([u.StateMachine, u.FromState])} {u.ToStateId} {HavokBehaviorSymbols.DescribeEventUse(u)}").ToList()).ToList(),
            Copies = Copies(again).ToList()
        };

        /// <summary>
        /// The file with a copy in it of a state, a generator or a transition: with what is shared kept, with the selectors copied
        /// also when they are shared, with all copied, and with all copied as for another file.
        /// </summary>
        private IEnumerable<string> Copies(Func<HavokDocument> again)
        {
            var wanted = _objects.Where(o => o.GetType().Name is "StateInfo" or "TransitionInfo" || HavokBehaviorSymbols.IsOutlineNode(o)).Select(Number).ToList();
            var left = 96;
            foreach (var number in wanted.Where((_, i) => i % Math.Max(1, wanted.Count / 24) == 0))
            foreach (var mode in new[] { "shared", "selectors", "all", "other" })
            {
                if (left-- <= 0) yield break;
                var document = again();
                var objects = HavokTreeSearch.FindAll<object>(document.Root, _saved).Where(IsHavok).ToList();
                var symbols = HavokBehaviorSymbols.Build(document.Root, _saved);
                var original = objects[int.Parse(number)];
                var selectors = new HashSet<object>(symbols.Selectors, ReferenceEqualityComparer.Instance);
                var copy = mode switch
                {
                    "other" => HavokBehaviorCloner.CloneAll(original, out _),
                    "selectors" => HavokBehaviorCloner.Clone(original, symbols, true, selectors, out _),
                    _ => HavokBehaviorCloner.Clone(original, symbols, mode == "shared")
                };
                // A transition goes to the end of its list, and all else to the objects that the file begins with
                if (original.GetType().Name == "TransitionInfo") ((IList)HavokBehaviorSymbols.GetValue(symbols.GetParents(original)[0], "m_transitions")).Add(copy);
                else
                {
                    var variants = (IList)HavokBehaviorSymbols.GetValue(document.Root, "m_namedVariants");
                    var variant = HavokBehaviorCloner.Clone(variants[0], symbols, true);
                    HavokBehaviorSymbols.GetField(variant.GetType(), "m_variant").SetValue(variant, copy);
                    variants.Add(variant);
                }

                yield return $"{number} {mode} {Hash(HavokFile.Write(document))}";
            }
        }

        private static string Hash(byte[] data)
        {
            var hash = 2166136261;
            foreach (var b in data) hash = (hash ^ b) * 16777619;
            return hash.ToString("x8");
        }

        /// <summary>Each name with its occurrence, and where the first four copies of it are looked up.</summary>
        private List<string> Names(HavokIndexRole role)
        {
            var names = _symbols.GetNames(role);
            return names == null ? null : Enumerable.Range(-1, names.Count + 2).Select(i =>
            {
                var name = HavokBehaviorSymbols.GetName(names, i);
                return $"{name ?? "null"}|{HavokBehaviorSymbols.OccurrenceOf(names, i)}|{string.Join(",", Enumerable.Range(0, 4).Select(o => HavokBehaviorSymbols.IndexOfName(names, name, o)))}";
            }).ToList();
        }

        private string Describe(object o)
        {
            var states = o.GetType().Name == "hkbStateMachine"
                ? string.Join(",", HavokBehaviorSymbols.GetStates(o).Select(s => $"{s.StateId}={s.Name}")) + ";" +
                    string.Join(",", Enumerable.Range(-1, 8).Select(id => HavokBehaviorSymbols.GetStateName(o, id) ?? "-")) + ";" + List(Enumerable.Range(-1, 8).Select(id => HavokBehaviorSymbols.FindState(o, id)))
                : "";
            var isNode = HavokBehaviorSymbols.IsOutlineNode(o);
            return string.Join("|", List(_symbols.GetParents(o)), Number(_symbols.FindOwningStateMachine(o)), Number(_symbols.FindOwningState(o)), Number(_symbols.FindOutlineNode(o)),
                isNode ? List(_symbols.GetOutlineChildren(o)) : "-", isNode ? List(_symbols.GetOutlinePath(o).Where(HavokBehaviorSymbols.IsOutlineNode).OrderBy(p => _numbers[p])) : "-",
                HavokBehaviorSymbols.GetOutlineTag(o), isNode ? HavokBehaviorSymbols.GetOutlineLabel(o) : "", HavokBehaviorSymbols.GetLabel(o), states);
        }

        /// <summary>All fields that a binding drives, also as an element of a list.</summary>
        private IEnumerable<string> Bindings() =>
            from o in _objects
            from field in _saved(o.GetType())
            from index in Enumerable.Range(-1, 5)
            let binding = _symbols.FindBinding(o, field.Name, index)
            where binding != null
            select $"{Number(o)}.{field.Name}:{index} {Number(binding)}";

        /// <summary>Whether each binding leads to a field, and some made up ones.</summary>
        private IEnumerable<string> Paths()
        {
            var left = 12;
            foreach (var set in _symbols.BindingSets)
            foreach (var bindable in _symbols.GetParents(set))
            {
                var paths = HavokBehaviorSymbols.GetBindings(set).Cast<object>().Select(HavokBehaviorSymbols.GetMemberPath).Concat(left-- <= 0 ? [] : (string[])
                    ["", "name", "NAME", "name/x", "variableBindingSet/bindings:0", "variableBindingSet/bindings:0/memberPath/length", "generators", "generators:0/name", "generators:1/name", "generators:-1", "generators:x", "a/b", "name:0:1", "generators: 0 ", "generators:+0"]);
                foreach (var path in paths)
                {
                    var found = HavokBehaviorSymbols.TryResolveMemberPath(bindable, path, out var reason);
                    yield return $"{Number(bindable)} {path}|{(found ? "ok" : reason)}";
                }
            }
        }
    }
}
