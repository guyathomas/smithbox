using System.Collections;
using System.Reflection;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;
using SoulsFormats;
using Offsets = SoulsFormats.FxrEmptyOffsets;
using Function = SoulsFormats.FxrPropertyFunction;

namespace Smithbox.Parity;

/// <summary>
/// Effects of DS3, SDT, ER, AC6 and NR.
///
/// Each file is an .fxr with a .json of what C# reads from it. When C# writes something else than it read, that is a
/// .written. Fields and other floats are their raw bits.
/// </summary>
public sealed class Fxr3Fixtures : IFixtureGenerator
{
    public string Crate => "sb-fx";

    private const BindingFlags Hidden = BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public;

    private static readonly JsonSerializerOptions Options = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping, DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull
    };

    private static readonly FxrGame[] Games = Enum.GetValues<FxrGame>();

    private Fixtures _fixtures;
    private Random _random;
    private readonly SortedDictionary<string, byte[]> _files = new(StringComparer.Ordinal);

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        _random = new Random(40004);

        Empty();
        EmptyLists();
        Rich();
        Operands();
        Bounds();
        Shared();
        SharedModifiers();
        Memory();
        Edits();
        Damaged();
        Curves();
        Schema();
        Conversions();
        Views();
        More();
    }

    #region Helpers

    private void Json(string name, object value) =>
        _fixtures.Bytes($"fxr3/{name}", JsonSerializer.SerializeToUtf8Bytes(value, Options));

    private void File(string name, FXR file) => File(name, file.Write());

    private void File(string name, byte[] data)
    {
        if (!FXR.Is(data))
            throw new Exception($"{name} isn't an effect");

        var file = FXR.Read(data);
        _files.Add(name, data);
        _fixtures.Bytes($"fxr3/{name}.fxr", data);
        var (sfx, external1, external2) = file.ComputeReferences();
        Json($"{name}.json", new
        {
            file = Describe(file),
            references = new[] { sfx, external1, external2 },
            types = Properties(file).Select(p => new[] { p.TypeEnumA, p.PackTypeEnumB() }),
            modifier_types = Properties(file).SelectMany(p => p.Modifiers).Select(m => m.ModifierType)
        });

        var written = file.Write();
        if (!written.AsSpan().SequenceEqual(data))
            _fixtures.Bytes($"fxr3/{name}.written", written);
    }

    private static object Describe(FXR f) => new
    {
        minor = f.Minor,
        version = f.Version.ToString(),
        id = f.Id,
        states = f.States.Select(s => new
        {
            conditions = s.Conditions.Select(c => new
            {
                @operator = c.Operator,
                unk1 = c.Unk1,
                target_state = c.TargetState,
                left = Describe(c.Left),
                right = Describe(c.Right)
            })
        }),
        root = Describe(f.Root),
        sfx_references = f.SfxReferences,
        external_values1 = f.ExternalValues1,
        external_values2 = f.ExternalValues2,
        zero_empty_offsets = (int)f.ZeroEmptyOffsets,
        component_bounds_from_last = f.ComponentBoundsFromLast
    };

    private static object Describe(FxrOperand o) =>
        new { type = o.Type, has_value = o.HasValue, raw_value = o.RawValue };

    private static object Describe(FxrNode n) => new
    {
        type = n.Type,
        configs = n.Configs.Select(c => new { type = c.Type, actions = c.Actions.Select(Describe) }),
        actions = n.Actions.Select(Describe),
        children = n.Children.Select(Describe)
    };

    private static object Describe(FxrAction a) => new
    {
        type = a.Type,
        unk02 = a.Unk02,
        unk03 = a.Unk03,
        unk04 = a.Unk04,
        fields1 = a.Fields1,
        fields2 = a.Fields2,
        properties1 = a.Properties1.Select(Describe),
        properties2 = a.Properties2.Select(Describe),
        section10s = a.Section10s
    };

    private static object Describe(FxrProperty p) => new
    {
        value_type = p.ValueType.ToString(),
        function = Enum.IsDefined(p.Function) ? (object)p.Function.ToString() : new { Unknown = (int)p.Function },
        loop = p.Loop,
        type_enum_b = p.TypeEnumB,
        fields = p.Fields,
        modifiers = p.Modifiers.Select(m => new
        {
            type_enum_a = m.TypeEnumA,
            type_enum_b = m.TypeEnumB,
            fields = m.Fields,
            properties = m.Properties.Select(Describe)
        })
    };

    private static List<FxrProperty> Properties(FXR file) =>
        file.AllActions().SelectMany(a => a.Properties1.Concat(a.Properties2)).ToList();

    private static uint Bits(float value) => BitConverter.SingleToUInt32Bits(value);

    private static string Hash(byte[] data)
    {
        var hash = 2166136261u;
        foreach (var b in data)
            hash = (hash ^ b) * 16777619;
        return $"{hash:X8}";
    }

    #endregion

    #region Random effects

    private float Float() => _random.Next(8) == 0 ? _random.Next(-3, 4) : (_random.NextSingle() - 0.3f) * 20;

    private float[] Floats(int count) => Enumerable.Range(0, count).Select(_ => Float()).ToArray();

    private List<FxrKeyframe> Keyframes(int count, int components, bool hasTangents)
    {
        var position = _random.Next(3) == 0 ? 0 : _random.NextSingle();
        return Enumerable.Range(0, count).Select(_ => new FxrKeyframe
        {
            Position = position += _random.NextSingle(),
            Value = Floats(components),
            In = hasTangents ? Floats(components) : null,
            Out = hasTangents ? Floats(components) : null
        }).ToList();
    }

    private FxrCurve Curve(Function function, FxrValueType type, bool loop, int keyframes)
    {
        var count = (int)type + 1;
        var curve = new FxrCurve { Function = function, ValueType = type, Loop = loop };
        if (function == Function.Constant)
            curve.Constant = Floats(count);
        else if (function == Function.ComponentHermite)
        {
            curve.ComponentKeyframes =
                Enumerable.Range(0, count).Select(i => Keyframes(Math.Max(0, keyframes - i), 1, true)).ToArray();
            curve.Duration = curve.SequenceDuration;
        }
        else if (function is not (Function.Zero or Function.One))
            curve.Keyframes = Keyframes(keyframes, count, function is Function.Bezier or Function.Hermite);
        return curve;
    }

    private FxrProperty Property(FxrGame game, Function function, FxrValueType type, bool loop = false, int keyframes = 2,
        bool fromLast = true)
    {
        var property = new FxrProperty();
        var curve = Curve(function, type, loop, keyframes);
        curve.ComponentBoundsFromLast = fromLast;
        curve.EncodeInto(property);
        property.TypeEnumB = game < FxrGame.AC6 || game == FxrGame.AC6 && _random.Next(2) == 0 ? property.PackTypeEnumB() : 0;
        return property;
    }

    private FxrProperty Property(FxrGame game) => Property(game,
        (Function)_random.Next(game < FxrGame.AC6 ? 7 : 8), (FxrValueType)_random.Next(4), _random.Next(4) == 0, _random.Next(1, 5));

    private FxrModifier Modifier(FxrGame game, int type, FxrValueType valueType, int fields, int properties) => new()
    {
        TypeEnumA = (ushort)((type >> 4 | 0b1100) << 12 | (type & 0xF) << 4 | (int)valueType),
        TypeEnumB = game == FxrGame.NR ? 0 : type * 4 + (int)valueType,
        Fields = Enumerable.Range(0, fields).Select(i => i == 0 ? (uint)_random.Next(9998, 10003) : Bits(Float())).ToList(),
        Properties = Enumerable.Range(0, properties).Select(_ => Property(game)).ToList()
    };

    private FxrModifier Modifier(FxrGame game)
    {
        var type = new[] { 21, 24, 38, 39, 53 }[_random.Next(5)];
        return Modifier(game, type, (FxrValueType)_random.Next(4), _random.Next(4), type is 38 or 39 ? 1 : _random.Next(3));
    }

    private FxrAction Action(FxrGame game, int type, int level = 1)
    {
        var action = new FxrAction { Type = (short)type, Unk02 = (byte)_random.Next(2), Unk04 = _random.Next(2) };
        for (var i = _random.Next(5) * level; i > 0; i--) action.Fields1.Add(Bits(Float()));
        for (var i = _random.Next(5) * level; i > 0; i--) action.Fields2.Add((uint)_random.Next(-2, 3000));
        for (var i = _random.Next(3) * level; i > 0; i--) action.Properties1.Add(Property(game));
        for (var i = _random.Next(3) * level; i > 0; i--) action.Properties2.Add(Property(game));
        for (var i = _random.Next(3) * level; i > 0; i--)
            action.Section10s.Add(Enumerable.Range(0, _random.Next(4)).Select(_ => _random.Next(-1, 9999)).ToList());
        foreach (var property in action.Properties1.Concat(action.Properties2))
            for (var i = _random.Next(3); i > 0; i--)
                property.Modifiers.Add(Modifier(game));
        return action;
    }

    private static FxrAction NodeAction(int type, params uint[] fields) =>
        new() { Type = (short)type, Unk03 = 0, Fields1 = fields.ToList() };

    private FxrNode Node(FxrGame game, int type, int depth)
    {
        var node = new FxrNode { Type = (short)type };
        if (type == 2001)
        {
            node.Actions.Add(NodeAction(132, (uint)_random.Next(100000, 999999)));
            return node;
        }
        node.Actions.Add(NodeAction(133, Enumerable.Range(0, 5).Select(i => (uint)i).ToArray()));
        for (var i = _random.Next(1, 3); i > 0; i--)
            node.Configs.Add(new FxrConfig
            {
                Type = (short)(type == 2202 ? 1005 : 1004),
                Actions = Enumerable.Range(0, _random.Next(4)).Select(_ => Action(game, _random.Next(1, 700))).ToList()
            });
        if (depth > 0)
            for (var i = _random.Next(1, 4); i > 0; i--)
                node.Children.Add(Node(game, new[] { 2001, 2002, 2200, 2202 }[_random.Next(4)], depth - 1));
        return node;
    }

    private FxrOperand Operand(short type) => new()
    {
        Type = type,
        HasValue = type is -4 or -3,
        RawValue = type == -4 ? Bits(Float()) : type == -3 ? (uint)_random.Next(9998, 10010) : 0
    };

    private FxrStateCondition Condition(short left, short right) => new()
    {
        Operator = (byte)_random.Next(4),
        Unk1 = (byte)_random.Next(4),
        TargetState = _random.Next(-1, 3),
        Left = Operand(left),
        Right = Operand(right)
    };

    private FXR Effect(FxrGame game, int id, int depth)
    {
        var file = FXR.Create(game, id);
        file.States[0].Conditions.Add(Condition(-1, -4));
        file.States[0].Conditions.Add(Condition(-3, -4));
        file.States.Add(new FxrState());
        file.States.Add(new FxrState { Conditions = { Condition(-3, -2) } });
        file.Root = Node(game, 2000, depth);
        file.Root.Actions.Add(new FxrAction { Type = 199, Unk03 = 0, Section10s = { new List<int> { 0, 1 }, new List<int>() } });
        file.RebuildReferences();
        return file;
    }

    #endregion

    private void Empty()
    {
        foreach (var game in Games)
            File($"empty_{game}", FXR.Create(game, 1000 + (int)game));

        // Nothing at all, not even a state
        File("empty_v4", new FXR { Version = FXR.FXRVersion.DarkSouls3, ZeroEmptyOffsets = Offsets.None });
        File("empty_v5", new FXR { Id = -1, Minor = 2 });
    }

    /// <summary>Every kind of empty list, with offsets of 0 and others.</summary>
    private void EmptyLists()
    {
        FXR Make(FxrGame game, Offsets offsets)
        {
            var file = FXR.Create(game, 7);
            file.ZeroEmptyOffsets = offsets;
            file.States = [new(), new() { Conditions = { Condition(-1, -4), Condition(-2, -1) } }, new()];
            var owner = new FxrProperty { Function = Function.One, Modifiers = { new FxrModifier { TypeEnumA = 0xD050 } } };
            var full = new FxrAction { Type = 1, Fields1 = { 1 }, Properties1 = { owner, new() }, Section10s = { new(), new() { 5 } } };
            file.Root.Configs = [new() { Actions = { full, new() { Type = 2 } } }, new() { Type = 1005 }];
            file.Root.Actions = [NodeAction(133), new() { Type = 3 }];
            file.Root.Children = [new() { Type = 2200, Configs = { new() } }];
            return file;
        }

        File("lists_all", Make(FxrGame.ER, Offsets.All));
        File("lists_none", Make(FxrGame.ER, Offsets.None));
        File("lists_none_4", Make(FxrGame.DS3, Offsets.None));
        File("lists_none_nr", Make(FxrGame.NR, Offsets.None));
        for (var i = 0; i < 14; i++)
        {
            File($"lists_only_{i}", Make(FxrGame.AC6, (Offsets)(1 << i)));
            File($"lists_without_{i}", Make(FxrGame.AC6, Offsets.All & ~(Offsets)(1 << i)));
        }
    }

    private void Rich()
    {
        foreach (var game in Games)
        {
            var file = Effect(game, 520000 + (int)game, 2);
            // Every function and type of value
            foreach (var function in Enum.GetValues<Function>())
            {
                var action = new FxrAction { Type = 600 };
                foreach (var type in Enum.GetValues<FxrValueType>())
                    action.Properties1.Add(Property(game, function, type, type == FxrValueType.Vector2));
                file.Root.Configs[0].Actions.Add(action);
            }
            // A looping function that carries into the next bit when packed, and ones that don't exist
            file.Root.Configs[0].Actions[^1].Properties2.Add(new FxrProperty { Function = (Function)8, Loop = true, TypeEnumB = -5 });
            file.Root.Configs[0].Actions[^1].Properties2.Add(new FxrProperty { Function = (Function)15, Fields = { 1, 2 } });
            File($"rich_{game}", file);
            File($"small_{game}", Effect(game, 6, 1));
        }

        // Version 4 doesn't have the lists of the header
        var lists = FXR.Create(FxrGame.DS3, 1);
        lists.SfxReferences = [1, 2];
        File("lists_v4", lists);
        lists = FXR.Create(FxrGame.SDT, 1);
        (lists.SfxReferences, lists.ExternalValues1, lists.ExternalValues2) = ([1, 2, -3, 4, 5], [10000], [7, 8]);
        File("lists_v5", lists);
    }

    private void Operands()
    {
        foreach (var offsets in new[] { Offsets.All, Offsets.All & ~Offsets.ConditionValues })
        {
            var file = FXR.Create(FxrGame.NR, 1);
            file.ZeroEmptyOffsets = offsets;
            short[][] pairs = [[-1, -2], [-1, -4], [-4, -1], [-2, -2], [-3, -4], [-1, -1]];
            foreach (var pair in pairs)
                file.States[0].Conditions.Add(Condition(pair[0], pair[1]));
            File($"operands_{(int)offsets:X}", file);
        }
    }

    /// <summary>Which bounds ComponentHermite has is up to most of them.</summary>
    private void Bounds()
    {
        foreach (var (last, all) in new[] { (1, 0), (0, 1), (1, 1), (2, 3) })
        {
            var file = FXR.Create(FxrGame.NR, 1);
            var action = new FxrAction { Type = 600 };
            for (var i = 0; i < last + all; i++)
                action.Properties1.Add(Property(FxrGame.NR, Function.ComponentHermite, FxrValueType.Vector3, false, 5, i < last));
            // Both kinds are the same
            action.Properties2.Add(Property(FxrGame.NR, Function.ComponentHermite, FxrValueType.Scalar, false, 1));
            action.Properties2.Add(Property(FxrGame.NR, Function.ComponentHermite, FxrValueType.Vector2, false, 0));
            // Neither
            var other = Property(FxrGame.NR, Function.ComponentHermite, FxrValueType.Vector2, true, 3);
            other.Fields[3] = Bits(float.NaN);
            action.Properties2.Add(other);
            file.Root.Actions.Add(action);
            File($"bounds_{last}_{all}", file);
        }
    }

    #region Shared fields

    private static readonly Type ShareType = typeof(FXR).Assembly.GetType("SoulsFormats.FxrFieldShare");

    private static object NewShare(object owner, int word, List<uint> copy, List<uint> gap = null)
    {
        var share = Activator.CreateInstance(ShareType);
        ShareType.GetField("Owner")!.SetValue(share, owner);
        ShareType.GetField("Word")!.SetValue(share, word);
        ShareType.GetField("Copy")!.SetValue(share, copy);
        ShareType.GetField("GapBefore")!.SetValue(share, gap);
        return share;
    }

    private static void Set(object target, string field, object value) =>
        target.GetType().GetField(field, Hidden)!.SetValue(target, value);

    private static void SetShare(FxrAction action, int list, object share)
    {
        var field = typeof(FxrAction).GetField("_s10Shares", Hidden)!;
        var shares = (Array)field.GetValue(action) ?? Array.CreateInstance(ShareType, action.Section10s.Count);
        shares.SetValue(share, list);
        field.SetValue(action, shares);
    }

    /// <summary>Blocks inside of others, with copies that are the same or not, and words that belong to nothing.</summary>
    private void Shared()
    {
        foreach (var game in new[] { FxrGame.ER, FxrGame.AC6, FxrGame.NR })
        {
            var file = FXR.Create(game, 3);
            file.States[0].Conditions.Add(Condition(-1, -4));
            file.States[0].Conditions.Add(Condition(-4, -4));
            var (first, second) = (file.States[0].Conditions[0].Right, file.States[0].Conditions[1].Left);
            second.RawValue = first.RawValue;
            Set(second, "_share", NewShare(first, 0, [first.RawValue]));

            // The second action is the same object as the first in the source
            var actions = new List<FxrAction>();
            file.Root.Configs.Add(new FxrConfig { Actions = actions });
            for (var i = 0; i < 3; i++)
                actions.Add(new FxrAction
                {
                    Type = 605,
                    Fields1 = { 1, 2, 3, 4 },
                    Fields2 = { 5, 6, 7 },
                    Section10s = { new() { 10, 11, 12 }, new(), new() { 11, 12 } }
                });
            Set(actions[1], "_share", NewShare(actions[0], 0, [1, 2, 3, 4, 5, 6, 0xCDCDCDCD]));
            // Only a part of the block, from one that is shared itself
            actions[2].Fields1 = [3, 4];
            actions[2].Fields2 = [5];
            Set(actions[2], "_share", NewShare(actions[1], 2, [3, 4, 5]));
            SetShare(actions[0], 2, NewShare(actions[0].Section10s[0], 1, [11, 0]));
            SetShare(actions[1], 0, NewShare(actions[0].Section10s[0], 0, [10, 11, 12]));
            SetShare(actions[2], 0, NewShare(actions[0].Section10s[0], 0, [0, 0, 0]));

            var curve = Property(game, Function.Linear, FxrValueType.Vector3);
            foreach (var action in actions)
                for (var i = 0; i < 3; i++)
                    action.Properties1.Add(new FxrProperty
                    {
                        ValueType = curve.ValueType, Function = curve.Function, TypeEnumB = curve.TypeEnumB, Fields = curve.Fields.ToList()
                    });
            var properties = actions.SelectMany(a => a.Properties1).ToList();
            foreach (var property in properties.Skip(1).Take(5))
                Set(property, "_share", NewShare(properties[0], 0, property.Fields.ToList()));
            // A constant from the middle of the curve
            var constant = new FxrProperty { Function = Function.Constant, ValueType = FxrValueType.Vector2, Fields = curve.Fields.Skip(4).Take(2).ToList() };
            Set(constant, "_share", NewShare(properties[0], 4, [7, 8]));
            actions[2].Properties2.Add(constant);

            // The owner has modifiers, which the property without any doesn't
            properties[0].Modifiers.Add(Modifier(game, 24, FxrValueType.Vector2, 4, 2));
            // Neither has modifiers, but the offset is the same
            Set(properties[8], "_share", NewShare(properties[1], 0, properties[8].Fields.ToList()));
            // Modifiers can share their fields, and be shared by anything
            var modifier = Modifier(game, 24, FxrValueType.Vector2, 4, 0);
            modifier.Fields = properties[0].Modifiers[0].Fields.Skip(1).ToList();
            Set(modifier, "_share", NewShare(properties[0].Modifiers[0], 1, modifier.Fields.ToList()));
            properties[5].Modifiers.Add(modifier);
            var inner = new FxrProperty { Function = Function.Constant, Fields = { 6 } };
            Set(inner, "_share", NewShare(actions[0], 5, [6]));
            modifier.Properties.Add(inner);
            actions[2].Fields1[0] = 3;
            var last = new FxrAction { Type = 9, Fields1 = { 12 }, Unk03 = 0 };
            Set(last, "_share", NewShare(actions[0].Section10s[0], 2, [12]));
            file.Root.Actions.Add(last);
            File($"shared_{game}", file);
        }

        // Words that nothing points at
        foreach (var game in new[] { FxrGame.ER, FxrGame.NR })
        {
            var file = FXR.Create(game, 4);
            file.States[0].Conditions.Add(Condition(-4, -1));
            Set(file.States[0].Conditions[0].Left, "_share", NewShare(null, 0, null, [1]));
            var action = new FxrAction { Type = 1, Fields1 = { 9 }, Section10s = { new() { 1 }, new() { 2 }, new() } };
            Set(action, "_share", NewShare(null, 0, null, [2, 3]));
            SetShare(action, 1, NewShare(null, 0, null, [4]));
            var empty = new FxrProperty { Function = Function.One };
            Set(empty, "_reserved", new List<uint> { 5, 6, 7 });
            var modifier = new FxrModifier { TypeEnumA = 0xD050, Properties = { new() { Function = Function.One } } };
            Set(modifier.Properties[0], "_reserved", new List<uint> { 8 });
            var other = new FxrModifier { TypeEnumA = 0xD050 };
            Set(other, "_reserved", new List<uint> { 9, 9 });
            action.Properties1.AddRange([
                empty, new() { Function = Function.Constant, Fields = { 3 }, Modifiers = { modifier, other } },
                new() { Function = Function.Constant, Fields = { 4 } }
            ]);
            file.Root.Actions.Add(action);
            Set(file, "_fieldTail", new List<uint> { 11, 12, 13 });
            File($"unused_{game}", file);

            // The words at the end go to a property without fields
            action.Section10s.Clear();
            action.Properties1.Add(new() { Function = Function.One });
            File($"unused_{game}_end", file);
        }
    }

    private void SharedModifiers()
    {
        foreach (var game in new[] { FxrGame.ER, FxrGame.AC6 })
        {
            var file = FXR.Create(game, 5);
            var modifiers = Enumerable.Range(0, 3).Select(_ => Modifier(game, 24, FxrValueType.Vector2, 4, 2)).ToList();
            FxrProperty With(params int[] indexes) => new()
            {
                Function = Function.Constant, Fields = { 1 }, Modifiers = indexes.Select(i => modifiers[i]).ToList()
            };
            var first = With(0, 1);
            var alias = With();
            Set(alias, "_modsAlias", first);
            var action = new FxrAction { Type = 1, Properties1 = { alias, first, With(0, 1), With(1), With(0) } };
            var later = With();
            Set(later, "_modsAlias", first);
            action.Properties2.AddRange([later, With(2), With()]);
            file.Root.Actions.Add(action);
            File($"modifiers_{game}", file);
        }
    }

    #endregion

    /// <summary>Offsets as they were in memory.</summary>
    private void Memory()
    {
        var file = Effect(FxrGame.ER, 5, 1);
        file.ZeroEmptyOffsets = Offsets.None;
        var data = file.Write();
        var end = BitConverter.ToInt32(data, 0x60);
        const long address = 0x7FF6_0001_0000;
        void Move(int start, int count, int size, params int[] fields)
        {
            for (var i = 0; i < count; i++)
                foreach (var field in fields)
                {
                    var place = data.AsSpan(start + i * size + field, 8);
                    BitConverter.TryWriteBytes(place, BitConverter.ToInt64(place) + address);
                }
        }
        int Header(int offset) => BitConverter.ToInt32(data, offset);
        Move(Header(0x10), 1, 0x10, 8);
        Move(Header(0x18), Header(0x1C), 0x10, 8);
        Move(Header(0x20), Header(0x24), 0x60, 0x20, 0x48);
        Move(Header(0x28), Header(0x2C), 0x30, 0x18, 0x20, 0x28);
        Move(Header(0x30), Header(0x34), 0x20, 0x18);
        Move(Header(0x38), Header(0x3C), 0x40, 0x20, 0x28, 0x30);
        Move(Header(0x40), Header(0x44), 0x28, 0x10, 0x18);
        Move(Header(0x48), Header(0x4C), 0x20, 0x10, 0x18);
        Move(Header(0x50), Header(0x54), 0x18, 0x10);
        Move(Header(0x58), Header(0x5C), 0x10, 0);
        File("memory", data);
    }

    #region Edits

    private static FxrNode Copy(FxrNode n) => new()
    {
        Type = n.Type,
        Configs = n.Configs.Select(c => new FxrConfig { Type = c.Type, Actions = c.Actions.Select(Copy).ToList() }).ToList(),
        Actions = n.Actions.Select(Copy).ToList(),
        Children = n.Children.Select(Copy).ToList()
    };

    private static FxrAction Copy(FxrAction a) => new()
    {
        Type = a.Type,
        Unk02 = a.Unk02,
        Unk03 = a.Unk03,
        Unk04 = a.Unk04,
        Fields1 = a.Fields1.ToList(),
        Fields2 = a.Fields2.ToList(),
        Properties1 = a.Properties1.Select(Copy).ToList(),
        Properties2 = a.Properties2.Select(Copy).ToList(),
        Section10s = a.Section10s.Select(s => s.ToList()).ToList()
    };

    private static FxrProperty Copy(FxrProperty p) => new()
    {
        ValueType = p.ValueType,
        Function = p.Function,
        Loop = p.Loop,
        TypeEnumB = p.TypeEnumB,
        Fields = p.Fields.ToList(),
        Modifiers = p.Modifiers.Select(m => new FxrModifier
        {
            TypeEnumA = m.TypeEnumA,
            TypeEnumB = m.TypeEnumB,
            Fields = m.Fields.ToList(),
            Properties = m.Properties.Select(Copy).ToList()
        }).ToList()
    };

    private static bool Flip(IList words)
    {
        if (words.Count == 0) return false;
        words[0] = words is List<int> ? (int)words[0]! ^ 1 : (uint)words[0]! ^ 1;
        return true;
    }

    /// <summary>Changes one thing. The test does the same.</summary>
    private static bool Edit(FXR file, string edit, int i)
    {
        T At<T>(IEnumerable<T> list) where T : class => list.ElementAtOrDefault(i);
        var action = At(file.AllActions());
        var property = At(Properties(file));
        var modifier = property?.Modifiers.FirstOrDefault();
        var condition = At(file.States.SelectMany(s => s.Conditions));
        switch (edit)
        {
            case "fields": return action != null && Flip(action.Fields1.Count > 0 ? action.Fields1 : action.Fields2);
            case "add": action?.Fields2.Add(3); return action != null;
            case "list": return action?.Section10s.Count > 0 && Flip(action.Section10s[0]);
            case "list_add": action?.Section10s.Add([7, 8]); return action != null;
            case "property": return property != null && Flip(property.Fields);
            // Too few fields for ComponentHermite make a file unreadable
            case "property_empty" or "property_shorter" when property?.Function == Function.ComponentHermite: return false;
            case "property_empty": property?.Fields.Clear(); return property != null;
            case "property_shorter":
                if (!(property?.Fields.Count > 1)) return false;
                property.Fields.RemoveAt(property.Fields.Count - 1);
                return true;
            case "property_remove":
                if (!(action?.Properties1.Count > 0)) return false;
                action.Properties1.RemoveAt(0);
                return true;
            case "modifier": return modifier != null && Flip(modifier.Fields);
            case "modifier_property": return modifier?.Properties.Count > 0 && Flip(modifier.Properties[0].Fields);
            case "modifier_remove":
                if (modifier == null) return false;
                property.Modifiers.RemoveAt(0);
                return true;
            case "modifier_clear":
                if (modifier == null) return false;
                property.Modifiers.Clear();
                return true;
            case "modifier_insert":
                property?.Modifiers.Insert(0, new FxrModifier { TypeEnumA = 0xD050, Fields = { 1 } });
                return property != null;
            case "operand": if (condition != null) condition.Left.RawValue ^= 1; return condition?.Left.HasValue == true;
            case "operand_remove": if (condition != null) condition.Left.HasValue = false; return condition != null;
            case "action_copy": if (action != null) file.Root.Actions.Insert(0, Copy(action)); return action != null;
            case "action_move":
                if (!(file.Root.Configs.Count > 0 && i < file.Root.Configs[0].Actions.Count)) return false;
                file.Root.Actions.Add(file.Root.Configs[0].Actions[i]);
                file.Root.Configs[0].Actions.RemoveAt(i);
                return true;
            case "child_remove": if (i < file.Root.Children.Count) { file.Root.Children.RemoveAt(i); return true; } return false;
            case "child_copy": if (i < file.Root.Children.Count) { file.Root.Children.Insert(0, Copy(file.Root.Children[i])); return true; } return false;
            default: throw new ArgumentException(edit);
        }
    }

    private void Edits()
    {
        string[] edits =
        [
            "fields", "add", "list", "list_add", "property", "property_empty", "property_shorter", "property_remove", "modifier",
            "modifier_property", "modifier_remove", "modifier_insert", "operand", "operand_remove", "action_copy", "action_move", "child_remove", "child_copy"
        ];
        var text = new StringBuilder();
        foreach (var (name, data) in _files)
        {
            if (!(name.StartsWith("shared") || name.StartsWith("unused") || name.StartsWith("modifiers") || name.StartsWith("small")))
                continue;
            text.Append($">{name}\n");
            foreach (var edit in edits)
                for (var i = 0; i < 24; i++)
                {
                    var file = FXR.Read(data);
                    if (!Edit(file, edit, i))
                        continue;
                    var expected = JsonSerializer.Serialize(Describe(file.Root), Options);
                    var written = file.Write();
                    // The copy of a block that was cut short overwrites the words after it
                    var outcome = Hash(written);
                    if (HasSplitModifiers(file))
                        outcome = "split";
                    else if (JsonSerializer.Serialize(Describe(FXR.Read(written).Root), Options) != expected)
                        outcome = "damaged";
                    text.Append($"{edit} {i} {outcome}\n");
                }
        }
        _fixtures.Bytes("fxr3/edits.txt", Encoding.ASCII.GetBytes(text.ToString()));
    }

    #endregion

    #region Damaged files

    /// <summary>
    /// Whether a modifier that properties share is stored more than once, since they have it in different orders or with
    /// others. C# then leaves out fields that it expects when it reads the file, and may not be able to.
    /// </summary>
    private static bool HasSplitModifiers(FXR file)
    {
        var places = new Dictionary<FxrModifier, int>(ReferenceEqualityComparer.Instance);
        var count = 0;
        foreach (var modifiers in Properties(file).Select(p => p.Modifiers).Where(m => m.Count > 0))
        {
            if (places.TryGetValue(modifiers[0], out var first)
                && modifiers.Select((m, i) => places.TryGetValue(m, out var place) && place == first + i).All(same => same))
                continue;
            foreach (var modifier in modifiers)
                if (!places.TryAdd(modifier, count++))
                    return true;
        }
        return false;
    }

    /// <summary>Whether C# comes to an end: nodes that contain themselves overflow its stack.</summary>
    private static bool CanRead(byte[] data)
    {
        long memory = 0;
        var left = 500;
        int I32(long o) => BitConverter.ToInt32(data.AsSpan((int)o));
        long Offset(long o)
        {
            var value = BitConverter.ToInt64(data.AsSpan((int)o));
            return value == 0 ? 0 : value - memory;
        }
        bool Node(long node, int depth)
        {
            if (depth > 200 || --left < 0) return false;
            var count = I32(node + 16);
            var children = Offset(node + 0x28);
            for (var i = 0; i < count; i++)
                if (!Node(children + i * 0x30L, depth + 1)) return false;
            return true;
        }
        try
        {
            memory = BitConverter.ToInt64(data.AsSpan(I32(0x10) + 8)) - I32(0x18);
            return Node(I32(0x28), 0);
        }
        catch (ArgumentException)
        {
            return true;
        }
    }

    private void Damaged()
    {
        // C# makes room for as many values as a damaged count says. This makes that fail instead of taking minutes
        AppContext.SetData("GCHeapHardLimit", 512UL << 20);
        GC.RefreshMemoryLimit();

        var text = new StringBuilder();
        foreach (var (name, data) in _files)
        {
            // Not twice as many for what is nearly the same
            if (name.StartsWith("lists_only") || name.StartsWith("lists_without"))
                continue;
            text.Append($">{name}\n");
            for (var i = 0; i < 120; i++)
            {
                byte[] damaged;
                string change;
                if (i % 8 == 0)
                {
                    var length = _random.Next(data.Length);
                    damaged = data[..length];
                    change = $"{length:X} cut";
                }
                else
                {
                    var position = _random.Next(i % 2 == 0 ? Math.Min(data.Length, 0x180) : data.Length);
                    // Offsets that are still in the file, and small counts
                    if (i % 3 != 0) position &= ~3;
                    var value = (byte)(i % 5 == 0 ? _random.Next(256) : data[position] ^ 1 << _random.Next(8));
                    damaged = (byte[])data.Clone();
                    damaged[position] = value;
                    change = $"{position:X} {value:X2}";
                }
                if (!CanRead(damaged))
                {
                    text.Append($"{change} endless\n");
                    continue;
                }

                string outcome;
                FXR file = null;
                try
                {
                    file = FXR.Read(damaged);
                    outcome = HasSplitModifiers(file) ? "split" : Hash(file.Write());
                }
                catch (Exception)
                {
                    outcome = file == null ? "unreadable" : "unwritable";
                }
                text.Append($"{change} {outcome}\n");
            }
        }
        _fixtures.Bytes("fxr3/damaged.txt", Encoding.ASCII.GetBytes(text.ToString()));
    }

    #endregion

    #region Curves

    private object CurveCase(FxrProperty property)
    {
        var curve = FxrCurve.Decode(property);
        var duration = curve.SequenceDuration;
        var positions = new List<float> { 0, -0f, -1, duration, duration + 0.5f, duration * 2.7f, -duration * 1.3f, float.NaN };
        for (var i = 0; i < 5; i++) positions.Add(duration * (i + 0.5f) / 5);
        if (curve.Keyframes.Count > 0) positions.Add(curve.Keyframes[0].Position);

        List<uint> Encode(bool recompute, bool fromLast)
        {
            var copy = Copy(property);
            var again = FxrCurve.Decode(property);
            again.ComponentBoundsFromLast = fromLast;
            again.EncodeInto(copy, recompute);
            return copy.Fields;
        }

        // Left out when nothing changes
        List<uint> Same(List<uint> fields) => fields.SequenceEqual(property.Fields) ? null : fields;

        var component = _random.Next(curve.Components);
        var factor = _random.Next(3) == 0 ? -1 : _random.NextDouble() * 3;
        var scaled = FxrCurve.Decode(property);
        scaled.ScaleComponent(component, factor);
        var scaledProperty = Copy(property);
        scaled.EncodeInto(scaledProperty, false);

        return new
        {
            property = Describe(property),
            duration = Bits(duration),
            same = curve.SameShape(FxrCurve.Decode(property)),
            same_scaled = curve.SameShape(scaled),
            positions = positions.Select(Bits),
            values = positions.SelectMany(p => curve.Evaluate(p)).Select(Bits),
            kept = Same(Encode(false, true)),
            from_last = Same(Encode(true, true)),
            from_all = Same(Encode(true, false)),
            component,
            factor = BitConverter.DoubleToUInt64Bits(factor),
            scaled = scaledProperty.Fields
        };
    }

    private void Curves()
    {
        var list = new List<object>();
        void Add(FxrProperty property) => list.Add(CurveCase(property));

        foreach (var function in Enum.GetValues<Function>())
            foreach (var type in Enum.GetValues<FxrValueType>())
                foreach (var keyframes in new[] { 0, 1, 2, 4 })
                {
                    if (keyframes != 2 && function <= Function.Constant) continue;
                    var property = Property(FxrGame.AC6, function, type, _random.Next(3) == 0, keyframes);
                    Add(property);
                }

        // Tangents that are angles, as in the games
        for (var i = 0; i < 12; i++)
        {
            var curve = Curve(i % 2 == 0 ? Function.Hermite : Function.ComponentHermite, FxrValueType.Vector2, i % 3 == 0, 4);
            foreach (var k in curve.Keyframes.Concat(curve.ComponentKeyframes?.SelectMany(l => l) ?? []))
                for (var c = 0; c < k.In.Length; c++)
                    (k.In[c], k.Out[c]) = (_random.NextSingle() * MathF.PI / 2, _random.NextSingle() * MathF.PI / 2);
            var property = new FxrProperty();
            curve.EncodeInto(property);
            Add(property);
        }

        // Keyframes out of order, at the same position, at zeros of both signs, and without a number
        foreach (var function in new[] { Function.Stepped, Function.Linear, Function.Bezier, Function.Hermite, Function.ComponentHermite })
            foreach (var positions in new[] { new[] { 0f, 2, 1, 3 }, [1, 1, 1], [0, 0], [-0f, 0], [-2, -1], [0, float.NaN, 2], [float.NaN, 1] })
                foreach (var loop in new[] { false, true })
                {
                    var curve = Curve(function, FxrValueType.Scalar, loop, positions.Length);
                    var keyframes = curve.ComponentKeyframes?[0] ?? curve.Keyframes;
                    for (var i = 0; i < positions.Length; i++)
                    {
                        keyframes[i].Position = positions[i];
                        if (i < 2) keyframes[i].Value[0] = i == 0 ? -0f : 0f;
                    }
                    var property = new FxrProperty();
                    curve.EncodeInto(property);
                    Add(property);
                }

        // Bounds without a number, a negative count and more fields than needed
        var odd = Property(FxrGame.ER, Function.Linear, FxrValueType.Scalar);
        odd.Fields[1] = Bits(float.NaN);
        Add(odd);
        Add(new FxrProperty { Function = Function.Stepped, Fields = { 0xFFFFFFFE, 1, 2, 3 } });
        Add(new FxrProperty { Function = Function.Constant, Fields = { 1, 2, 3 } });

        Json("curves.json", list);

        // Too few fields for the function
        var failing = new List<object>();
        foreach (var function in Enumerable.Range(0, 10))
            for (var fields = 0; fields < 14; fields++)
            {
                var property = new FxrProperty { Function = (Function)function, ValueType = (FxrValueType)(fields % 2) };
                property.Fields.AddRange(Enumerable.Range(0, fields).Select(i => i < 2 ? (uint)_random.Next(3) : 0));
                bool decodes;
                try
                {
                    FxrCurve.Decode(property);
                    decodes = true;
                }
                catch (Exception)
                {
                    decodes = false;
                }
                failing.Add(new { property = Describe(property), decodes });
            }
        Json("curves_cut.json", failing);
    }

    #endregion

    #region Schema

    private static string SchemaPath => Path.Join(typeof(Fixtures).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>()
        .First(a => a.Key == "ProjectDirectory").Value, "..", "..", "src", "Smithbox.Data", "Assets", "FXR", "fxr_schema.json");

    /// <summary>Actions with every type of field, resources, conversions and defaults.</summary>
    private static readonly int[] SchemaActions =
        [1, 35, 65, 75, 605, 607, 609, 10000, 10012, 10500, 11000];

    private FxrSchema _schema;

    private void Schema()
    {
        var text = System.IO.File.ReadAllText(SchemaPath);
        var root = JsonNode.Parse(text)!;
        var actions = root["actions"]!.AsArray();
        foreach (var action in actions.Where(a => !SchemaActions.Contains((int)a["type"])).ToList())
            actions.Remove(action);
        // Descriptions are long, and the same everywhere
        foreach (var prop in actions.Where(a => (int)a["type"] is not (1 or 65 or 75)).SelectMany(a => a["props"]!.AsObject()))
            prop.Value!.AsObject().Remove("desc");
        var json = root.ToJsonString(Options);
        _fixtures.Bytes("fxr3/schema.json", Encoding.UTF8.GetBytes(json));
        _schema = FxrSchema.Parse(json);
        _fixtures.Bytes("fxr3/schema.txt", Encoding.UTF8.GetBytes(Summary(_schema)));

        // The whole schema is only compared by the hash of its summary
        var all = FxrSchema.Parse(text);
        _fixtures.Bytes("fxr3/schema_full.txt", Encoding.ASCII.GetBytes(Hash(Encoding.UTF8.GetBytes(Summary(all))) + "\n"));
    }

    /// <summary>Everything in a schema that can be read, one value in a line.</summary>
    private static string Summary(FxrSchema schema)
    {
        var text = new StringBuilder($"{schema.Source}\n");
        var defaultWord = typeof(FxrSchema).GetMethod("DefaultWord", Hidden)!;
        foreach (var a in schema.Actions.Values)
        {
            text.Append($"action {a.Type} {a.Name} {a.Slot} {a.IsAppearance} {a.IsParticle} {a.Description}\n");
            foreach (var p in a.Props.Values)
            {
                text.Append($"prop {p.Name} {p.TypeScriptType} {p.Enum} {p.Resource} {p.TextureType} {p.Argument} {p.Scale} {p.Time} {p.Color} ");
                text.Append($"{p.Components} {p.IsSection10} {p.IsUnknown} {p.Description}\n");
                if (p.Default == null) continue;
                foreach (var type in new[] { FxrFieldType.Int, FxrFieldType.Float, FxrFieldType.Vec4 })
                    text.Append($"default {string.Join(' ', Enumerable.Range(0, 4).Select(i => defaultWord.Invoke(schema, [p, type, i])))}\n");
            }
            foreach (var l in a.Layouts.Values)
            {
                text.Append($"layout {l.Game} {l.Fallback} {l.Words1} {l.Words2}\n");
                foreach (var f in l.Fields1.Concat(l.Fields2)) text.Append($"field {f.Name} {f.Type} {f.Word}\n");
                text.Append($"names {string.Join(' ', l.Properties1)} | {string.Join(' ', l.Properties2)} | {string.Join(' ', l.Section10s)}\n");
            }
            foreach (var config in new[] { 1002, 1004, 1005 }) text.Append($"slot {schema.SlotOf(config, a.Type)}\n");
        }
        foreach (var (name, slot) in schema.Slots.OrderBy(s => s.Key, StringComparer.Ordinal))
            text.Append($"slot {name} {slot.Nullable} {slot.Default}\n");
        foreach (var e in schema.Enums.Values)
        {
            text.Append($"enum {e.Name} {e.Description}\n");
            foreach (var m in e.Members) text.Append($"member {m.Name} {m.Value} {m.Description}\n");
        }
        return text.ToString();
    }

    private void Conversions() => Json("conversions.json", FxrConversions.All.Select(c => new
    {
        action = c.Action,
        name = c.Name,
        kind = c.Kind.ToString(),
        factor = c.Factor,
        component = c.Component < 0 ? (int?)null : c.Component,
        games = (c.Games ?? []).Select(g => g.ToString()),
        except_games = (c.ExceptGames ?? []).Select(g => g.ToString())
    }));

    #endregion

    #region Named values

    private uint Word(FxrFieldType type) => type switch
    {
        FxrFieldType.Bool => (uint)_random.Next(2),
        FxrFieldType.Int => (uint)_random.Next(-2, 100),
        _ => Bits(Float())
    };

    /// <summary>An action with as many values as the schema has, fewer or more.</summary>
    private FxrAction Action(FxrActionLayout layout, int variant)
    {
        int Count(int count) => variant switch { 0 => count, 1 => _random.Next(count + 1), _ => count + 1 };
        List<uint> Fields(List<FxrFieldSlot> slots, int count)
        {
            var words = slots.SelectMany(s => Enumerable.Range(0, s.Words).Select(_ => Word(s.Type))).Append(1u).ToList();
            return words.Take(count).ToList();
        }
        List<FxrProperty> Properties(List<string> names) => Enumerable.Range(0, Count(names.Count)).Select(i =>
        {
            var components = i < names.Count ? layout.Action.Props.GetValueOrDefault(names[i])?.Components ?? 1 : 1;
            var function = (Function)_random.Next(layout.Game < FxrGame.AC6 ? 7 : 8);
            return Property(layout.Game, _random.Next(2) == 0 ? Function.Constant : function,
                (FxrValueType)Math.Clamp(components - 1, 0, 3), false, _random.Next(1, 3));
        }).ToList();

        var action = new FxrAction
        {
            Type = (short)layout.Action.Type,
            Fields1 = Fields(layout.Fields1, Count(layout.Words1)),
            Fields2 = Fields(layout.Fields2, Count(layout.Words2)),
            Properties1 = Properties(layout.Properties1),
            Properties2 = Properties(layout.Properties2)
        };
        for (var i = Count(layout.Section10s.Count); i > 0; i--)
            action.Section10s.Add(Enumerable.Range(0, _random.Next(3)).Select(_ => _random.Next(100)).ToList());
        // Some of DS3 have another word at the start
        if (layout is { Game: FxrGame.DS3, Action.Type: 10012 } && variant < 2)
            action.Fields2.Insert(0, unchecked((uint)-2));
        return action;
    }

    private static FxrProperty Raw(FxrCurve curve)
    {
        var property = new FxrProperty();
        curve.EncodeInto(property, false);
        return property;
    }

    private static ulong[] Bits(double[] values) => values.Select(BitConverter.DoubleToUInt64Bits).ToArray();

    private void Views()
    {
        // SDT has nothing that ER doesn't
        foreach (var game in Games.Where(g => g != FxrGame.SDT))
        {
            var file = FXR.Create(game, 600);
            file.ComponentBoundsFromLast = game != FxrGame.NR;
            var actions = new List<FxrAction>();
            file.Root.Configs.Add(new FxrConfig { Actions = actions });
            foreach (var type in SchemaActions)
                for (var variant = 0; variant < (type is 1 or 10012 ? 3 : 2); variant++)
                    if (_schema.GetLayout(type, game) is { } layout)
                        actions.Add(Action(layout, variant));
            // One that this game doesn't have
            actions.Add(new FxrAction { Type = 9999, Fields1 = { 1 } });
            _fixtures.Bytes($"fxr3/view_{game}.fxr", file.Write());

            var before = new List<object>();
            var edits = new List<object>();
            var resources = FxrResources.Collect(file, _schema, game).Select(r => new
            {
                kind = r.Kind, id = r.Id, action = actions.IndexOf(r.Action), name = r.Name, texture_type = r.TextureType
            }).ToList();
            foreach (var (action, index) in actions.Select((a, i) => (a, i)))
            {
                var view = new FxrActionView(_schema, action, game, file);
                before.Add(new
                {
                    typed = view.IsTyped,
                    names = view.Names.ToList(),
                    values = view.Names.Select(name => View(view, name)).ToList()
                });
                if (!view.IsTyped) continue;
                foreach (var name in view.Names.ToList())
                    if (_random.Next(3) == 0 || view.ConversionsOf(name).Any())
                        edits.Add(Edit(view, index, name));
            }

            _fixtures.Bytes($"fxr3/view_{game}.edited", file.Write());
            Json($"view_{game}.json", new { actions = before, resources, edits });
        }
    }

    private static object View(FxrActionView view, string name)
    {
        var stored = view.IsStored(name);
        switch (view.KindOf(name))
        {
            case FxrValueKind.Field:
                return new
                {
                    stored, words = view.GetWords(name),
                    // Otherwise the same as the words
                    value = view.ConversionsOf(name).Any() ? Bits(view.GetValue(name)) : null
                };
            case FxrValueKind.Property:
                return new { stored, curve = (object[])[(int)Raw(view.GetCurve(name)).Function, .. Raw(view.GetCurve(name)).Fields.Cast<object>()] };
            default:
                return new { stored, list = view.GetSection10(name) };
        }
    }

    private object Edit(FxrActionView view, int action, string name)
    {
        switch (view.KindOf(name))
        {
            case FxrValueKind.Field:
            {
                // Halves are rounded to the even number
                var value = view.GetValue(name).Select(v => _random.Next(2) == 0 ? v : Math.Round(Float()) + 0.5).ToArray();
                view.SetValue(name, value);
                return new { action, name, value = Bits(value), words = view.GetWords(name) };
            }
            case FxrValueKind.Property:
            {
                var curve = view.GetCurve(name);
                bool? recompute = _random.Next(4) switch { 0 => true, 1 => false, _ => null };
                switch (_random.Next(4))
                {
                    case 0:
                        break;
                    case 1:
                        curve = Curve((Function)_random.Next(8), curve.ValueType, true, 3);
                        break;
                    default:
                        if (curve.Constant != null) curve.Constant[0] += 1;
                        foreach (var k in curve.Keyframes.Concat(curve.ComponentKeyframes?[0] ?? []).Take(1)) k.Value[0] += 1;
                        break;
                }
                if (curve.Function > Function.Constant && curve.Min == null) curve.ComputeBounds();
                var shown = Describe(Raw(curve));
                view.SetCurve(name, curve, recompute);
                return new { action, name, curve = shown, recompute, fields = view.GetProperty(name).Fields };
            }
            default:
            {
                var list = Enumerable.Range(0, _random.Next(1, 4)).ToList();
                view.SetSection10(name, list.ToList());
                return new { action, name, list };
            }
        }
    }

    #endregion

    #region Added by the check

    private void More()
    {
        _random = new Random(40005);
        OddCurves();
        AddedKeyframes();
        OddNames();
        Mixed();
    }

    /// <summary>Values without a number, and bounds that are zeros of both signs.</summary>
    private void OddCurves()
    {
        var list = new List<object>();
        foreach (var (low, high) in new[] { (0f, -0f), (-0f, 0f), (float.NaN, 1), (1, float.NaN) })
            foreach (var function in new[] { Function.Linear, Function.ComponentHermite })
            {
                var property = Property(FxrGame.NR, function, FxrValueType.Scalar);
                var bounds = function == Function.Linear ? 1 : 2;
                (property.Fields[bounds], property.Fields[bounds + 1]) = (Bits(low), Bits(high));
                list.Add(CurveCase(Copy(property)));
                var curve = FxrCurve.Decode(property);
                (curve.ComponentKeyframes?[0] ?? curve.Keyframes)[0].Value[0] = float.NaN;
                curve.EncodeInto(property);
                list.Add(CurveCase(property));
            }
        Json("odd_curves.json", list);

        // The last value of each is NaN, as both bounds are. Only the true bounds aren't
        var file = FXR.Create(FxrGame.NR, 1);
        var last = Property(FxrGame.NR, Function.ComponentHermite, FxrValueType.Scalar, false, 2);
        var values = FxrCurve.Decode(last);
        values.ComponentKeyframes[0][1].Value[0] = float.NaN;
        values.EncodeInto(last);
        var all = Property(FxrGame.NR, Function.ComponentHermite, FxrValueType.Scalar, false, 3, false);
        file.Root.Actions.Add(new FxrAction { Type = 600, Properties1 = { last, all } });
        File("bounds_nan", file);
    }

    /// <summary>Curves that are shown in another unit, with a keyframe more or less but the same bounds.</summary>
    private void AddedKeyframes()
    {
        var list = new List<object>();
        foreach (var game in Games)
            foreach (var def in _schema.Actions.Values.Where(d => _schema.GetLayout(d.Type, game) != null))
                foreach (var name in def.Layouts[game].Properties1.Concat(def.Layouts[game].Properties2))
                    foreach (var added in new[] { true, false })
                    {
                        var action = new FxrAction { Type = (short)def.Type };
                        var view = new FxrActionView(_schema, action, game);
                        if (!view.ConversionsOf(name).Any()) continue;
                        var before = Property(game, Function.Linear, (FxrValueType)(def.Props[name].Components - 1), false, 3);
                        // Bounds that rounding would change on the way to the shown value and back
                        var factor = FxrConversions.CurveFactor(view.ConversionsOf(name), 0);
                        float value;
                        do value = Float(); while (value * (float)factor * (float)(1 / factor) == value);
                        before.Fields[1] = Bits(value);
                        view.SetProperty(name, before);
                        var property = Describe(Copy(before));
                        var curve = view.GetCurve(name);
                        if (added)
                            curve.Keyframes.Add(new FxrKeyframe { Position = 9, Value = curve.Keyframes[0].Value.ToArray() });
                        else
                            curve.Keyframes.RemoveAt(1);
                        var shown = Describe(Raw(curve));
                        view.SetCurve(name, curve, false);
                        list.Add(new { game = game.ToString(), type = def.Type, name, property, curve = shown, fields = view.GetProperty(name).Fields });
                    }
        if (list.Count == 0) throw new Exception("No curve is converted");
        Json("added_keyframes.json", list);
    }

    /// <summary>Resources that aren't whole numbers, and what only counts for DS3's Tracers in other games.</summary>
    private void OddNames()
    {
        var resources = new List<object>();
        foreach (var def in _schema.Actions.Values.Where(d => _schema.GetLayout(d.Type, FxrGame.ER) != null))
            foreach (var name in def.Layouts[FxrGame.ER].Properties1.Where(n => def.Props.GetValueOrDefault(n)?.Resource != null))
                foreach (var value in new[] { 0.5f, 1.5f, 2.5f, -0.5f, -1.5f, 1e10f, float.NaN })
                {
                    var file = FXR.Create(FxrGame.ER, 1);
                    var action = new FxrAction { Type = (short)def.Type };
                    new FxrActionView(_schema, action, FxrGame.ER).SetProperty(name, FxrActionView.ConstantProperty([Bits(value)], FxrGame.ER));
                    file.Root.Actions.Add(action);
                    var ids = FxrResources.Collect(file, _schema, FxrGame.ER).Select(r => r.Id);
                    resources.Add(new { type = def.Type, name, value = Bits(value), ids });
                }
        if (resources.Count == 0) throw new Exception("No property has a resource");

        var tracers = Games.Where(g => _schema.GetLayout(10012, g) != null).Select(game =>
        {
            var view = new FxrActionView(_schema, new FxrAction { Type = 10012, Fields2 = { unchecked((uint)-2), 5, 6 } }, game);
            return new
            {
                game = game.ToString(), typed = view.IsTyped, words = view.Layout.Fields2.Select(f => view.GetWords(f.Name)),
                stored = view.Layout.Fields2.Select(f => view.IsStored(f.Name))
            };
        });
        Json("odd_names.json", new { resources, tracers });
    }

    /// <summary>Effects where any block can be part of an earlier one, and several edits after each other.</summary>
    private void Mixed()
    {
        string[] edits =
        [
            "fields", "add", "list", "list_add", "property", "property_empty", "property_shorter", "property_remove", "modifier", "modifier_property",
            "modifier_remove", "modifier_clear", "modifier_insert", "operand", "operand_remove", "action_copy", "action_move", "child_remove", "child_copy"
        ];
        foreach (var game in new[] { FxrGame.ER, FxrGame.AC6, FxrGame.NR })
        {
            var file = Effect(game, 9, 1);
            Mix(file);
            File($"mixed_{game}", file);
        }

        var text = new StringBuilder();
        foreach (var (name, data) in _files.Where(f => f.Key.StartsWith("mixed") || f.Key.StartsWith("shared") || f.Key.StartsWith("modifiers")))
        {
            text.Append($">{name}\n");
            for (var n = 0; n < 60; n++)
            {
                var file = FXR.Read(data);
                var done = "";
                for (var k = n % 5; k >= 0; k--)
                {
                    var (edit, i) = (edits[_random.Next(edits.Length)], _random.Next(12));
                    if (Edit(file, edit, i)) done += $"{edit} {i} ";
                }
                if (done == "") continue;
                text.Append($"{done}{Outcome(file)}\n");
            }
            // Offsets that lead to modifiers that aren't there any more
            for (var i = 0; i < 12; i++)
            {
                var file = FXR.Read(data);
                if (Edit(file, "modifier_clear", i)) text.Append($"modifier_clear {i} {Outcome(file)}\n");
            }
        }
        _fixtures.Bytes("fxr3/edits_more.txt", Encoding.ASCII.GetBytes(text.ToString()));
    }

    private static string Outcome(FXR file)
    {
        if (HasSplitModifiers(file)) return "split";
        var expected = JsonSerializer.Serialize(Describe(file.Root), Options);
        var written = file.Write();
        try
        {
            if (JsonSerializer.Serialize(Describe(FXR.Read(written).Root), Options) != expected) return "damaged";
            // A copy that was cut short can also end up in the padding after the fields, where it does no harm. Rust has 0 there
            var end = BitConverter.ToInt32(written, 0x60) + BitConverter.ToInt32(written, 0x64) * 4;
            written.AsSpan(end, (16 - end % 16) % 16).Clear();
            return Hash(written);
        }
        catch (Exception)
        {
            return "damaged";
        }
    }

    private void Mix(FXR file)
    {
        // Blocks in any order: those whose owner comes later aren't shared when they are written
        var actions = file.AllActions().ToList();
        var properties = Properties(file);
        var modifiers = properties.SelectMany(p => p.Modifiers).ToList();
        var blocks = actions.Cast<object>().Concat(properties).Concat(modifiers).Concat(modifiers.SelectMany(m => m.Properties)).ToList();
        foreach (var block in blocks.Where(b => b is not FxrProperty { Function: Function.ComponentHermite }))
        {
            if (_random.Next(3) != 0) continue;
            var owner = blocks[_random.Next(blocks.Count)];
            var words = owner switch { FxrAction a => a.Fields1.Concat(a.Fields2).ToList(), FxrProperty p => p.Fields, _ => ((FxrModifier)owner).Fields };
            if (words.Count == 0 || owner == block) continue;
            var word = _random.Next(words.Count);
            var part = words.Skip(word).Take(_random.Next(1, words.Count - word + 1)).ToList();
            switch (block)
            {
                case FxrAction a: (a.Fields1, a.Fields2) = (part.Take(1).ToList(), part.Skip(1).ToList()); break;
                case FxrProperty p: p.Fields = part; break;
                case FxrModifier m: m.Fields = part; break;
            }
            Set(block, "_share", NewShare(owner, word, part.Select(w => _random.Next(5) == 0 ? 7 : w).ToList()));
        }
        foreach (var property in properties.Where(p => p.Modifiers.Count == 0))
            Set(property, "_modsAlias", properties[_random.Next(properties.Count)]);
    }

    #endregion
}
