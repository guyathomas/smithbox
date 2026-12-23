using System.Collections;
using System.Globalization;
using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using SoulsFormats;
using static SoulsFormats.FXR1;

namespace Smithbox.Parity.Generators;

/// <summary>
/// Effects of DS1, DS1R and BB. None of the games' files can be here, so these are made up, with every type of object
/// and any values. Each has the values C# reads from it, and what C# writes after a few changes to the file.
/// </summary>
public class Fxr1Fixtures : IFixtureGenerator
{
    public string Crate => "sb-fx";

    private static readonly (string Name, int Version, bool Wide, bool BigEndian)[] Layouts =
    [
        ("ds1", 1, false, false),
        ("ds1_be", 1, false, true),
        ("ds1r", 1, true, false),
        ("ds1r_be", 1, true, true),
        ("bb", 2, true, false),
        ("bb_narrow", 2, false, false),
    ];

    private static readonly Type[] NodeTypes = Subclasses(typeof(FXNode));
    private static readonly Type[] FieldTypes = Subclasses(typeof(FXField));
    private static readonly Type[] ActionTypes = Subclasses(typeof(FXActionData));
    private static readonly Type[] ModifierTypes = Subclasses(typeof(FXModifier));

    private readonly Dictionary<string, JsonNode> _values = [];
    private Fixtures _fixtures;
    private Random _random;

    // The file being made
    private bool _v2;
    private List<FXNode> _nodes;
    private List<FXContainer> _containers;
    private int _depth;

    private static Type[] Subclasses(Type type) => type.Assembly.GetTypes()
        .Where(t => t.IsSubclassOf(type) && !t.IsAbstract && !t.Name.EndsWith("Ref"))
        .OrderBy(t => t.Name, StringComparer.Ordinal).ToArray();

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        foreach (var layout in Layouts)
        {
            FXR1 New(string name)
            {
                _random = new Random(name.Aggregate(layout.Version, (hash, c) => hash * 31 + c));
                _v2 = layout.Version == 2;
                _nodes = [];
                _containers = [];
                _depth = 0;
                return new FXR1
                {
                    Version = layout.Version,
                    Wide = layout.Wide,
                    BigEndian = layout.BigEndian,
                    Unk1 = _random.Next(),
                    Unk2 = _random.Next(),
                };
            }

            var name = $"fxr1/{layout.Name}";
            Write($"{name}_empty", New("empty"));

            var small = New("small");
            small.RootFXNode = Root(1);
            Write($"{name}_small", small);

            var bare = New("bare");
            bare.RootFXNode = new FXNode.EffectCreateNode134 { Nodes = [] };
            Write($"{name}_bare", bare);

            var nodes = New("nodes");
            nodes.RootFXNode = EveryNode();
            Write($"{name}_nodes", nodes);

            if (!_v2)
            {
                var actions = New("actions");
                actions.RootFXNode = EveryAction();
                Write($"{name}_actions", actions);
            }
            else
            {
                var types = New("types");
                types.RootFXNode = EveryActionType();
                Write($"{name}_types", types);
            }

            for (int i = 0; i < 3; i++)
            {
                var graph = New($"graph{i}");
                graph.RootFXNode = Graph(i);
                Write($"{name}_graph{i}", graph);
            }

            if (layout.Wide)
            {
                var garbage = New("garbage");
                garbage.RootFXNode = Graph(1);
                // The one value the first can have: any other makes the file look narrow
                Garbage(garbage)[0xC] = 0xCDCDCDCD;
                for (long at = 0x30; at < garbage.Write().Length; at += 4)
                    if (_random.Next(2) == 0)
                        Garbage(garbage)[at] = _v2 ? (uint)_random.Next() : 0xCDCDCDCD;
                Write($"{name}_garbage", garbage);
            }
        }
        Loops();
        Shared();
        Damaged();
        Unusual();
    }

    #region Made-up effects

    private float Single() => _random.Next(8) switch
    {
        0 => 0,
        1 => -0.0f,
        2 => 1,
        3 => float.MaxValue,
        4 => float.Epsilon,
        _ => (float)(_random.NextDouble() * 200 - 100),
    };

    private int Int32() => _random.Next(4) == 0 ? _random.Next(int.MinValue, int.MaxValue) : _random.Next(-1, 200);

    /// <summary>A value for a field of this type. Objects are sometimes ones that were made before.</summary>
    private object Value(Type type)
    {
        if (type == typeof(int)) return Int32();
        if (type == typeof(short)) return (short)_random.Next(short.MinValue, short.MaxValue + 1);
        if (type == typeof(byte)) return (byte)_random.Next(256);
        if (type == typeof(float)) return Single();
        if (type == typeof(float[])) return Enumerable.Range(0, 8).Select(_ => Single()).ToArray();
        if (type == typeof(FXField)) return Make(FieldTypes[_random.Next(FieldTypes.Length)]);
        if (type == typeof(DS1RExtraNodes)) return Make(type);
        if (type == typeof(FXNode)) return Node();
        if (type == typeof(FXContainer)) return Container();
        if (type == typeof(List<FXNode>)) return Enumerable.Range(0, _random.Next(4)).Select(_ => Node()).ToList();
        if (type == typeof(List<FXState>)) return new List<FXState>();
        if (type.IsGenericType && type.GetGenericTypeDefinition() == typeof(List<>))
        {
            var list = (IList)Activator.CreateInstance(type);
            for (int i = _random.Next(5); i > 0; i--)
            {
                var item = type.GetGenericArguments()[0];
                list.Add(item == typeof(int) ? Int32() : Make(item));
            }
            return list;
        }
        throw new NotSupportedException(type.Name);
    }

    private object Make(Type type)
    {
        var made = Activator.CreateInstance(type);
        // Those that stand for several ids
        int id = made switch
        {
            FXNode.ContainerNode => _random.Next(141, 149),
            FXNode.RangedFloat3SequenceNode => _random.Next(149, 151),
            FXNode.RangedColor3SequenceNode => _random.Next(151, 153),
            _ => 0,
        };
        foreach (var property in type.GetProperties().Where(p => p.CanWrite))
            property.SetValue(made, Value(property.PropertyType));
        foreach (var field in type.GetFields(BindingFlags.Public | BindingFlags.Instance))
        {
            if (field.Name is "XID" or "ParentContainer" || field.Name == "V2Node")
                continue;
            field.SetValue(made, field.Name == "NodeType" ? id
                : field.FieldType == typeof(List<ResourceEntry>) ? Resources()
                : Value(field.FieldType));
        }
        return made;
    }

    private List<ResourceEntry> Resources() =>
        Enumerable.Range(0, _random.Next(4)).Select(_ => (ResourceEntry)Make(typeof(ResourceEntry))).ToList();

    private FXNode Node()
    {
        if (_nodes.Count > 0 && _random.Next(6) == 0)
            return _nodes[_random.Next(_nodes.Count)];
        if (_random.Next(12) == 0)
            return null;
        FXNode node;
        do
            node = Node(NodeTypes[_random.Next(NodeTypes.Length)]);
        while (node == null);
        return node;
    }

    /// <summary>Null if it would be nested too deep, or can only be a root.</summary>
    private FXNode Node(Type type)
    {
        var nests = type.GetFields().Any(f => f.FieldType == typeof(FXNode) || f.FieldType == typeof(FXContainer) || f.FieldType == typeof(List<FXNode>));
        if (type == typeof(FXNode.EffectCreateNode133) || type == typeof(FXNode.EffectCreateNode134) || nests && _depth > 3)
            return null;
        _depth++;
        var node = (FXNode)Make(type);
        _depth--;
        _nodes.Add(node);
        return node;
    }

    private FXContainer Container(params FXNode[] nodes)
    {
        if (nodes.Length == 0 && _containers.Count > 0 && _random.Next(8) == 0)
            return _containers[_random.Next(_containers.Count)];
        var container = new FXContainer { FXNodes = nodes.ToList() };
        // Before it is filled, so it can be a part of itself
        _containers.Add(container);
        if (nodes.Length == 0)
            container.FXNodes.AddRange((List<FXNode>)Value(typeof(List<FXNode>)));
        if (_v2)
        {
            container.V2Count2 = _random.Next(3) == 0 ? _random.Next(container.FXNodes.Count + 1) : -1;
            container.V2Unk10 = Int32();
            container.V2Unk14 = Int32();
            if (_random.Next(3) > 0)
            {
                var record = new FXRecord { Data = new byte[_random.Next(2) == 0 ? 8 : 48] };
                _random.NextBytes(record.Data);
                BitConverter.TryWriteBytes(record.Data, record.Data.Length == 8 ? 0 : 1);
                container.Record = record;
            }
        }
        else
        {
            container.UnkFlag1 = (byte)_random.Next(256);
            container.UnkFlag2 = (byte)_random.Next(256);
            container.UnkFlag3 = (byte)_random.Next(256);
            if (_random.Next(4) == 0)
                container.ActionData = (FXActionData)Make(ActionTypes[_random.Next(ActionTypes.Length)]);
            if (_random.Next(2) == 0)
                container.Modifier = (FXModifier)Make(ModifierTypes[_random.Next(ModifierTypes.Length)]);
        }
        return container;
    }

    private FXNode.EffectCreateNode133 Root(int stateCount)
    {
        var root = new FXNode.EffectCreateNode133
        {
            EffectID = Int32(),
            Container1 = Container(),
            States = Enumerable.Range(0, stateCount).Select(_ => new FXState { Actions = [], Transitions = [] }).ToList(),
        };
        if (_v2)
        {
            (root.V2Unk10, root.V2Unk18, root.V2Unk20) = (Int32(), Int32(), Int32());
            if (_random.Next(5) > 0)
            {
                var inner = new FXNode.ContainerNode { NodeType = 142, Unk = Int32(), Container = Container() };
                root.V2Node = new FXNode.ContainerNode { NodeType = 141, Unk = Int32(), Container = Container(inner) };
                // So other nodes can refer to it too
                _nodes.Add(root.V2Node);
            }
        }
        else
        {
            root.Unk = Int32();
            root.Container2 = Container();
        }
        return root;
    }

    private static readonly int[] V2ActionTypes = [20, 27, 43, 59, 10000, 10600, 36, 130];

    private FXAction Action() => new()
    {
        ActionType = _v2 ? V2ActionTypes[_random.Next(V2ActionTypes.Length)] : Int32(),
        Container = Container(),
    };

    /// <summary>Several states, or several effects in one, that share objects.</summary>
    private FXNode Graph(int rootCount)
    {
        var roots = Enumerable.Range(0, Math.Max(1, rootCount)).Select(_ => Root(_random.Next(1, 5))).ToList();
        var states = roots.SelectMany(r => r.States).ToList();
        foreach (var root in roots)
        {
            foreach (var state in root.States)
            {
                for (int i = _random.Next(4); i > 0; i--)
                    state.Actions.Add(Action());
                for (int i = _random.Next(4); i > 0; i--)
                {
                    state.Transitions.Add(new FXTransition
                    {
                        TargetState = _random.Next(5) == 0 ? null : states[_random.Next(states.Count)],
                        EvaluatorNode = Node(),
                    });
                }
            }
        }
        if (rootCount == 0)
            return roots[0];
        var nodes = roots.Cast<FXNode>().ToList();
        nodes.Insert(_random.Next(nodes.Count), null);
        nodes.Add(roots[0]);
        nodes.Add(Node(typeof(FXNode.IntNode)));
        return new FXNode.EffectCreateNode134 { EffectID = Int32(), Unk = Int32(), Nodes = nodes };
    }

    /// <summary>Each type of node as an action's value, and as a condition.</summary>
    private FXNode EveryNode()
    {
        FXNode[] Every() => NodeTypes.Where(t => t.Name is not ("EffectCreateNode133" or "EffectCreateNode134")).Select(Node).ToArray();
        var root = Root(2);
        root.States[0].Actions.Add(new FXAction { ActionType = 27, Container = Container(Every()) });
        root.States[0].Actions.Add(new FXAction { ActionType = 1, Container = Container(Every()) });
        foreach (var node in Every())
            root.States[1].Transitions.Add(new FXTransition { TargetState = root.States[0], EvaluatorNode = node });
        return root;
    }

    /// <summary>
    /// Each type of action v2 files pack the nodes of, and those that have ids next to one. Nothing has to be aligned to
    /// 16 bytes here but the list the header leads to.
    /// </summary>
    private static FXNode EveryActionType()
    {
        FXContainer Of(params FXNode[] nodes) => new() { FXNodes = nodes.ToList() };
        FXNode Number(int value) => new FXNode.IntNode { Value = value };
        FXNode Call(int type, FXContainer container) => new FXNode.ActionCallNode { ActionType = type, Container = container };
        // The first call decides whether the nodes are packed
        var (packed, unpacked) = (Of(Number(1000)), Of(Number(1001)));
        int[] types = [.. Enumerable.Range(-1, 130), .. Enumerable.Range(9999, 11), .. Enumerable.Range(10199, 3), .. Enumerable.Range(10299, 4), .. Enumerable.Range(10599, 3)];
        var actions = types.Select(type => new FXAction { ActionType = type, Container = Of(Number(type)) });
        return new FXNode.EffectCreateNode133
        {
            Container1 = Of(Call(27, packed), Call(1, packed), Call(1, unpacked), Call(27, unpacked), new FXNode.EffectCallNode { Container = Of(Call(27, Of(Number(1002)))) }),
            States = [new FXState { Actions = actions.ToList(), Transitions = [] }],
            V2Node = new FXNode.ContainerNode { NodeType = 141, Container = Of(Call(27, Of(Number(1003)))) },
        };
    }

    /// <summary>Each type of action data, twice, with the second one in two containers. And each type of modifier.</summary>
    private FXNode EveryAction()
    {
        var root = Root(3);
        for (int i = 0; i < Math.Max(ActionTypes.Length, ModifierTypes.Length); i++)
        {
            for (int j = 0; j < 3; j++)
            {
                root.States[j].Actions.Add(new FXAction
                {
                    ActionType = i,
                    Container = new FXContainer
                    {
                        FXNodes = [],
                        ActionData = j == 2 ? root.States[1].Actions[i].Container.ActionData
                            : i < ActionTypes.Length ? (FXActionData)Make(ActionTypes[i]) : null,
                        Modifier = i < ModifierTypes.Length ? (FXModifier)Make(ModifierTypes[i]) : null,
                    },
                });
            }
        }
        return root;
    }

    #endregion

    #region Values

    private static Dictionary<long, uint> Garbage(FXR1 file) =>
        (Dictionary<long, uint>)typeof(FXR1).GetProperty("Garbage", BindingFlags.NonPublic | BindingFlags.Instance).GetValue(file);

    /// <summary>The records in the order they are read in: they are in none of the file's lists.</summary>
    private static List<FXRecord> Records(FXR1 file)
    {
        var seen = new HashSet<object>(ReferenceEqualityComparer.Instance);
        var records = new List<FXRecord>();
        void Visit(object value)
        {
            if (value is IList list and not (IList<int> or IList<float> or IList<byte>))
            {
                foreach (var item in list)
                    Visit(item);
            }
            else if (value is XIDable && seen.Add(value))
            {
                if (value is FXRecord record)
                    records.Add(record);
                foreach (var field in value.GetType().GetFields(BindingFlags.Public | BindingFlags.Instance).OrderBy(f => f.MetadataToken))
                    Visit(field.GetValue(value));
            }
        }
        Visit(file.RootFXNode);
        return records;
    }

    /// <summary>The file with each reference as an index in the list of its kind.</summary>
    private static JsonNode Dump(FXR1 file)
    {
        var records = Records(file);
        JsonNode Index<T>(List<T> list, T item) where T : class =>
            item == null ? null : list.FindIndex(i => ReferenceEquals(i, item)) is >= 0 and var i ? i : throw new Exception("Not in the file's lists");

        JsonNode Value(object value) => value switch
        {
            null => null,
            FXNode v => Index(file.AllFXNodes, v),
            FXContainer v => Index(file.AllFXContainers, v),
            FXState v => Index(file.AllStates, v),
            FXTransition v => Index(file.AllTransitions, v),
            FXAction v => Index(file.AllFXActions, v),
            FXActionData v => Index(file.AllFXActionDatas, v),
            FXModifier v => Index(file.AllModifiers, v),
            FXRecord v => Index(records, v),
            FXField v => Named(v, Fields(v)),
            IEnumerable v => new JsonArray(v.Cast<object>().Select(Value).ToArray()),
            byte or short or int or uint or float or bool => JsonSerializer.SerializeToNode(value),
            _ => Fields(value),
        };
        JsonNode Named(object value, JsonNode data) => new JsonObject { [value.GetType().Name] = data };
        JsonObject Fields(object value)
        {
            var fields = new JsonObject();
            foreach (var property in value.GetType().GetProperties().Where(p => p.CanWrite))
                fields[property.Name] = Value(property.GetValue(value));
            foreach (var field in value.GetType().GetFields(BindingFlags.Public | BindingFlags.Instance))
                // One of them is never read or written
                if (field.Name != "XID" && (field.DeclaringType, field.Name) != (typeof(FXActionData.ClusterAppearanceBillboardActionData71), "Unk6"))
                    fields[field.Name == "FXNodes" ? "Nodes" : field.Name] = Value(field.GetValue(value));
            return fields;
        }
        JsonNode Data(FXActionData value)
        {
            var fields = Fields(value);
            fields.Remove("ParentContainer");
            fields.Remove("Resources");
            return new JsonObject
            {
                ["ParentContainer"] = Value(value.ParentContainer),
                ["Resources"] = Value(value.Resources),
                ["Data"] = Named(value, fields),
            };
        }
        JsonNode List<T>(IEnumerable<T> list, Func<T, JsonNode> dump) => new JsonArray(list.Select(dump).ToArray());

        var garbage = new JsonObject();
        foreach (var (at, value) in Garbage(file))
            garbage[at.ToString(CultureInfo.InvariantCulture)] = value;
        return new JsonObject
        {
            ["Version"] = file.Version,
            ["BigEndian"] = file.BigEndian,
            ["Wide"] = file.Wide,
            ["Unk1"] = file.Unk1,
            ["Unk2"] = file.Unk2,
            ["Root"] = Value(file.RootFXNode),
            ["Nodes"] = List(file.AllFXNodes, n => Named(n, Fields(n))),
            ["Containers"] = List(file.AllFXContainers, Fields),
            ["States"] = List(file.AllStates, Fields),
            ["Transitions"] = List(file.AllTransitions, Fields),
            ["Actions"] = List(file.AllFXActions, Fields),
            ["ActionData"] = List(file.AllFXActionDatas, Data),
            ["Modifiers"] = List(file.AllModifiers, m => Named(m, Fields(m))),
            ["Records"] = List(records, Fields),
            ["Garbage"] = garbage,
        };
    }

    #endregion

    /// <summary>What a file is changed to before it is written, by reading it anew.</summary>
    private static readonly (string Name, Action<FXR1> Change)[] Changes =
    [
        ("big_endian", f => f.BigEndian ^= true),
        ("wide", f => f.Wide ^= true),
        ("version", f => f.Version = 3 - f.Version),
        ("unpacked", f => f.AllFXContainers.ForEach(c => c.V2PackedRead = -1)),
        ("no_garbage", f => Garbage(f).Clear()),
        ("first_state", f => f.AllStates.ForEach(s => { if (s.Transitions.Count > 0) s.Transitions.RemoveAt(0); })),
        ("action_types", f => f.AllFXActions.ForEach(a => a.ActionType = a.ActionType == 27 ? 1 : 27)),
    ];

    private void Write(string name, FXR1 file)
    {
        var bytes = file.Write();
        _fixtures.Bytes($"{name}.bin", bytes);
        var read = FXR1.Read(bytes);
        // Data in two containers can be read twice (see Loops), and then one of the two is in no list
        var isListed = read.AllFXContainers.TrueForAll(c => c.ActionData == null || read.AllFXActionDatas.Contains(c.ActionData));
        var value = isListed ? Dump(read) : null;
        if (value != null && name.Contains("_be_"))
        {
            // The same as the little-endian file has, so only that one is kept
            var twin = name.Replace("_be_", "_");
            value["BigEndian"] = false;
            if (!JsonNode.DeepEquals(value, _values[twin]))
                throw new InvalidDataException($"{name} has other values than {twin}");
            value = Path.GetFileName(twin);
        }
        else if (value != null)
        {
            _values[name] = value.DeepClone();
        }
        var written = read.Write();
        if (!written.AsSpan().SequenceEqual(bytes))
            _fixtures.Bytes($"{name}.written", written);

        var changed = new JsonObject();
        foreach (var (change, apply) in Changes)
        {
            var other = FXR1.Read(bytes);
            apply(other);
            changed[change] = Written(other);
        }
        var json = new JsonObject { ["matches"] = FXR1.Is(bytes), ["changed"] = changed, ["value"] = value };
        _fixtures.Bytes($"{name}.json", Encoding.UTF8.GetBytes(json.ToJsonString() + "\n"));
    }

    private static string Written(FXR1 file)
    {
        byte[] bytes;
        try
        {
            bytes = file.Write();
        }
        catch (Exception)
        {
            return "unwritable";
        }
        uint hash = 2166136261;
        foreach (var b in bytes)
            hash = (hash ^ b) * 16777619;
        return hash.ToString("X8");
    }

    #region Files C# doesn't write

    private static int OffsetOf(XIDable thing) => int.Parse(thing.XID[(thing.XID.IndexOf("0x", StringComparison.Ordinal) + 2)..], NumberStyles.HexNumber);

    /// <summary>
    /// Two containers with the same list, where one is reached from the other, and action data whose parent is a container
    /// that has not been read yet. C# loses a node in the first, and reads the data twice in the second.
    /// </summary>
    private void Loops()
    {
        foreach (var wide in new[] { false, true })
        {
            var layout = wide ? "ds1r" : "ds1";
            _random = new Random(1);
            _v2 = false;
            _nodes = [];
            _containers = [];
            FXNode Number(int value) => new FXNode.IntNode { Value = value };
            FXContainer Plain(params FXNode[] nodes) => new() { FXNodes = nodes.ToList() };
            FXR1 File(params FXContainer[] containers) => new()
            {
                Wide = wide,
                RootFXNode = new FXNode.EffectCreateNode133
                {
                    Container1 = Plain(),
                    Container2 = Plain(),
                    States = [new FXState { Transitions = [], Actions = containers.Select(c => new FXAction { Container = c }).ToList() }],
                },
            };
            void Copy(byte[] bytes, int from, int to) => bytes.AsSpan(from, 4).CopyTo(bytes.AsSpan(to));

            var inner = Plain(Number(1), Number(2));
            var bytes = File(Plain(new FXNode.EffectCallNode { Container = inner }, Number(3))).Write();
            var containers = FXR1.Read(bytes).AllFXContainers;
            int At(int count, int first) => OffsetOf(containers.Single(c => c.FXNodes.Count == count && c.FXNodes[0] is FXNode.EffectCallNode == (first == 1)));
            Copy(bytes, At(2, 1), At(2, 0));
            Both($"{layout}_loop", bytes);

            var data = (FXActionData)Make(ActionTypes[1]);
            // The third container has the data that was read as a part of the second one
            bytes = File(new FXContainer { FXNodes = [], ActionData = data }, new FXContainer { FXNodes = [Number(1)], ActionData = data }, new FXContainer { FXNodes = [], ActionData = data }).Write();
            var read = FXR1.Read(bytes);
            // The parent is after the header, at 0x14 (narrow) or 0x20 (wide)
            BitConverter.TryWriteBytes(bytes.AsSpan(OffsetOf(read.AllFXActionDatas[0]) + (wide ? 0x20 : 0x14)), OffsetOf(read.AllFXActions[1].Container));
            Both($"{layout}_twice", bytes);
        }
    }

    /// <summary>
    /// Two states with the same list of actions, whose container is called too. C# writes that container three times, and
    /// what refers to it gets the offset of the one that is written by itself or, if there is none, of the first.
    /// </summary>
    private void Shared()
    {
        foreach (var (name, version, wide, _) in Layouts.Where(l => !l.BigEndian))
        {
            foreach (var isCalled in new[] { false, true })
            {
                _random = new Random(2);
                _v2 = version == 2;
                FXContainer Of(params FXNode[] nodes) => new() { FXNodes = nodes.ToList() };
                FXState Doing(params FXContainer[] containers) =>
                    new() { Transitions = [], Actions = containers.Select(c => new FXAction { ActionType = 27, Container = c }).ToList() };

                var shared = Of(new FXNode.IntNode { Value = 1 });
                if (!_v2)
                    shared.ActionData = (FXActionData)Make(ActionTypes[1]);
                var file = new FXR1
                {
                    Version = version,
                    Wide = wide,
                    RootFXNode = new FXNode.EffectCreateNode133
                    {
                        Container1 = Of(new FXNode.EffectCallNode { Container = Of() }),
                        Container2 = Of(),
                        States = [Doing(shared), Doing(Of())],
                    },
                };
                var bytes = file.Write();
                var read = FXR1.Read(bytes);
                int size = wide ? 8 : 4;
                bytes.AsSpan(OffsetOf(read.AllStates[0]) + size, 4).CopyTo(bytes.AsSpan(OffsetOf(read.AllStates[1]) + size));
                if (isCalled)
                {
                    var call = read.AllFXNodes.OfType<FXNode.EffectCallNode>().Single();
                    BitConverter.TryWriteBytes(bytes.AsSpan(OffsetOf(call) + 2 * size), OffsetOf(read.AllFXActions[0].Container));
                }
                Both($"{name}_{(isCalled ? "called" : "shared")}", bytes);
            }
        }
    }

    private void Both(string name, byte[] file)
    {
        _fixtures.Bytes($"fxr1/{name}.bin", file);
        _fixtures.Bytes($"fxr1/{name}.written", FXR1.Read(file).Write());
    }

    /// <summary>
    /// What C# makes of files that are cut short, or have a byte changed, or an offset replaced with another one of the
    /// file: whether it can read them, and a hash of what it writes then. The lenient ones are read with the "Ignore
    /// asserts" setting on.
    /// </summary>
    private void Damaged()
    {
        // Lists get the capacity a damaged count says, which could be all the memory there is.
        // Running out counts as unreadable: such a file ends before its list does.
        AppContext.SetData("GCHeapHardLimit", 1UL << 30);
        GC.RefreshMemoryLimit();
        _random = new Random(7);

        var text = new StringBuilder();
        foreach (var path in Directory.GetFiles(Path.Join(_fixtures.Directory, "fxr1"), "*.bin").Order(StringComparer.Ordinal))
        {
            var bytes = File.ReadAllBytes(path);
            text.Append($">{Path.GetFileNameWithoutExtension(path)}\n");
            var file = FXR1.Read(bytes);
            int table = BitConverter.ToInt32(bytes, file.Wide ? 0x10 : 0xC);
            int count = BitConverter.ToInt32(bytes, file.Wide ? 0x14 : 0x10);
            if (file.BigEndian)
                (table, count) = (System.Buffers.Binary.BinaryPrimitives.ReverseEndianness(table), System.Buffers.Binary.BinaryPrimitives.ReverseEndianness(count));
            int Pointer()
            {
                int at = BitConverter.ToInt32(bytes, table + _random.Next(count) * (file.Wide ? 8 : 4));
                return file.BigEndian ? System.Buffers.Binary.BinaryPrimitives.ReverseEndianness(at) : at;
            }

            for (int i = 0; i < 90; i++)
            {
                var damaged = bytes.ToArray();
                string change;
                if (i % 9 == 0)
                {
                    int length = _random.Next(bytes.Length);
                    damaged = damaged[..length];
                    change = $"cut {length:X}";
                }
                else if (i % 3 == 0 && count > 0)
                {
                    var (from, to) = (Pointer(), Pointer());
                    bytes.AsSpan(from, 4).CopyTo(damaged.AsSpan(to));
                    change = $"copy {to:X} {from:X}";
                }
                else
                {
                    int position = _random.Next(bytes.Length);
                    byte old = bytes[position];
                    byte value = _random.Next(6) switch
                    {
                        0 => 0,
                        1 => 1,
                        2 => 0xFF,
                        3 => (byte)(old + 4),
                        4 => (byte)(old ^ 1 << _random.Next(8)),
                        _ => (byte)_random.Next(256),
                    };
                    damaged[position] = value;
                    change = $"set {position:X} {value:X}";
                }
                var lenient = i % 5 == 4;
                BinaryReaderEx.IgnoreAsserts = lenient;
                string outcome;
                try
                {
                    outcome = Written(FXR1.Read(damaged));
                }
                catch (Exception)
                {
                    outcome = "unreadable";
                }
                BinaryReaderEx.IgnoreAsserts = false;
                text.Append($"{outcome}{(lenient ? " lenient" : "")} {change}\n");
            }
        }
        _fixtures.Bytes("fxr1_damaged.txt", Encoding.ASCII.GetBytes(text.ToString()));
    }

    #endregion

    #region Unusual effects

    /// <summary>What an unusual effect is changed to: objects are moved to places they are never in.</summary>
    private static readonly (string Name, Action<FXR1> Change)[] Moves =
    [
        ("none", f => { }),
        ("big_endian", f => f.BigEndian ^= true),
        ("wide", f => f.Wide ^= true),
        ("version", f => f.Version = 3 - f.Version),
        ("unpacked", f => f.AllFXContainers.ForEach(c => c.V2PackedRead = -1)),
        ("packed", f => f.AllFXContainers.ForEach(c => c.V2PackedRead = 2)),
        ("last_root", f => f.RootFXNode = f.AllFXNodes[^1]),
        ("no_root", f => f.RootFXNode = null),
        ("reversed", f =>
        {
            f.AllFXContainers.ForEach(c => c.FXNodes.Reverse());
            f.AllStates.ForEach(s => { s.Actions.Reverse(); s.Transitions.Reverse(); });
        }),
        ("one_v2_node", f => Roots(f).ForEach(r => r.V2Node = f.AllFXNodes[^1])),
        ("v2_nodes", f => Roots(f).Select((r, i) => r.V2Node = f.AllFXNodes[i]).ToList()),
        ("all_states", f => Roots(f).ForEach(r => r.States = f.AllStates.ToList())),
    ];

    private static List<FXNode.EffectCreateNode133> Roots(FXR1 file) => file.AllFXNodes.OfType<FXNode.EffectCreateNode133>().ToList();

    /// <summary>
    /// Any object refers to any other of the right kind: roots in containers and conditions, roots that share states or
    /// a container node, a container node that leads to its own root. Only what C# writes for each change is kept.
    /// </summary>
    private void Unusual()
    {
        var text = new StringBuilder();
        void Add(string name, FXR1 file)
        {
            var bytes = file.Write();
            _fixtures.Bytes($"fxr1_unusual/{name}.bin", bytes);
            foreach (var (change, apply) in Moves)
            {
                var other = FXR1.Read(bytes);
                apply(other);
                text.Append($"{name} {change} {Written(other)}\n");
            }
        }

        foreach (var (name, version, wide, bigEndian) in Layouts)
        {
            for (int i = 0; i < 5; i++)
            {
                _random = new Random(100 * version + i);
                _v2 = version == 2;
                Add($"{name}_{i}", new FXR1 { Version = version, Wide = wide, BigEndian = bigEndian, RootFXNode = Tangle() });
            }
            if (version == 1)
                continue;
            FXContainer Of(params FXNode[] nodes) => new() { FXNodes = nodes.ToList() };
            var root = new FXNode.EffectCreateNode133 { Container1 = Of(new FXNode.IntNode()), States = [] };
            root.V2Node = new FXNode.ContainerNode { NodeType = 141, Container = Of(root) };
            var outer = new FXNode.EffectCreateNode133 { Container1 = Of(root.V2Node), States = [] };
            Add($"{name}_root_in_own_node", new FXR1 { Version = 2, Wide = wide, RootFXNode = outer });
        }
        _fixtures.Bytes("fxr1_unusual.txt", Encoding.ASCII.GetBytes(text.ToString()));
    }

    private FXNode Tangle()
    {
        _nodes = [];
        _containers = [];
        // So nothing that is made has more in it: all of it is linked below
        _depth = 9;
        T Pick<T>(List<T> list) => list[_random.Next(list.Count)];
        T Maybe<T>(List<T> list) where T : class => _random.Next(6) == 0 ? null : Pick(list);
        List<T> Some<T>(List<T> list) where T : class => Enumerable.Range(0, _random.Next(4)).Select(_ => Pick(list)).ToList();
        List<T> Many<T>(int count, Func<T> make) => Enumerable.Range(0, count).Select(_ => make()).ToList();

        var linked = NodeTypes.Where(t => t.GetFields().Any(f => f.FieldType == typeof(FXNode) || f.FieldType == typeof(FXContainer))).ToArray();
        var nodes = Many(14, () => (FXNode)Make(_random.Next(4) switch
        {
            0 => NodeTypes[_random.Next(NodeTypes.Length)],
            1 => typeof(FXNode.EffectCreateNode133),
            2 when _v2 => typeof(FXNode.ContainerNode),
            _ => linked[_random.Next(linked.Length)],
        }));
        // Not equal to themselves, and the bits must still be kept
        nodes.Add(new FXNode.Float2Node { X = BitConverter.UInt32BitsToSingle(0x7FA00001), Y = BitConverter.UInt32BitsToSingle(0xFFC12345) });
        var containers = Many(8, () => Container());
        var actions = Many(5, () => new FXAction { ActionType = V2ActionTypes[_random.Next(V2ActionTypes.Length)], Container = Pick(containers) });
        var states = Many(5, () => new FXState { Actions = Some(actions) });
        var transitions = Many(6, () => new FXTransition { TargetState = Maybe(states), EvaluatorNode = Maybe(nodes) });
        states.ForEach(s => s.Transitions = Some(transitions));
        containers.ForEach(c => c.FXNodes = Many(_random.Next(5), () => Maybe(nodes)));
        FXNode.EffectCreateNode133 first = new() { Container1 = Pick(containers), Container2 = Pick(containers), States = states, V2Node = Maybe(nodes) };
        nodes.Add(first);
        foreach (var node in nodes)
        {
            foreach (var field in node.GetType().GetFields(BindingFlags.Public | BindingFlags.Instance))
            {
                if (field.FieldType == typeof(FXNode))
                    field.SetValue(node, Maybe(nodes));
                else if (field.FieldType == typeof(FXContainer))
                    field.SetValue(node, node is FXNode.EffectCallNode or FXNode.ActionCallNode ? Maybe(containers) : Pick(containers));
                else if (field.FieldType == typeof(List<FXNode>))
                    field.SetValue(node, Many(3, () => Maybe(nodes)));
                else if (field.FieldType == typeof(List<FXState>) && node != first)
                    field.SetValue(node, Some(states));
            }
        }
        return _random.Next(3) == 0 ? new FXNode.EffectCreateNode134 { Nodes = [Maybe(nodes), first, .. nodes.OfType<FXNode.EffectCreateNode133>()] } : first;
    }

    #endregion
}
