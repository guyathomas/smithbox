using System.Collections;
using System.Numerics;
using System.Reflection;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using SoulsFormats;
using static SoulsFormats.FFXDLSE;
using Action = SoulsFormats.FFXDLSE.Action;

namespace Smithbox.Parity;

/// <summary>
/// DLSE effects (ffxdlse), Demon's Souls ESDs (ffxdlse_esd) and the effect schema. Each &lt;name&gt;.bin comes with the values
/// C# reads from it, laid out as the Rust types serialize, and with &lt;name&gt;.written when C# writes something else than it
/// read. The files in ffxdlse_lenient can only be read with the "Ignore asserts" setting on.
/// </summary>
public sealed class FfxDlseFixtures : IFixtureGenerator
{
    public string Crate => "sb-fx";

    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping
    };

    private static readonly int[] Ds2Types =
    [
        1, 2, 5, 6, 7, 9, 11, 12, 13, 15, 17, 18, 19, 20, 21, 37, 38, 40, 41, 44, 45, 46, 47, 59, 60, 66, 68, 69, 70, 71,
        72, 79, 81, 82, 83, 84, 85, 87
    ];

    private Fixtures Fixtures;
    private Random Random;

    public void Generate(Fixtures fixtures)
    {
        Fixtures = fixtures;
        foreach (var generate in new System.Action[] { Types, Structures, RandomEffects, Tables, Lenient, New, Edited, Texts, Schema, Esd, Damaged })
        {
            Random = new Random(12345);
            generate();
        }
    }

    // ---- Shared ----

    private void Save<T>(string name, byte[] bytes, Func<T, object> values, bool lenient = false) where T : SoulsFile<T>, new()
    {
        BinaryReaderEx.IgnoreAsserts = lenient;
        var read = SoulsFile<T>.Read(bytes);
        BinaryReaderEx.IgnoreAsserts = false;
        Fixtures.Bytes($"{name}.bin", bytes);
        Json($"{name}.json", values(read));
        var written = read.Write();
        if (!written.AsSpan().SequenceEqual(bytes))
            Fixtures.Bytes($"{name}.written", written);
        else
            // One from an earlier run would be taken for what C# writes now
            File.Delete(Path.Join(Fixtures.Directory, $"{name}.written"));
    }

    private void Save(string name, FFXDLSE ffx) => Save<FFXDLSE>($"ffxdlse/{name}", ffx.Write(), Values);

    private void Json(string name, object value) => Fixtures.Bytes(name, JsonSerializer.SerializeToUtf8Bytes(value, JsonOptions));

    private static object Values(FFXDLSE ffx) =>
        new Dictionary<string, object> { ["format"] = ffx.Format.ToString(), ["effect"] = Value(ffx.Effect) };

    /// <summary>Lays out an object of the effect as Rust does</summary>
    private static object Value(object value)
    {
        switch (value)
        {
            case null or int or uint or short or float:
                return value;
            case IList list:
                return list.Cast<object>().Select(Value).ToList();
        }
        var type = value.GetType();
        var fields = new Dictionary<string, object>();
        foreach (var property in type.GetProperties(BindingFlags.Instance | BindingFlags.Public))
            if (property.Name is not ("ClassVersion" or "FileType"))
                fields[Snake(property.Name)] = Value(property.GetValue(value));

        // The members a wrapper doesn't use
        if (value is FXEffect { Variants: not null })
        {
            foreach (var list in new[] { "param_list1", "param_list2" })
                fields[list] = new Dictionary<string, object> { ["class_version"] = null, ["unk04"] = 0, ["params"] = Array.Empty<int>() };
            fields["state_map"] = new Dictionary<string, object> { ["class_version"] = null, ["states"] = Array.Empty<int>() };
            var set = new Dictionary<string, object> { ["class_version"] = null };
            for (int i = 1; i <= 5; i++) set[$"vector{i}"] = Array.Empty<int>();
            fields["resource_set"] = set;
        }
        if (value is not FXSerializable serializable)
            return fields;
        switch (value)
        {
            case Param param:
                fields["type"] = type.Name;
                return new Dictionary<string, object> { ["class_version"] = param.ClassVersion, ["file_type"] = param.FileType, ["body"] = fields };
            case Evaluatable:
                var name = type.Name["Evaluatable".Length..];
                fields["type"] = value is EvaluatableBinary ? "Binary" : name is "2" or "3" ? type.Name : name;
                if (value is EvaluatableBinary) fields["operator"] = name;
                return new Dictionary<string, object> { ["class_version"] = serializable.ClassVersion, ["body"] = fields };
        }
        fields["class_version"] = serializable.ClassVersion;
        return fields;
    }

    private static string Snake(string name)
    {
        var text = new StringBuilder();
        for (int i = 0; i < name.Length; i++)
        {
            if (i > 0 && char.IsUpper(name[i]) && char.IsLower(name[i - 1])) text.Append('_');
            text.Append(char.ToLowerInvariant(name[i]));
        }
        return text.ToString();
    }

    private static void MustFail(System.Action action, string what)
    {
        try
        {
            action();
        }
        catch (Exception)
        {
            return;
        }
        throw new InvalidOperationException($"C# should fail: {what}");
    }

    private bool Chance(double chance = 0.5) => Random.NextDouble() < chance;

    private int Int() => Random.Next(6) switch { 0 => int.MinValue, 1 => int.MaxValue, 2 => -1, _ => Random.Next(100000) };

    private float Float() => Random.Next(8) switch { 0 => 0, 1 => float.MaxValue, 2 => 1e-7f, _ => (float)(Random.NextDouble() * 200 - 100) };

    private List<T> List<T>(int count, Func<T> item) => Enumerable.Range(0, count).Select(_ => item()).ToList();

    // ---- Effects ----

    private PrimitiveColor Color() => new(Float(), Float(), Float(), Float());

    private int Count(bool empty) => empty ? 0 : Random.Next(1, 4);

    /// <summary>A param with the body of a DS2 type</summary>
    private Param NewParam(StreamFormat format, int type, int depth, bool empty = false)
    {
        var param = (Param)Activator.CreateInstance(typeof(FFXDLSE).GetNestedType($"Param{type}"));
        foreach (var property in param.GetType().GetProperties(BindingFlags.Instance | BindingFlags.Public | BindingFlags.DeclaredOnly))
        {
            var kind = property.PropertyType;
            object value =
                kind == typeof(int) ? Int() :
                kind == typeof(float) ? Float() :
                kind == typeof(PrimitiveColor) ? Color() :
                kind == typeof(ParamList) ? NewList(format, empty ? 0 : Random.Next(3), depth + 1) :
                kind == typeof(Param) ? AnyParam(format, depth + 1) :
                kind == typeof(List<int>) ? List(Count(empty), Int) :
                kind == typeof(List<TickInt>) ? List(Count(empty), () => new TickInt(Float(), Int())) :
                kind == typeof(List<TickFloat>) ? List(Count(empty), () => new TickFloat(Float(), Float())) :
                kind == typeof(List<TickFloat3>) ? List(Count(empty), () => new TickFloat3(Float(), Float(), Float(), Float())) :
                kind == typeof(List<TickColor>) ? List(Count(empty), () => new TickColor(Float(), Color())) :
                kind == typeof(List<TickColor3>) ? List(Count(empty), () => new TickColor3(Float(), Color(), Color(), Color())) :
                throw new NotSupportedException(kind.Name);
            property.SetValue(param, value);
        }
        return param;
    }

    private Param AnyParam(StreamFormat format, int depth)
    {
        while (true)
        {
            int type = Ds2Types[Random.Next(Ds2Types.Length)];
            int fileType = type;
            if (format == StreamFormat.DES)
            {
                (fileType, type) = Param.DesBodyClass.ElementAt(Random.Next(Param.DesBodyClass.Count));
            }
            if (depth > 3 && type is 37 or 38 or 82 or 84)
                continue;
            var param = NewParam(format, type, depth, Chance(0.1));
            param.FileType = fileType;
            if (format == StreamFormat.DES) param.ClassVersion = Random.Next(1, 3);
            return param;
        }
    }

    private ParamList NewList(StreamFormat format, int count, int depth = 0)
    {
        var list = new ParamList { Unk04 = Int(), Params = List(count, () => AnyParam(format, depth)) };
        if (format == StreamFormat.DES) list.ClassVersion = Random.Next(1, 3);
        return list;
    }

    private Evaluatable NewEvaluatable(int depth)
    {
        Evaluatable Next() => NewEvaluatable(depth + 1);
        return Random.Next(depth > 5 ? 9 : 18) switch
        {
            0 => new EvaluatableConstant { Value = Int() },
            1 => new Evaluatable2 { Unk00 = Int(), ArgIndex = Int() },
            2 => new Evaluatable3 { Unk00 = Int(), ArgIndex = Int() },
            3 => new EvaluatableCurrentTick(),
            4 => new EvaluatableTotalTick(),
            5 => new EvaluatableChildExists(),
            6 => new EvaluatableParentExists(),
            7 => new EvaluatableDistanceFromCamera(),
            8 => new EvaluatableEmittersStopped(),
            9 => new EvaluatableAnd { Left = Next(), Right = Next() },
            10 => new EvaluatableOr { Left = Next(), Right = Next() },
            11 => new EvaluatableGE { Left = Next(), Right = Next() },
            12 => new EvaluatableGT { Left = Next(), Right = Next() },
            13 => new EvaluatableLE { Left = Next(), Right = Next() },
            14 => new EvaluatableLT { Left = Next(), Right = Next() },
            15 => new EvaluatableEQ { Left = Next(), Right = Next() },
            16 => new EvaluatableNE { Left = Next(), Right = Next() },
            _ => new EvaluatableNot { Operand = Next() }
        };
    }

    private State NewState(StreamFormat format) => new()
    {
        Actions = List(Random.Next(3), () => new Action { ID = Int(), ParamList = NewList(format, Random.Next(4)) }),
        Triggers = List(Random.Next(3), () => new Trigger { StateIndex = Int(), Evaluator = NewEvaluatable(0) })
    };

    private FXEffect NewEffect(StreamFormat format, int version)
    {
        return new FXEffect
        {
            ClassVersion = version,
            ID = Int(),
            ParamList1 = NewList(format, Random.Next(4)),
            ParamList2 = NewList(format, Random.Next(4)),
            StateMap = new StateMap { States = List(Random.Next(4), () => NewState(format)) },
            ResourceSet = new ResourceSet
            {
                Vector1 = List(Random.Next(4), Int),
                Vector2 = List(Random.Next(4), Int),
                Vector3 = List(Random.Next(4), Int),
                Vector4 = List(Random.Next(4), Int),
                Vector5 = List(Random.Next(4), Int)
            }
        };
    }

    private FXEffect Wrapper(int version, int count, Func<FXEffect> effect) => new()
    {
        ClassVersion = version,
        ID = Int(),
        Variants = List(count, () => new FXEffect.Variant { Unk00 = (short)Random.Next(-2, 3), Hash = (uint)Random.NextInt64(1L << 32), Effect = effect() })
    };

    /// <summary>One file per type, since each lists the classes it uses</summary>
    private void Types()
    {
        foreach (int type in Ds2Types)
        {
            foreach (bool empty in new[] { false, true })
            {
                var param = NewParam(StreamFormat.DS2, type, 3, empty);
                var hasList = param.GetType().GetProperties().Any(p => p.PropertyType != typeof(string) && p.PropertyType.IsAssignableTo(typeof(IList)) || p.PropertyType == typeof(ParamList));
                if (empty && !hasList) continue;
                var ffx = new FFXDLSE();
                ffx.Effect.ParamList1.Params.Add(param);
                Save($"ds2_type{type:D2}{(empty ? "_empty" : "")}", ffx);
            }
        }
        foreach (var (fileType, type) in Param.DesBodyClass)
        {
            var param = NewParam(StreamFormat.DES, type, 3);
            param.FileType = fileType;
            param.ClassVersion = 1;
            var ffx = new FFXDLSE { Format = StreamFormat.DES };
            ffx.Effect.ParamList1.Params.Add(param);
            Save($"des_type{fileType:D2}", ffx);
        }
        for (int type = 0; type < 100; type++)
        {
            if (type != 0 && Param.DesBodyClass.Values.Contains(type) || !Ds2Types.Contains(type)) continue;
            var ffx = new FFXDLSE { Format = StreamFormat.DES };
            ffx.Effect.ParamList1.Params.Add(NewParam(StreamFormat.DS2, type, 3, true));
            MustFail(() => ffx.Write(), $"DES has no type for {type}");
        }
        // The class of the inner param is listed before that of the outer one
        foreach (var (name, param) in new (string, Param)[]
        {
            ("ds2_type82_tick", new Param82 { Param = new Param70 { Tick = 1.5f }, Float = 2 }),
            ("ds2_type84_tick", new Param84 { Param = new Param70 { Tick = 1.5f }, Color = new PrimitiveColor(1, 2, 3, 4) })
        })
        {
            var ffx = new FFXDLSE();
            ffx.Effect.ParamList1.Params.Add(param);
            Save(name, ffx);
        }
    }

    private void Structures()
    {
        Save("ds2_empty", new FFXDLSE());
        Save("des_empty", new FFXDLSE { Format = StreamFormat.DES });
        foreach (int version in new[] { 3, 4, 5 })
        {
            var ffx = new FFXDLSE { Format = StreamFormat.DES, Effect = NewEffect(StreamFormat.DES, version) };
            Save($"des_v{version}", ffx);
        }

        Save("des_wrapper_empty", new FFXDLSE { Format = StreamFormat.DES, Effect = Wrapper(4, 0, null) });
        Save("des_wrapper", new FFXDLSE { Format = StreamFormat.DES, Effect = Wrapper(4, 3, () => NewEffect(StreamFormat.DES, Random.Next(3, 5))) });
        Save("des_wrapper_nested", new FFXDLSE
        {
            Format = StreamFormat.DES,
            Effect = Wrapper(3, 2, () => Wrapper(5, 1, () => NewEffect(StreamFormat.DES, 3)))
        });

        // DS2 can't read this one back
        var ds2 = new FFXDLSE { Effect = Wrapper(5, 1, () => new FXEffect()) };
        MustFail(() => FFXDLSE.Read(ds2.Write()), "a wrapper in DS2");
    }

    private void RandomEffects()
    {
        for (int i = 0; i < 12; i++)
        {
            Save($"ds2_random{i}", new FFXDLSE { Effect = NewEffect(StreamFormat.DS2, 5) });
            Save($"des_random{i}", new FFXDLSE { Format = StreamFormat.DES, Effect = NewEffect(StreamFormat.DES, Random.Next(3, 5)) });
        }
    }

    /// <summary>Class lists in another order, with classes that aren't used, unknown or listed twice, and data at the end</summary>
    private void Tables()
    {
        foreach (var format in new[] { StreamFormat.DS2, StreamFormat.DES })
        {
            var ffx = new FFXDLSE { Format = format, Effect = NewEffect(format, 4 + (format == StreamFormat.DS2 ? 1 : 0)) };
            var bytes = ffx.Write();
            Save<FFXDLSE>($"ffxdlse/{format.ToString().ToLowerInvariant()}_trailing", [.. bytes, 1, 2, 3, 4, 5], Values);

            var used = new ClassTable(format);
            Call(ffx.Effect, "AddClassNames", used);
            var table = new ClassTable(format) { "SomethingElse", "" };
            table.AddRange(Enumerable.Reverse(used));
            table.AddRange(used.Take(3));
            table.Add("FXSerializablePrimitive<FXTick>");

            var bw = new BinaryWriterEx(false);
            bw.WriteBytes(bytes[..(format == StreamFormat.DS2 ? 21 : 8)]);
            bw.WriteInt16((short)table.Count);
            foreach (var name in table)
            {
                bw.WriteInt32(name.Length);
                bw.WriteASCII(name);
            }
            Call(ffx.Effect, "Write", bw, table);
            Save<FFXDLSE>($"ffxdlse/{format.ToString().ToLowerInvariant()}_class_order", bw.FinishBytes(), Values);

            // Classes that aren't listed have number 0
            bw = new BinaryWriterEx(false);
            bw.WriteBytes(bytes[..(format == StreamFormat.DS2 ? 21 : 8)]);
            bw.WriteInt16(-1);
            Call(ffx.Effect, "Write", bw, new ClassTable(format));
            Save<FFXDLSE>($"ffxdlse/{format.ToString().ToLowerInvariant()}_no_classes", bw.FinishBytes(), Values);
        }
    }

    private static void Call(object target, string name, params object[] arguments)
    {
        var method = target.GetType().GetMethods(BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public)
            .First(m => m.Name == name && m.GetParameters().Length == arguments.Length);
        method.Invoke(target, arguments);
    }

    private void SetVersions(object value)
    {
        if (value is IList list)
        {
            foreach (var item in list) SetVersions(item);
            return;
        }
        if (value is null or string || value.GetType().IsPrimitive) return;
        if (value is FXSerializable serializable) serializable.ClassVersion = Random.Next(1, 7);
        foreach (var property in value.GetType().GetProperties(BindingFlags.Instance | BindingFlags.Public))
            SetVersions(property.GetValue(value));
    }

    private void Lenient()
    {
        for (int i = 0; i < 6; i++)
        {
            var ffx = new FFXDLSE { Effect = NewEffect(StreamFormat.DS2, 5) };
            SetVersions(ffx.Effect);
            Save<FFXDLSE>($"ffxdlse_lenient/ds2_versions{i}", ffx.Write(), Values, true);
        }
        foreach (var format in new[] { StreamFormat.DS2, StreamFormat.DES })
        {
            var ffx = new FFXDLSE { Format = format, Effect = NewEffect(format, format == StreamFormat.DS2 ? 5 : 4) };
            var bytes = ffx.Write();
            for (int i = 4; i < (format == StreamFormat.DS2 ? 21 : 8); i++) bytes[i] = 7;
            bytes[^1] = 7;
            Save<FFXDLSE>($"ffxdlse_lenient/{format.ToString().ToLowerInvariant()}_header", bytes, Values, true);
        }
    }

    /// <summary>Objects without a version of their own, which the Rust test makes as well</summary>
    private void New()
    {
        foreach (var format in new[] { StreamFormat.DS2, StreamFormat.DES })
        {
            var ffx = new FFXDLSE { Format = format };
            ffx.Effect.ID = 7;
            foreach (int type in Ds2Types)
                if (format == StreamFormat.DS2 || Param.DesBodyClass.Values.Contains(type))
                    ffx.Effect.ParamList1.Params.Add((Param)Activator.CreateInstance(typeof(FFXDLSE).GetNestedType($"Param{type}")));
            ffx.Effect.ParamList1.Unk04 = 5;
            ffx.Effect.ResourceSet.Vector2.Add(3);
            var state = new State();
            state.Actions.Add(new Action { ID = 9 });
            state.Triggers.Add(new Trigger { StateIndex = 1, Evaluator = new EvaluatableNot { Operand = new EvaluatableTotalTick() } });
            ffx.Effect.StateMap.States.Add(state);
            Fixtures.Bytes($"ffxdlse_edited/new_{format.ToString().ToLowerInvariant()}.bin", ffx.Write());
        }

        var wrapper = new FFXDLSE { Format = StreamFormat.DES, Effect = new FXEffect { ID = 8, Variants = [new FXEffect.Variant { Hash = 6, Effect = new FXEffect { ID = 8 } }] } };
        Fixtures.Bytes("ffxdlse_edited/new_wrapper.bin", wrapper.Write());
        // Not a file C# can read
        wrapper = new FFXDLSE { Effect = new FXEffect { ID = 8, Variants = [new FXEffect.Variant { Hash = 6, Effect = new FXEffect { ID = 8 } }] } };
        Fixtures.Bytes("ffxdlse_edited/new_wrapper_ds2.bin", wrapper.Write());
    }

    /// <summary>Every constant param and its value, and the file after setting others</summary>
    private void Edited()
    {
        var ffx = new FFXDLSE();
        foreach (int type in Ds2Types)
            ffx.Effect.ParamList1.Params.Add(NewParam(StreamFormat.DS2, type, 3));
        ffx.Effect.StateMap = NewEffect(StreamFormat.DS2, 5).StateMap;
        ffx.Effect.StateMap.States.Add(NewState(StreamFormat.DS2));
        Save("ds2_all_types", ffx);

        ffx = FFXDLSE.Read(ffx.Write());
        var view = FfxActionView.ForEffect(new FfxSchema(), FfxGame.DS2, ffx.Effect, 1);
        Json("ffxdlse_edited/values.json", Enumerable.Range(0, view.Count).Select(i => ConstantValue(view.GetValue(i))));
        object[] values = [77, 7.5f, new Vector4(1, 2, 3, 4), new[] { 8, 9 }, new Vector2(5, 6)];
        for (int i = 0; i < view.Count; i++)
            if (values.Count(v => view.SetValue(i, v)) != (view.GetValue(i) == null ? 0 : 1))
                throw new InvalidOperationException($"param {i} took another number of values");
        ffx.Effect.StateMap.States.RemoveAt(0);
        ffx.Effect.StateMap.States.Add(new State { Actions = [new Action { ID = 1, ParamList = new ParamList { Params = [new Param7 { Float = 2 }] } }] });
        Fixtures.Bytes("ffxdlse_edited/ds2_all_types.bin", ffx.Write());
    }

    private static object ConstantValue(object value) => value switch
    {
        null => null,
        int v => new Dictionary<string, object> { ["Int"] = v },
        float v => new Dictionary<string, object> { ["Float"] = v },
        int[] v => new Dictionary<string, object> { ["Ints"] = v },
        Vector2 v => new Dictionary<string, object> { ["Floats"] = new { x = v.X, y = v.Y } },
        Vector4 v => new Dictionary<string, object> { ["Color"] = new { x = v.X, y = v.Y, z = v.Z, w = v.W } },
        _ => throw new NotSupportedException()
    };

    /// <summary>The conditions as text</summary>
    private void Texts()
    {
        var ffx = new FFXDLSE();
        ffx.Effect.StateMap.States.Add(new State { Triggers = List(60, () => new Trigger { Evaluator = NewEvaluatable(2) }) });
        Save("ds2_triggers", ffx);
        var triggers = ffx.Effect.StateMap.States[0].Triggers;
        if (triggers.SelectMany(t => Names(t.Evaluator)).Distinct().Count() != 18)
            throw new InvalidOperationException("Not every evaluatable is there");
        Json("ffxdlse_edited/texts.json", triggers.Select(t => t.Evaluator.ToString()));

        static IEnumerable<string> Names(Evaluatable e) => (e switch
        {
            EvaluatableBinary b => Names(b.Left).Concat(Names(b.Right)),
            EvaluatableUnary u => Names(u.Operand),
            _ => []
        }).Append(e.GetType().Name);
    }

    // ---- Schema ----

    /// <summary>Part of the real schema, with a few cases added that it doesn't have</summary>
    private void Schema()
    {
        var path = Path.Join(Fixtures.Directory, "..", "..", "..", "..", "..", "src", "Smithbox.Data", "Assets", "FXR", "ffx_schema.json");
        var root = JsonNode.Parse(File.ReadAllText(path)).AsObject();
        void Keep(string section, int count, Func<JsonNode, bool> always)
        {
            var items = root[section].AsObject();
            var keep = items.Where(p => always(p.Value)).Take(count / 2).Concat(items.Take(count / 2)).Select(p => p.Key).ToHashSet();
            foreach (var key in items.Select(p => p.Key).Where(k => !keep.Contains(k)).ToList()) items.Remove(key);
        }
        Keep("actions", 16, a => a.ToJsonString().Contains("\"variants\"") || a.ToJsonString().Contains("\"unit\""));
        Keep("nodeTypes", 6, a => a.ToJsonString().Contains("\"variants\""));
        Keep("enums", 8, a => true);
        root["actions"]["1000000"] = JsonNode.Parse("""
            {
              "desc": 5,
              "games": {
                "BB": "DES", "DS1R": "DS1", "XYZ": {}, "DS2S": "XYZ",
                "DS1": {
                  "paramCounts": [1, 3, 4, 5],
                  "params": [{ "name": "a", "types": [1, 40] }, { "types": [7], "min": -1.5, "max": 1e10, "seen": [1, 0.1] }, {}],
                  "variants": {
                    "4": { "from": 1, "params": [{ "name": "b", "types": [1] }, { "types": [1] }, { "name": "a", "types": [1] }] },
                    "5": { "from": 9, "params": [{ "name": "c", "types": [1] }] },
                    "3": { "params": [] }, "x": 1, "6": { "from": -1 }
                  }
                },
                "DS2": { "variants": [] }
              }
            }
            """);
        root["enums"]["Extra"] = JsonNode.Parse("""{ "members": { "a": { "value": 1.5 }, "b": { "value": -3, "desc": "d" }, "c": {}, "d": { "value": 3000000000 } } }""");
        var json = root.ToJsonString(JsonOptions);
        Fixtures.Bytes("ffxdlse_schema/schema.json", Encoding.UTF8.GetBytes(json));

        var schema = FfxSchema.Parse(json);
        Json("ffxdlse_schema/values.json", new Dictionary<string, object>
        {
            ["value_types"] = schema.ValueTypes.ToDictionary(p => p.Key, p => new { id = p.Value.Id, name = p.Value.Name, kind = p.Value.Kind, source = p.Value.Source, desc = p.Value.Desc }),
            ["des_value_types"] = schema.DesValueTypes,
            ["evaluators"] = schema.Evaluators,
            ["actions"] = schema.Actions.ToDictionary(p => p.Key, p => ActionValue(p.Value)),
            ["enums"] = schema.Enums.ToDictionary(p => p.Key, p => new
            {
                name = p.Value.Name, desc = p.Value.Desc,
                members = p.Value.Members.Select(m => new { name = m.Name, value = m.Value, desc = m.Desc })
            }),
            ["effect_params"] = schema.EffectParams.ToDictionary(p => p.Key, p => ActionValue(p.Value)),
            ["node_types"] = schema.NodeTypes.ToDictionary(p => p.Key, p => ActionValue(p.Value))
        });

        var views = new List<object>();
        foreach (var action in schema.Actions.Keys.Append(-5))
            foreach (var game in Enum.GetValues<FfxGame>())
            {
                var layout = schema.Layout(action, game);
                foreach (int count in (layout?.ParamCounts ?? [2]).Append(0).Append(6).Distinct())
                {
                    var slots = schema.Layout(action, game, count)?.Params;
                    var types = Enumerable.Range(0, count).Select(i => slots != null && i < slots.Count && slots[i].Types.Length > 0 ? slots[i].Types[^1] : 1).ToArray();
                    if (count > 0 && Chance(0.2)) types[Random.Next(count)] = 85;
                    var view = new FfxActionView(schema, game, action, new ParamList { Params = types.Select(t => (Param)new Param1 { FileType = t }).ToList() });
                    var names = Enumerable.Range(0, count + 1).Select(view.NameOf).ToArray();
                    views.Add(new
                    {
                        action, game = game.ToString(), types, fits = view.Fits, misfit = view.Misfit(), names,
                        indexes = names.Select(view.IndexOf), kinds = Enumerable.Range(0, count).Select(i => view.TypeOf(i)?.Kind)
                    });
                }
            }
        Json("ffxdlse_schema/views.json", views);
    }

    private static object ActionValue(FfxActionDef def) => new
    {
        key = def.Key, id = def.Id, name = def.Name, category = def.Category, source = def.Source, desc = def.Desc,
        games = def.Games.ToDictionary(p => p.Key.ToString(), p => new
        {
            param_counts = p.Value.ParamCounts,
            @params = p.Value.Params.Select(ParamValue),
            variants = p.Value.Variants.ToDictionary(v => v.Key, v => new { count = v.Value.Count, from = v.Value.From, @params = v.Value.Params.Select(ParamValue) })
        })
    };

    private static object ParamValue(FfxParamDef def) => new
    {
        index = def.Index, name = def.Name, types = def.Types, min = def.Min, max = def.Max, seen = def.Seen,
        desc = def.Desc, unit = def.Unit, @enum = def.Enum
    };

    // ---- ESD ----

    private byte[] Bytes(int length)
    {
        var bytes = new byte[length];
        Random.NextBytes(bytes);
        return bytes;
    }

    private void SaveEsd(string name, ESDDLSE esd) => Save<ESDDLSE>($"ffxdlse_esd/{name}", esd.Write(), Values);

    /// <summary>Lays out the objects as Rust does: in lists, in the order they are first used</summary>
    private static object Values(ESDDLSE esd)
    {
        var lists = new Dictionary<Type, List<object>> { [typeof(ESDDLSE.MapState)] = [], [typeof(ESDDLSE.Transition)] = [], [typeof(ESDDLSE.Event)] = [] };
        var values = new Dictionary<object, Dictionary<string, object>>(ReferenceEqualityComparer.Instance);
        var places = new Dictionary<object, int>(ReferenceEqualityComparer.Instance);
        var owners = new List<object>();

        List<int> Places<T>(IEnumerable<T> items) => items.Select(i => PlaceOf(i)).ToList();
        int PlaceOf(object item)
        {
            if (places.TryGetValue(item, out int place)) return place;
            var list = lists[item is ESDDLSE.Event ? typeof(ESDDLSE.Event) : item.GetType()];
            place = places[item] = list.Count;
            var value = values[item] = new Dictionary<string, object>();
            list.Add(item switch
            {
                ESDDLSE.ExternalEvent => new Dictionary<string, object> { ["External"] = value },
                ESDDLSE.HostEvent => new Dictionary<string, object> { ["Host"] = value },
                _ => value
            });
            if (item is ESDDLSE.Transition or ESDDLSE.HostEvent) owners.Add(item);
            switch (item)
            {
                case ESDDLSE.MapState state:
                    value["id"] = state.Id;
                    value["transitions"] = Places(state.Transitions);
                    value["entry_events"] = Places(state.EntryEvents);
                    value["exit_events"] = Places(state.ExitEvents);
                    break;
                case ESDDLSE.Transition transition:
                    value["evaluator"] = transition.Evaluator.Select(b => (int)b).ToArray();
                    value["pass_events"] = Places(transition.PassEvents);
                    break;
                case ESDDLSE.ExternalEvent e:
                    value["command_id"] = e.CommandId;
                    value["args"] = e.Args.Select(a => a.Select(b => (int)b).ToArray()).ToArray();
                    break;
            }
            return place;
        }

        var maps = esd.Maps.Select(m => new Dictionary<string, object>
        {
            ["id"] = m.Id,
            ["initial"] = m.Initial == null ? null : PlaceOf(m.Initial),
            ["states"] = Places(m.States),
            ["transitions"] = Places(m.Transitions)
        }).ToList();
        for (int i = 0; i < owners.Count; i++)
        {
            var target = owners[i] is ESDDLSE.Transition t ? t.Target : ((ESDDLSE.HostEvent)owners[i]).Target;
            values[owners[i]]["target"] = target switch
            {
                null => null,
                ESDDLSE.MapState => new Dictionary<string, object> { ["State"] = PlaceOf(target) },
                _ => new Dictionary<string, object> { ["Transition"] = PlaceOf(target) }
            };
        }
        return new Dictionary<string, object>
        {
            ["header_a"] = esd.HeaderA,
            ["tail_value"] = esd.TailValue.Select(b => (int)b).ToArray(),
            ["maps"] = maps,
            ["states"] = lists[typeof(ESDDLSE.MapState)],
            ["transitions"] = lists[typeof(ESDDLSE.Transition)],
            ["events"] = lists[typeof(ESDDLSE.Event)]
        };
    }

    private ESDDLSE.ExternalEvent Command(int args) => new() { CommandId = Int(), Args = List(args, () => Bytes(Random.Next(6))) };

    private ESDDLSE NewEsd(int mapCount, bool hostEvents)
    {
        var esd = new ESDDLSE { HeaderA = (uint)Random.NextInt64(1L << 32), TailValue = Bytes(8) };
        for (int i = 0; i < mapCount; i++)
        {
            var commands = List(10, () => Command(Random.Next(7)));
            List<ESDDLSE.Event> Events() => List(Random.Next(4), () => (ESDDLSE.Event)commands[Random.Next(commands.Count)]);
            var states = List(Random.Next(1, 6), () => new ESDDLSE.MapState { Id = Int(), EntryEvents = Events(), ExitEvents = Events() });
            var transitions = List(Random.Next(12), () => new ESDDLSE.Transition { Evaluator = Bytes(Random.Next(12)), PassEvents = Events() });
            ESDDLSE.ITarget State() => Chance(0.2) ? null : states[Random.Next(states.Count)];
            foreach (var transition in transitions)
            {
                transition.Target = State();
                foreach (var state in states)
                    if (Chance(0.3)) state.Transitions.Add(transition);
            }
            if (hostEvents)
            {
                foreach (var state in states)
                {
                    var subconditions = List(Random.Next(1, 4), () => new ESDDLSE.Transition { Evaluator = Bytes(3), PassEvents = Events(), Target = State() });
                    var events = subconditions.Skip(1).Select(s => (ESDDLSE.Event)new ESDDLSE.HostEvent { Target = s }).Append(new ESDDLSE.HostEvent()).ToList();
                    state.Transitions.Add(new ESDDLSE.Transition { PassEvents = events, Target = subconditions[0] });
                    if (Chance()) transitions.AddRange(subconditions);
                }
            }
            esd.Maps.Add(new ESDDLSE.Map { Id = Int(), Initial = states[0], States = states, Transitions = transitions });
        }
        return esd;
    }

    private void Esd()
    {
        SaveEsd("empty", new ESDDLSE());
        var esd = new ESDDLSE { Maps = [new ESDDLSE.Map { Id = -1 }] };
        SaveEsd("empty_map", esd);
        esd.Maps[0].States.Add(new ESDDLSE.MapState());
        esd.Maps[0].Transitions.Add(new ESDDLSE.Transition());
        SaveEsd("empty_objects", esd);

        // Host events that aren't linked as usual: outside a transition, shared, and leading to a state
        var host = new ESDDLSE.HostEvent { Target = esd.Maps[0].States[0] };
        esd.Maps[0].States[0].EntryEvents.Add(host);
        esd.Maps[0].States[0].ExitEvents.AddRange([host, Command(6)]);
        SaveEsd("host_events", esd);

        for (int i = 0; i < 6; i++)
        {
            SaveEsd($"random{i}", NewEsd(i, false));
            SaveEsd($"random_host_events{i}", NewEsd(i + 1, true));
        }

        // States that aren't in the map's list, with a host event C# doesn't find when it lists the classes
        var outside = new ESDDLSE.MapState { Id = 5, EntryEvents = [Command(1)], Transitions = [new ESDDLSE.Transition { Target = new ESDDLSE.MapState { Id = 6 } }] };
        esd = new ESDDLSE { Maps = [new ESDDLSE.Map { Transitions = [new ESDDLSE.Transition { Target = outside }] }] };
        SaveEsd("outside_states", esd);
        outside.ExitEvents.Add(new ESDDLSE.HostEvent());
        MustFail(() => esd.Write(), "a host event in a state outside the map");

        MustFail(() => new ESDDLSE { Maps = [new ESDDLSE.Map { States = [new ESDDLSE.MapState { EntryEvents = [Command(7)] }] }] }.Write(), "7 arguments");
        OddEsd();

        // A seventh argument in the file, and a byte after the end. The Rust test makes the same changes
        esd = new ESDDLSE { Maps = [new ESDDLSE.Map { States = [new ESDDLSE.MapState { EntryEvents = [new ESDDLSE.ExternalEvent { CommandId = 0x11223344, Args = List(6, () => new byte[1]) }] }] }] };
        SaveEsd("six_args", esd);
        var changed = esd.Write();
        MustFail(() => ESDDLSE.Read((byte[])[.. changed, 0]), "a byte after the end");
        int args = changed.AsSpan().IndexOf((byte[])[0x11, 0x22, 0x33, 0x44, 0, 0, 0, 7]);
        changed[args + 7] = 8;
        MustFail(() => ESDDLSE.Read((byte[])[.. changed[..(args + 8)], .. changed[(args + 8)..(args + 15)], .. changed[(args + 8)..]]), "7 arguments in a file");

        var bytes = NewEsd(2, true).Write();
        bytes[7] = 1;
        Fixtures.Bytes("ffxdlse_edited/esd_version21.bin", bytes);
        MustFail(() => ESDDLSE.Read(bytes), "version 2.1");
    }

    /// <summary>IDs with gaps, other counts in the header, and classes in another order, unknown or listed twice</summary>
    private void OddEsd()
    {
        string[] classes = ["", "buffer", "EzStateExternalEventT<ES_EVENT_PARAM_NUM_6>", "DLVector", "Other", "EzStateTransitionHostEvent", "EzStateTransition", "EzStateMapState", "DLVector", "EzStateMap", "EzStateProject"];
        var bw = new BinaryWriterEx(true);
        bw.WriteASCII("DLSE");
        bw.WriteUInt16(2);
        bw.WriteUInt16(3);
        bw.WriteUInt32s([1, 2, 3]);
        bw.WriteUInt16((ushort)classes.Length);
        foreach (var name in classes)
        {
            bw.WriteInt32(name.Length);
            bw.WriteASCII(name);
        }
        void Tag(string name) => bw.WriteUInt16((ushort)(1 + (name == "DLVector" ? 8 : Array.IndexOf(classes, name))));
        void Object(string name, int version)
        {
            Tag(name);
            bw.WriteInt32(version);
        }
        void Pointer(string name, uint id)
        {
            Tag(name);
            bw.WriteUInt32(id);
        }
        void Vector(uint count)
        {
            Tag("DLVector");
            bw.WriteUInt32(count);
        }
        void Transition(uint id)
        {
            Pointer("EzStateTransition", id);
            Object("EzStateTransition", 3);
            Tag("buffer");
            bw.WriteInt32(2);
            bw.WriteUInt16(0x1234);
        }
        Object("EzStateProject", 2);
        Vector(1);
        Pointer("EzStateMap", 5);
        Object("EzStateMap", 2);
        bw.WriteInt32(77);
        Pointer("EzStateMapState", 0);
        Vector(1);
        Pointer("EzStateMapState", 0xFFFFFFFF);
        Object("EzStateMapState", 2);
        bw.WriteInt32(1);
        Vector(1);
        Transition(100);
        Vector(1);
        Pointer("EzStateTransitionHostEvent", 200);
        Object("EzStateTransitionHostEvent", 1);
        Vector(0);
        Vector(0);
        Vector(0);
        bw.WriteUInt64(0x0102030405060708);
        // The targets of 100, 200 and 300. 50 comes too late for one.
        Transition(50);
        Vector(0);
        Transition(300);
        Vector(0);
        Pointer("EzStateTransition", 0);
        Save<ESDDLSE>("ffxdlse_esd/odd_ids", bw.FinishBytes(), Values);
    }

    // ---- Damaged files ----

    /// <summary>
    /// What C# makes of files with one byte changed, or cut short: whether it can read them, and a hash of what it writes
    /// then. The lenient ones are read with the "Ignore asserts" setting on.
    /// </summary>
    private void Damaged()
    {
        // Lists get the capacity a damaged count says, which could be all the memory there is.
        // Running out counts as unreadable: such a file ends before its list does.
        AppContext.SetData("GCHeapHardLimit", 1UL << 29);
        GC.RefreshMemoryLimit();

        var text = new StringBuilder();
        void Folder<T>(string folder) where T : SoulsFile<T>, new()
        {
            foreach (var path in Directory.GetFiles(Path.Join(Fixtures.Directory, folder), "*.bin").Order(StringComparer.Ordinal))
            {
                var bytes = File.ReadAllBytes(path);
                text.Append($">{folder}/{Path.GetFileNameWithoutExtension(path)}\n");
                for (int i = 0; i < 24; i++)
                {
                    int position = Random.Next(bytes.Length);
                    byte old = bytes[position];
                    byte value = Random.Next(6) switch
                    {
                        0 => 0,
                        1 => 1,
                        2 => 0xFF,
                        3 => (byte)(old + 4),
                        4 => (byte)(old ^ 1 << Random.Next(8)),
                        _ => (byte)Random.Next(256)
                    };
                    bytes[position] = value;
                    var cut = i % 12 == 11;
                    var lenient = i % 3 != 0;
                    var outcome = Outcome<T>(cut ? bytes[..position] : bytes, lenient);
                    text.Append($"{position:X} {(cut ? "cut" : value.ToString("X"))} {outcome}{(lenient ? " lenient" : "")}\n");
                    bytes[position] = old;
                }
            }
        }
        Folder<FFXDLSE>("ffxdlse");
        Folder<ESDDLSE>("ffxdlse_esd");
        Fixtures.Bytes("ffxdlse_damaged.txt", Encoding.ASCII.GetBytes(text.ToString()));
    }

    private static string Outcome<T>(byte[] bytes, bool lenient) where T : SoulsFile<T>, new()
    {
        T file;
        try
        {
            BinaryReaderEx.IgnoreAsserts = lenient;
            file = SoulsFile<T>.Read(bytes);
        }
        catch (Exception)
        {
            return "unreadable";
        }
        finally
        {
            BinaryReaderEx.IgnoreAsserts = false;
        }
        try
        {
            uint hash = 2166136261;
            foreach (byte b in file.Write()) hash = (hash ^ b) * 16777619;
            return hash.ToString("X8");
        }
        catch (Exception)
        {
            return "unwritable";
        }
    }
}
