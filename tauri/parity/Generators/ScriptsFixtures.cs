using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;
using SoulsFormats;

namespace Smithbox.Parity;

/// <summary>
/// FMG, EMEVD, EMELD, ESD, TAE, GPARAM and Lua files. Each &lt;name&gt;.bin comes with the values C# reads from it, named and
/// laid out as the Rust types serialize, and with &lt;name&gt;.written when C# writes something else than it read.
/// </summary>
public sealed class ScriptsFixtures : IFixtureGenerator
{
    public string Crate => "sb-scripts";

    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        IncludeFields = true,
        Converters = { new JsonStringEnumConverter() }
    };

    private Fixtures Fixtures;
    private Random Random;

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        Fixtures = fixtures;

        foreach (var generate in new Action[] { Fmg, Emevd, Emeld, Lua, Gparam, Esd, Tae, TaeTemplates, TaeFloats, Args, Damaged })
        {
            Random = new Random(12345);
            generate();
        }
    }

    // ---- Shared ----

    private void Save<T>(string name, T file, Func<T, object> values) where T : SoulsFile<T>, new()
    {
        Save(name, file.Write(), values);
    }

    private void Save<T>(string name, byte[] bytes, Func<T, object> values) where T : SoulsFile<T>, new()
    {
        Fixtures.Bytes($"{name}.bin", bytes);

        var read = SoulsFile<T>.Read(bytes);
        Json($"{name}.json", values(read));

        var written = read.Write();
        if (!written.AsSpan().SequenceEqual(bytes))
        {
            Console.WriteLine($"{name}: C# writes it differently than it was read");
            Fixtures.Bytes($"{name}.written", written);
        }
        else
        {
            // One from an earlier run would be taken for what C# writes now
            File.Delete(Path.Join(Fixtures.Directory, $"{name}.written"));
        }
    }

    /// <summary>What C# writes after a change that the Rust test makes as well</summary>
    private void SaveEdited<T>(string name, string source, Action<T> edit) where T : SoulsFile<T>, new()
    {
        var file = SoulsFile<T>.Read(File.ReadAllBytes(Path.Join(Fixtures.Directory, $"{source}.bin")));
        edit(file);
        Fixtures.Bytes($"edited/{name}.bin", file.Write());
    }

    /// <summary>On one line, since the bytes would take a line each</summary>
    private void Json(string name, object value)
    {
        Fixtures.Bytes(name, JsonSerializer.SerializeToUtf8Bytes(value, JsonOptions));
    }

    private static object Field(object target, string name)
    {
        return Member(target, name).GetValue(target);
    }

    private static void SetField(object target, string name, object value)
    {
        Member(target, name).SetValue(target, value);
    }

    private static FieldInfo Member(object target, string name)
    {
        return target.GetType().GetField(name, BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public)
            ?? throw new MissingFieldException(target.GetType().Name, name);
    }

    private static int[] Ints(IEnumerable<byte> bytes) => bytes?.Select(b => (int)b).ToArray();

    private byte[] Bytes(int length)
    {
        var bytes = new byte[length];
        Random.NextBytes(bytes);
        return bytes;
    }

    private bool Chance(double chance = 0.5) => Random.NextDouble() < chance;

    private float Number() => MathF.Round((float)(Random.NextDouble() * 200 - 100), 3);

    private string Text(bool latin = false)
    {
        string[] texts = latin
            ? ["", "a", "Goal_c1000", "Battle Interrupt", "x1"]
            : ["", "a", "Estus Flask", "エスト瓶", "<?keyicon@31?>：決定\nline 2", "é😀", "―――", " "];
        return texts[Random.Next(texts.Length)];
    }

    // ---- FMG ----

    private void Fmg()
    {
        foreach (var version in Enum.GetValues<FMG.FMGVersion>())
        {
            foreach (var bigEndian in new[] { false, true })
            {
                foreach (var unicode in new[] { true, false })
                {
                    var name = $"fmg/{version}_{(bigEndian ? "be" : "le")}_{(unicode ? "utf16" : "sjis")}";
                    var fmg = new FMG(version) { BigEndian = bigEndian, Unicode = unicode };

                    if (unicode)
                        Save($"{name}_empty", fmg, FmgValues);

                    // Out of order, in runs with gaps, with IDs that have no text
                    foreach (var start in new[] { 1000, -5, 7000, 20, int.MaxValue - 3 })
                    {
                        for (int i = 0; i < Random.Next(1, 12); i++)
                        {
                            if (Chance(0.8))
                                fmg.Entries.Add(new FMG.Entry(fmg, start < 0 || start > 7000 ? start + i % 4 : start + i, Chance(0.2) ? null : Text()));
                        }
                    }
                    fmg.Entries = fmg.Entries.DistinctBy(e => e.ID).ToList();
                    Save(name, fmg, FmgValues);
                }
            }
        }

        SaveEdited<FMG>("fmg", "fmg/DarkSouls3_le_utf16", fmg =>
        {
            fmg[1000] = "changed";
            fmg[999] = "added";
            fmg[7001] = null;
        });
    }

    private static object FmgValues(FMG fmg) => new
    {
        entries = fmg.Entries.Select(e => new { id = e.ID, text = e.Text }),
        version = fmg.Version,
        big_endian = fmg.BigEndian,
        unicode = fmg.Unicode
    };

    // ---- EMEVD ----

    private void Emevd()
    {
        foreach (var format in Enum.GetValues<EMEVD.Game>())
        {
            Save($"emevd/{format}_empty", new EMEVD(format), EmevdValues);

            var emevd = new EMEVD(format) { StringData = Bytes(37) };
            for (int i = 0; i < 3; i++)
                emevd.LinkedFileOffsets.Add(Random.Next(30));

            for (int i = 0; i < 25; i++)
            {
                var evt = new EMEVD.Event(i == 0 ? 0 : Random.Next(int.MaxValue), (EMEVD.Event.RestBehaviorType)(i % 4));
                for (int j = 0; j < Random.Next(12); j++)
                {
                    var instruction = new EMEVD.Instruction(Random.Next(3000), Random.Next(100))
                    {
                        ArgData = Bytes(Chance(0.2) ? 0 : 4 * Random.Next(1, 8))
                    };
                    // The length isn't always a multiple of 4
                    if (Chance(0.1))
                        instruction.ArgData = Bytes(Random.Next(1, 9));
                    if (Chance(0.2))
                        instruction.Layer = 1u << Random.Next(4);
                    evt.Instructions.Add(instruction);
                }
                for (int j = 0; Chance() && j < Random.Next(6); j++)
                    evt.Parameters.Add(new EMEVD.Parameter(Random.Next(12), Random.Next(20), Random.Next(20), 4) { UnkID = j + 1 });
                if (Chance(0.3))
                    evt.EmptyParametersOffset = 0;
                emevd.Events.Add(evt);
            }
            Save($"emevd/{format}", emevd, EmevdValues);

            // Values that need all their bits
            var wide = new EMEVD(format) { StringData = Bytes(3), LinkedFileOffsets = [Random.Next(), Random.Next()] };
            for (int i = 0; i < 4; i++)
            {
                var evt = new EMEVD.Event(Wide(format), (EMEVD.Event.RestBehaviorType)(3 - i));
                evt.Instructions.Add(new EMEVD.Instruction(-Random.Next(), -Random.Next()) { ArgData = Bytes(i), Layer = (uint)Random.NextInt64(1L << 32) });
                evt.Parameters.Add(new EMEVD.Parameter(Wide(format), Wide(format), Wide(format), -Random.Next()) { UnkID = -Random.Next() });
                wide.Events.Add(evt);
            }
            Save($"emevd/{format}_wide", wide, EmevdValues);
        }

        // Empty sections past the end of the file
        var bytes = new EMEVD(EMEVD.Game.Sekiro) { StringData = [1, 2, 3, 4] }.Write();
        BitConverter.GetBytes(0L).CopyTo(bytes, 0x70);
        BitConverter.GetBytes(0x5000L).CopyTo(bytes, 0x78);
        BitConverter.GetBytes(0x5000L).CopyTo(bytes, 0x68);
        Save<EMEVD>("emevd/Sekiro_past_end", bytes, EmevdValues);

        SaveEdited<EMEVD>("emevd", "emevd/DarkSouls3", emevd =>
        {
            emevd.Events.RemoveAt(3);
            emevd.Events[0].Instructions.Insert(0, new EMEVD.Instruction(2003, 66) { ArgData = [1, 0, 0, 0], Layer = 77 });
            emevd.Events[0].Parameters.Clear();
            emevd.Events[1].Parameters.Add(new EMEVD.Parameter(1, 2, 3, 4));
        });

        // Names go in where there is none, the last one for an ID that comes twice
        var names = SoulsFile<EMEVD>.Read(File.ReadAllBytes(Path.Join(Fixtures.Directory, "emevd/Sekiro.bin")));
        EMELD Names(params string[] texts) =>
            new(EMEVD.Game.Sekiro) { Events = texts.Select((t, i) => new EMELD.Event(names.Events[i % 3].ID, t)).ToList() };
        names.ImportEMELD(Names("a", "b", "c", "last"));
        names.ImportEMELD(Names("not used"));
        Fixtures.Bytes("edited/emeld_exported.bin", names.ExportEMELD().Write());
        names.ImportEMELD(Names("used"), true);
        Fixtures.Bytes("edited/emeld_overwritten.bin", names.ExportEMELD().Write());
    }

    /// <summary>A value that fills a field whose size depends on the format</summary>
    private long Wide(EMEVD.Game format) => format is EMEVD.Game.DarkSouls1 or EMEVD.Game.DarkSouls1BE
        ? Random.Next(int.MinValue, int.MaxValue)
        : Random.NextInt64(long.MinValue, long.MaxValue);

    private static object EmevdValues(EMEVD emevd) => new
    {
        format = emevd.Format,
        events = emevd.Events.Select(e => new
        {
            id = e.ID,
            instructions = e.Instructions.Select(i => new { bank = i.Bank, id = i.ID, arg_data = Ints(i.ArgData), layer = i.Layer }),
            parameters = e.Parameters.Select(p => new
            {
                instruction_index = p.InstructionIndex,
                target_start_byte = p.TargetStartByte,
                source_start_byte = p.SourceStartByte,
                byte_count = p.ByteCount,
                unk_id = p.UnkID
            }),
            rest_behavior = e.RestBehavior,
            name = e.Name,
            empty_parameters_offset = e.EmptyParametersOffset
        }),
        linked_file_offsets = emevd.LinkedFileOffsets,
        string_data = Ints(emevd.StringData)
    };

    private void Args()
    {
        var types = Enum.GetValues<EMEVD.Instruction.ArgType>();
        var cases = new List<object>();
        for (int i = 0; i < 60; i++)
        {
            var bigEndian = i % 3 == 0;
            var layout = Enumerable.Range(0, Random.Next(10)).Select(_ => types[Random.Next(types.Length)]).ToList();
            var values = layout.Select(t => (t switch
            {
                EMEVD.Instruction.ArgType.Byte => (object)(byte)Random.Next(256),
                EMEVD.Instruction.ArgType.UInt16 => (ushort)Random.Next(65536),
                EMEVD.Instruction.ArgType.UInt32 => (uint)Random.NextInt64(1L << 32),
                EMEVD.Instruction.ArgType.SByte => (sbyte)Random.Next(-128, 128),
                EMEVD.Instruction.ArgType.Int16 => (short)Random.Next(-32768, 32768),
                EMEVD.Instruction.ArgType.Int32 => Random.Next(int.MinValue, int.MaxValue),
                _ => Number()
            })).ToList();

            var instruction = new EMEVD.Instruction();
            instruction.PackArgs(values, bigEndian);
            string TypeName(EMEVD.Instruction.ArgType t) => new[] { "u8", "u16", "u32", "s8", "s16", "s32", "f32" }[(int)t];
            cases.Add(new
            {
                big_endian = bigEndian,
                bytes = Ints(instruction.ArgData),
                types = layout.Select(TypeName),
                values = instruction.UnpackArgs(layout, bigEndian).Select((v, j) => new Dictionary<string, object> { [TypeName(layout[j])] = v })
            });
        }
        Json("emevd_args.json", cases);
    }

    // ---- EMELD ----

    private void Emeld()
    {
        foreach (var format in Enum.GetValues<EMEVD.Game>())
        {
            Save($"emeld/{format}_empty", new EMELD(format), EmeldValues);

            var emeld = new EMELD(format);
            for (int i = 0; i < 20; i++)
                emeld.Events.Add(new EMELD.Event(Random.Next(int.MaxValue), Text()));
            Save($"emeld/{format}", emeld, EmeldValues);

            emeld.Events = [new EMELD.Event(Wide(format), "wide"), new EMELD.Event(Wide(format), ""), new EMELD.Event(-1, "エスト瓶")];
            Save($"emeld/{format}_wide", emeld, EmeldValues);
        }

        // The Duskbloods has another version, which C# reads but doesn't write
        var bytes = File.ReadAllBytes(Path.Join(Fixtures.Directory, "emeld/Bloodborne.bin"));
        bytes[6] = 1;
        bytes[8] = 0x66;
        bytes[10] = 0xCD;
        Save<EMELD>("emeld/Duskbloods", bytes, EmeldValues);
    }

    private static object EmeldValues(EMELD emeld) => new
    {
        format = emeld.Format,
        events = emeld.Events.Select(e => new { id = e.ID, name = e.Name })
    };

    // ---- LUAINFO, LUAGNL ----

    private void Lua()
    {
        foreach (var bigEndian in new[] { false, true })
        {
            foreach (var longFormat in new[] { false, true })
            {
                var name = $"{(bigEndian ? "be" : "le")}_{(longFormat ? "long" : "short")}";
                // C# tells long big-endian files by the first goal not having a logic interrupt name, and needs two goals
                var bigLong = name == "be_long";
                foreach (var count in new[] { bigLong ? 3 : 1, 2, 15 })
                {
                    var info = new LUAINFO(bigEndian, longFormat);
                    for (int i = 0; i < count; i++)
                        info.Goals.Add(new LUAINFO.Goal(Random.Next(100000), Text(true), Chance(), Chance(), Chance() || i == 0 && bigLong ? null : Text(true)));
                    Save($"luainfo/{name}_{count}", info, info => new
                    {
                        big_endian = info.BigEndian,
                        long_format = info.LongFormat,
                        goals = info.Goals.Select(g => new
                        {
                            id = g.ID,
                            name = g.Name,
                            battle_interrupt = g.BattleInterrupt,
                            logic_interrupt = g.LogicInterrupt,
                            logic_interrupt_name = g.LogicInterruptName
                        })
                    });
                }
                // C# takes a short little-endian file with one name for a long one, and fails to read it
                foreach (var count in name == "le_short" ? new[] { 0, 2, 12 } : [0, 1, 12])
                {
                    var gnl = new LUAGNL(bigEndian, longFormat);
                    for (int i = 0; i < count; i++)
                        gnl.Globals.Add(Text(true));
                    Save($"luagnl/{name}_{count}", gnl, gnl => new
                    {
                        big_endian = gnl.BigEndian,
                        long_format = gnl.LongFormat,
                        globals = gnl.Globals
                    });
                }
            }
        }
    }

    // ---- GPARAM ----

    private void Gparam()
    {
        foreach (var version in Enum.GetValues<GPARAM.GparamVersion>())
        {
            var v2 = version == GPARAM.GparamVersion.V2;

            // C# reads three offsets from V2 files that aren't there, so it can't read an empty one back
            if (!v2)
            {
                Save($"gparam/{version}_empty",
                    new GPARAM { Version = version, WideStrings = true, Data30 = [], UnkParamExtras = [] }, GparamValues);
            }

            var gparam = new GPARAM
            {
                Version = version,
                WideStrings = !v2,
                Unk0D = Chance(),
                Count14 = Random.Next(20),
                Data30 = Bytes(16),
                Unk40 = Number(),
                Unk50 = Number(),
                UnkParamExtras = []
            };
            for (int i = 0; i < 5; i++)
            {
                gparam.UnkParamExtras.Add(new GPARAM.UnkParamExtra
                {
                    GroupIndex = i,
                    Unk0c = Random.Next(5),
                    Ids = Enumerable.Range(0, i == 2 ? 0 : Random.Next(6)).Select(_ => Random.Next(5000)).ToList()
                });
            }

            var fields = new Queue<GPARAM.IField>();
            for (int i = 0; i < 2; i++)
            {
                fields.Enqueue(GparamField<GPARAM.SbyteField, sbyte>(() => (sbyte)Random.Next(-128, 128)));
                fields.Enqueue(GparamField<GPARAM.ShortField, short>(() => (short)Random.Next(-32768, 32768)));
                fields.Enqueue(GparamField<GPARAM.IntField, int>(() => Random.Next(int.MinValue, int.MaxValue)));
                fields.Enqueue(GparamField<GPARAM.LongField, long>(() => Random.NextInt64(long.MinValue, long.MaxValue)));
                fields.Enqueue(GparamField<GPARAM.ByteField, byte>(() => (byte)Random.Next(256)));
                fields.Enqueue(GparamField<GPARAM.UshortField, ushort>(() => (ushort)Random.Next(65536)));
                fields.Enqueue(GparamField<GPARAM.UintField, uint>(() => (uint)Random.NextInt64(1L << 32)));
                fields.Enqueue(GparamField<GPARAM.UlongField, ulong>(() => (ulong)Random.NextInt64()));
                fields.Enqueue(GparamField<GPARAM.FloatField, float>(Number));
                fields.Enqueue(GparamField<GPARAM.DoubleField, double>(() => Random.NextDouble()));
                fields.Enqueue(GparamField<GPARAM.BoolField, bool>(() => Chance()));
                fields.Enqueue(GparamField<GPARAM.Vector2Field, Vector2>(() => new Vector2(Number(), Number())));
                fields.Enqueue(GparamField<GPARAM.Vector3Field, Vector3>(() => new Vector3(Number(), Number(), Number())));
                fields.Enqueue(GparamField<GPARAM.Vector4Field, Vector4>(() => new Vector4(Number(), Number(), Number(), Number())));
                fields.Enqueue(GparamField<GPARAM.ColorField, System.Drawing.Color>(() => System.Drawing.Color.FromArgb(Random.Next(int.MinValue, int.MaxValue))));
                // V2 strings have no terminator, so C# can't read back what it writes
                if (!v2)
                    fields.Enqueue(GparamField<GPARAM.StringField, string>(() => Text()));
            }

            while (fields.Count > 0)
            {
                var param = new GPARAM.Param { Key = "Key" + new string('k', Random.Next(5)), Name = Text() };
                for (int i = 0; i < Random.Next(5) && fields.Count > 0; i++)
                    param.Fields.Add(fields.Dequeue());
                for (int i = 0; !v2 && i < Random.Next(4); i++)
                    param.Comments.Add(Text());
                gparam.Params.Add(param);
            }

            var bytes = gparam.Write();
            if (v2)
            {
                // Leftover memory after the content
                gparam.Padding = Enumerable.Range(0xA0, 16).Select(b => (byte)b).ToArray();
                bytes = gparam.Write();
            }
            Save<GPARAM>($"gparam/{version}", bytes, GparamValues);

            // A block that isn't aligned, groups out of order, and negative values
            var odd = new GPARAM
            {
                Version = version, WideStrings = !v2, Unk0D = true, Count14 = -Random.Next(), Data30 = Bytes(7), Unk40 = Number(), Unk50 = Number(),
                UnkParamExtras = [new() { GroupIndex = 7, Unk0c = -3, Ids = [-1, int.MinValue, 5] }, new() { GroupIndex = -2, Unk0c = 70000, Ids = [9] }]
            };
            var oddParam = new GPARAM.Param { Key = "Key", Name = "名" };
            var field = GparamField<GPARAM.ByteField, byte>(() => (byte)Random.Next(256));
            field.GetType().GetProperty("Unk").SetValue(field, (short)-300);
            oddParam.Fields.Add(field);
            var ulongs = new GPARAM.UlongField { Key = "u", Name = "" };
            ulongs.Values.Add(new GPARAM.FieldValue<ulong> { ID = int.MinValue, TimeOfDay = -1.5f, Value = ulong.MaxValue - 1 });
            ulongs.Values.Add(new GPARAM.FieldValue<ulong> { ID = -1, TimeOfDay = float.MaxValue, Value = 1ul << 63 });
            ulongs.Capacity = 2;
            oddParam.Fields.Add(ulongs);
            odd.Params.Add(oddParam);
            Save($"gparam/{version}_odd", odd, GparamValues);
        }

        SaveEdited<GPARAM>("gparam", "gparam/V6", gparam =>
        {
            var field = gparam.Params.SelectMany(p => p.Fields).OfType<GPARAM.FloatField>().First();
            field.Values.Add(new GPARAM.FieldValue<float> { ID = 9, TimeOfDay = 12, Value = 0.5f });
            field.Capacity = (short)field.Values.Count;
            gparam.Params[0].Comments.Add("comment");
            gparam.Params.RemoveAt(gparam.Params.Count - 1);
            gparam.UnkParamExtras[0].Ids.Clear();
        });
        SaveEdited<GPARAM>("gparam_v2", "gparam/V2", gparam => gparam.UnkParamExtras[4].Ids.Add(5));
    }

    private GPARAM.IField GparamField<TField, T>(Func<T> value) where TField : GPARAM.Field<T>, new()
    {
        var field = new TField { Key = "Field" + new string('f', Random.Next(5)), Name = Text(), Unk = (short)Random.Next(100) };
        for (int i = 0; i < Random.Next(5); i++)
            field.Values.Add(new GPARAM.FieldValue<T> { ID = Random.Next(1000), TimeOfDay = Random.Next(24), Value = value() });
        field.Capacity = (short)field.Values.Count;
        return field;
    }

    private static object GparamValues(GPARAM gparam) => new
    {
        version = gparam.Version,
        unk0d = gparam.Unk0D,
        count14 = gparam.Count14,
        @params = gparam.Params.Select(p => new
        {
            fields = p.Fields.Select(f => new
            {
                key = f.Key,
                name = f.Name ?? "",
                capacity = f.GetType().GetProperty("Capacity").GetValue(f),
                unk = f.GetType().GetProperty("Unk").GetValue(f),
                values = new
                {
                    type = f.GetType().Name.Replace("Field", "").Replace("Vector", "Vec").ToLowerInvariant(),
                    values = f.Values.Select(v => new { id = v.ID, time_of_day = v.TimeOfDay, value = Plain(v.Value) })
                }
            }),
            key = p.Key,
            name = p.Name,
            comments = p.Comments ?? []
        }),
        data30 = Ints(gparam.Data30),
        unk_param_extras = gparam.UnkParamExtras.Select(e => new { group_index = e.GroupIndex, ids = e.Ids, unk0c = e.Unk0c }),
        unk40 = gparam.Unk40,
        unk50 = gparam.Unk50,
        wide_strings = gparam.WideStrings,
        padding = Ints(gparam.Padding ?? [])
    };

    private static object Plain(object value) => value switch
    {
        Vector2 v => new { x = v.X, y = v.Y },
        Vector3 v => new { x = v.X, y = v.Y, z = v.Z },
        Vector4 v => new { x = v.X, y = v.Y, z = v.Z, w = v.W },
        System.Drawing.Color c => new { r = c.R, g = c.G, b = c.B, a = c.A },
        _ => value
    };

    // ---- ESD ----

    private void Esd()
    {
        foreach (var longFormat in new[] { false, true })
        {
            for (int game = 1; game <= 3; game++)
            {
                var name = $"esd/{(longFormat ? "long" : "short")}_{game}";
                Save($"{name}_empty", new ESD(longFormat, game), EsdValues);

                for (int variant = 0; variant < 3; variant++)
                {
                    var esd = new ESD(longFormat, game)
                    {
                        Unk70 = Random.Next(int.MinValue, int.MaxValue),
                        Unk74 = Random.Next(),
                        Unk78 = Random.Next(),
                        Unk7C = Random.Next(),
                        Name = variant == 0 ? null : "t4000000" + new string('_', variant),
                        EndAlignment = variant == 2 ? 16 : 0
                    };
                    for (int g = 0; g < variant * 2 + 1; g++)
                        esd.StateGroups[g == 0 ? 0x7FFFFFFF : Random.Next(1000) * 10 + g] = StateGroup();

                    var bytes = esd.Write();
                    if (variant == 2)
                    {
                        // Leftover memory after the content
                        var length = 0x6C + BitConverter.ToInt32(bytes, 0x14);
                        for (int i = length; i < bytes.Length; i++)
                            bytes[i] = (byte)(0xC0 + i % 16);
                    }
                    Save<ESD>($"{name}_{variant}", bytes, EsdValues);
                }

                // Nothing in the evaluators and arguments, or in a state, and IDs that are negative
                var bare = new ESD(longFormat, game) { Name = "" };
                var end = new ESD.Condition { Evaluator = [], PassCommands = [new ESD.CommandCall(5, -6, [], [], [1])] };
                var middle = new ESD.Condition(-9, []) { Subconditions = [end, end] };
                bare.StateGroups[-3] = new Dictionary<long, ESD.State>
                {
                    [-9] = new() { Conditions = [middle, end, middle], ExitCommands = [new ESD.CommandCall(1, 2)] },
                    [int.MaxValue] = new()
                };
                bare.StateGroups[-1] = new Dictionary<long, ESD.State> { [0] = new() };
                Save($"{name}_bare", bare, EsdValues);
            }
        }

        SaveEdited<ESD>("esd", "esd/long_3_1", esd =>
        {
            var group = esd.StateGroups.Values.First();
            var shared = group.Values.SelectMany(s => s.Conditions).First();
            var state = new ESD.State();
            state.EntryCommands.Add(new ESD.CommandCall(6, 42, [1, 0xA1], [2, 0xA1]));
            state.Conditions.Add(new ESD.Condition(group.Keys.First(), [0x41, 0xA1]));
            state.Conditions.Add(shared);
            group[-7] = state;
            shared.PassCommands.Clear();
            shared.Subconditions.Add(new ESD.Condition(-7, [0x40, 0xA1]));
            esd.Name = null;
            esd.EndAlignment = 16;
        });
    }

    /// <summary>States with a graph of conditions, some of which are used in several places</summary>
    private Dictionary<long, ESD.State> StateGroup()
    {
        var ids = Enumerable.Range(0, Random.Next(1, 6)).Select(i => (long)(i * 3)).OrderBy(_ => Random.Next()).ToArray();
        var conditions = new List<ESD.Condition>();
        for (int i = 0; i < Random.Next(2, 14); i++)
        {
            var condition = new ESD.Condition { Evaluator = Bytes(Random.Next(1, 12)), PassCommands = Commands() };
            if (Chance(0.7))
                condition.TargetState = ids[Random.Next(ids.Length)];
            for (int j = 0; j < 3 && conditions.Count > 0; j++)
            {
                if (Chance(0.4))
                    condition.Subconditions.Add(conditions[Random.Next(conditions.Count)]);
            }
            conditions.Add(condition);
        }

        return ids.ToDictionary(id => id, _ => new ESD.State
        {
            Conditions = Enumerable.Range(0, Random.Next(4)).Select(_ => conditions[Random.Next(conditions.Count)]).ToList(),
            EntryCommands = Commands(),
            ExitCommands = Commands(),
            WhileCommands = Commands()
        });
    }

    private List<ESD.CommandCall> Commands()
    {
        int[] banks = [1, 5, 6, 7];
        return Enumerable.Range(0, Random.Next(3)).Select(_ => new ESD.CommandCall(banks[Random.Next(4)], Random.Next(200),
            Enumerable.Range(0, Random.Next(4)).Select(_ => Bytes(Random.Next(1, 7))).ToArray())).ToList();
    }

    private static object EsdValues(ESD esd)
    {
        // The conditions in the order of the file
        var conditions = esd.StateGroups.Values.SelectMany(g => g.Values).SelectMany(s => s.Conditions).Distinct().ToList();
        for (int i = 0; i < conditions.Count; i++)
        {
            foreach (var condition in conditions[i].Subconditions)
            {
                if (!conditions.Contains(condition))
                    conditions.Add(condition);
            }
        }
        IEnumerable<int> Ids(List<ESD.Condition> list) => list.Select(c => conditions.IndexOf(c));
        object Calls(List<ESD.CommandCall> list) => list.Select(c => new
        {
            command_bank = c.CommandBank,
            command_id = c.CommandID,
            arguments = c.Arguments.Select(Ints)
        });

        return new
        {
            long_format = esd.LongFormat,
            dark_souls_count = esd.DarkSoulsCount,
            name = esd.Name,
            unk70 = esd.Unk70,
            unk74 = esd.Unk74,
            unk78 = esd.Unk78,
            unk7c = esd.Unk7C,
            state_groups = esd.StateGroups.ToDictionary(g => g.Key, g => g.Value.ToDictionary(s => s.Key, s => new
            {
                conditions = Ids(s.Value.Conditions),
                entry_commands = Calls(s.Value.EntryCommands),
                exit_commands = Calls(s.Value.ExitCommands),
                while_commands = Calls(s.Value.WhileCommands)
            })),
            conditions = conditions.Select(c => new
            {
                target_state = c.TargetState,
                pass_commands = Calls(c.PassCommands),
                subconditions = Ids(c.Subconditions),
                evaluator = Ints(c.Evaluator)
            }),
            end_alignment = esd.EndAlignment,
            padding = Ints(esd.Padding ?? [])
        };
    }

    // ---- TAE ----

    private static readonly (string Name, TAE.TAEFormat Format, bool BigEndian)[] TaeKinds =
    [
        ("des_be", TAE.TAEFormat.DES, true),
        ("des_le", TAE.TAEFormat.DES, false),
        ("ds1_be", TAE.TAEFormat.DS1, true),
        ("ds1_le", TAE.TAEFormat.DS1, false),
        ("desr", TAE.TAEFormat.DESR, false),
        ("sotfs", TAE.TAEFormat.SOTFS, false),
        ("ds3", TAE.TAEFormat.DS3, false),
        ("sdt", TAE.TAEFormat.SDT, false)
    ];

    private void Tae()
    {
        foreach (var (name, format, bigEndian) in TaeKinds)
        {
            Save($"tae/{name}_empty", NewTae(format, bigEndian, 0), TaeValues);
            Save($"tae/{name}", NewTae(format, bigEndian, 12), TaeValues);

            var named = NewTae(format, bigEndian, 5);
            named.SkeletonName = "c0000.hkt";
            named.SibName = "エルデン.sib";
            Save($"tae/{name}_named", named, TaeValues);

            named.SibName = "c0000.hkt";
            SetField(named, "SharedNameOffset", true);
            Save($"tae/{name}_same_names", named, TaeValues);

            named.SkeletonName = named.SibName = "";
            Save($"tae/{name}_empty_names", named, TaeValues);

            // As read files can be: more times than are used, a second count that differs, events out of order in groups
            var odd = NewTae(format, bigEndian, 6);
            odd.AnimCount2Value = 0;
            SetField(odd, "NoFirstAnimOffset", format == TAE.TAEFormat.DES);
            SetField(odd, "DesSkeletonNameAtAnims", true);
            foreach (var animation in odd.Animations)
            {
                SetField(animation, "ReadTimes", new List<float> { 0, 0.5f, 3, 77.25f });
                foreach (var group in animation.EventGroups)
                    SetField(group, "ReadOrder", animation.Events.Where(e => e.Group == group).Reverse().ToList());
                if (format == TAE.TAEFormat.DES && animation.MiniHeader is TAE.Animation.AnimMiniHeader.Standard header)
                {
                    SetField(header, "DesLoopByte", (byte)(header.IsLoopByDefault ? 0x2E : 0));
                    SetField(header, "DesImportsByte", (byte)(header.ImportsHKX ? 0x8C : 0));
                    SetField(header, "DesLeftoverBytes", (ushort)0xEEEF);
                }
                // C# takes the next animation's body for parameters of a last event without groups after it. The Rust
                // tests cover what it should be
                if (format == TAE.TAEFormat.DES && animation.EventGroups.Count == 0)
                    animation.Events.Clear();
            }
            Save($"tae/{name}_odd", odd, TaeValues);

            // Parameters whose length isn't padded, and values that are negative or out of order
            var uneven = NewTae(format, bigEndian, 5);
            uneven.ID = -Random.Next();
            uneven.Flags = Bytes(8);
            uneven.Animations.Reverse();
            foreach (var evt in uneven.Animations.SelectMany(a => a.Events))
            {
                SetField(evt, "<Type>k__BackingField", -Random.Next());
                evt.StartTime = -Number();
                if (format is not (TAE.TAEFormat.DES or TAE.TAEFormat.DS1))
                    evt.Unk04 = -Random.Next();
                evt.SetParameterBytes(bigEndian, Bytes(Random.Next(23)));
            }
            Save($"tae/{name}_uneven", uneven, TaeValues);
        }

        foreach (var (name, _, _) in TaeKinds)
        {
            SaveEdited<TAE>($"tae_{name}", $"tae/{name}_odd", EditTae);
        }

        // Old versions, and both unknown flags clear
        foreach (var version in new[] { "0x1000A", "0x10000" })
        {
            var old = NewTae(TAE.TAEFormat.DES, true, 3);
            old.IsOldDemonsSoulsFormat_0x1000A = version == "0x1000A";
            old.IsOldDemonsSoulsFormat_0x10000 = version == "0x10000";
            SetField(old, "UnkFlags48", ((bool, bool)?)(false, false));
            Save($"tae/des_{version}", old, TaeValues);
        }

        // Header values C# reads and corrects
        var corrected = NewTae(TAE.TAEFormat.DS1, false, 3).Write();
        corrected[0x20] = 1;
        corrected[0x22] = 0;
        Save<TAE>("tae/ds1_corrected", corrected, TaeValues);

        // Animations that share a body, one of which was changed since
        var shared = NewTae(TAE.TAEFormat.SDT, false, 2);
        shared.Animations.RemoveAll(a => a.EventGroups.Count == 0);
        while (shared.Animations.Count == 0)
            shared.Animations.AddRange(NewTae(TAE.TAEFormat.SDT, false, 3).Animations.Where(a => a.EventGroups.Count > 0));
        var source = shared.Animations[0];
        for (int i = 1; i <= 3; i++)
        {
            var copy = CopyOf(source, 500 + i);
            SetField(copy, "SharedBodySource", source);
            shared.Animations.Add(copy);
        }
        shared.Animations[^2].Events[0].Unk04 = 99;
        Save("tae/sdt_shared_bodies", shared, TaeValues);
        SaveEdited<TAE>("tae_shared_bodies", "tae/sdt_shared_bodies", tae => tae.Animations.RemoveAt(0));

        // AC6 movtae: no names, no zeros after them, and none at the end of the anim file structs
        var movtae = NewTae(TAE.TAEFormat.SDT, false, 4);
        SetField(movtae, "NoHeaderTail", true);
        for (int i = 0; i < movtae.Animations.Count; i++)
        {
            var animation = movtae.Animations[i];
            SetField(animation, "NoAnimFileTail", true);
            animation.AnimFileName = i % 2 == 0 ? "1010.mp4" : "";
        }
        ((TAE.Animation.AnimMiniHeader.Standard)(movtae.Animations[0].MiniHeader =
            new TAE.Animation.AnimMiniHeader.Standard())).Unk03 = 1;
        Save("tae/sdt_movtae", movtae, TaeValues);

        // An empty anim file struct, and group data that isn't decoded
        var ac6 = NewTae(TAE.TAEFormat.SDT, false, 8);
        ac6.Animations[0].MiniHeader = new TAE.Animation.AnimMiniHeader.Standard();
        ac6.Animations[0].AnimFileName = "";
        SetField(ac6.Animations[0], "EmptyAnimFile", true);
        foreach (var group in ac6.Animations.SelectMany(a => a.EventGroups))
        {
            group.GroupType = 192;
            group.RawGroupData = [1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7];
        }
        Save("tae/sdt_ac6", ac6, TaeValues);
    }

    private static void EditTae(TAE tae)
    {
        tae.Animations.RemoveAt(1);
        foreach (var animation in tae.Animations)
        {
            if (animation.MiniHeader is TAE.Animation.AnimMiniHeader.Standard header)
                header.ImportsHKX = !header.ImportsHKX;
            if (animation.Events.Count > 2)
            {
                animation.Events.RemoveAt(1);
                animation.Events[0].StartTime = 1.25f;
                animation.Events.Reverse();
            }
        }
        tae.Animations[0].ID = 12345;
        tae.Animations[0].AnimFileName = "renamed.hkx";
        tae.SibName = "new.sib";
    }

    private TAE NewTae(TAE.TAEFormat format, bool bigEndian, int count)
    {
        var tae = new TAE
        {
            Format = format,
            BigEndian = bigEndian,
            ID = Random.Next(1000000),
            Flags = [1, 0, 1, 2, 2, 1, 1, 1],
            EventBank = Random.Next(20),
            Animations = []
        };

        long id = 0;
        for (int i = 0; i < count; i++)
        {
            id += Chance(0.6) ? 1 : Random.Next(2, 3000);
            TAE.Animation.AnimMiniHeader header = Chance(0.7)
                ? new TAE.Animation.AnimMiniHeader.Standard
                {
                    IsLoopByDefault = Chance(),
                    ImportsHKX = Chance(),
                    AllowDelayLoad = Chance(),
                    ImportHKXSourceAnimID = Chance() ? -1 : Random.Next(100000)
                }
                : new TAE.Animation.AnimMiniHeader.ImportOtherAnim { ImportFromAnimID = Random.Next(100000) };
            var name = Chance(0.7) ? $"a000_{id:D6}.hkx" : "";
            var animation = new TAE.Animation(id, header, name);

            int groupCount = Random.Next(4);
            for (int g = 0; g < groupCount; g++)
            {
                var group = new TAE.EventGroup(g == 1 ? 128 : g * 16);
                if (format is TAE.TAEFormat.DES or TAE.TAEFormat.DS1 or TAE.TAEFormat.DESR)
                {
                    group.GroupData.DataType = (TAE.EventGroup.EventGroupDataType)group.GroupType;
                    if (g == 1)
                    {
                        group.GroupData.CutsceneEntityType = TAE.EventGroup.EventGroupDataStruct.EntityTypes.Object;
                        group.GroupData.CutsceneEntityIDPart1 = (short)Random.Next(1000);
                        group.GroupData.CutsceneEntityIDPart2 = -2;
                        group.GroupData.Area = 10;
                        group.GroupData.Block = 1;
                        // DES leaves the struct out
                        if (Chance())
                        {
                            group.GroupData = new TAE.EventGroup.EventGroupDataStruct { DataType = group.GroupData.DataType };
                            SetField(group, "HasDataStruct", false);
                        }
                    }
                }
                animation.EventGroups.Add(group);
            }
            for (int e = 0; e < Random.Next(7); e++)
            {
                var end = Random.Next(4) switch { 0 => 100f, 1 => 150f, _ => Random.Next(60) / 30f };
                // Sizes as the format pads them
                var size = format is TAE.TAEFormat.DS1 ? 4 * Random.Next(6) : 16 * Random.Next(4);
                var evt = new TAE.Event(Random.Next(60) / 30f, end, Chance(0.1) ? 943 : Random.Next(800),
                    format is TAE.TAEFormat.DES or TAE.TAEFormat.DS1 ? 0 : Random.Next(3), Bytes(size), bigEndian);
                if (end == 100 && Chance(0.3))
                    SetField(evt, "ReadEndTimeAsPlaceholderValue", true);
                if (groupCount > 0)
                    evt.Group = animation.EventGroups[Random.Next(groupCount)];
                animation.Events.Add(evt);
            }
            tae.Animations.Add(animation);
        }
        return tae;
    }

    private static TAE.Animation CopyOf(TAE.Animation animation, long id)
    {
        var copy = new TAE.Animation(id, animation.MiniHeader.GetClone(), animation.AnimFileName);
        copy.EventGroups.AddRange(animation.EventGroups.Select(g => g.GetClone()));
        foreach (var evt in animation.Events)
        {
            var clone = evt.GetClone(false);
            clone.Group = copy.EventGroups[animation.EventGroups.IndexOf(evt.Group)];
            copy.Events.Add(clone);
        }
        return copy;
    }

    private static object TaeValues(TAE tae)
    {
        var flags = ((bool, bool)?)Field(tae, "UnkFlags48");
        return new
        {
            format = tae.Format.ToString().Replace("BB", "DS3"),
            is_old_demons_souls_format_0x1000a = tae.IsOldDemonsSoulsFormat_0x1000A,
            is_old_demons_souls_format_0x10000 = tae.IsOldDemonsSoulsFormat_0x10000,
            has_error_and_needs_resave = tae.HasErrorAndNeedsResave,
            anim_count2_value = tae.AnimCount2Value,
            big_endian = tae.BigEndian,
            id = tae.ID,
            flags = Ints(tae.Flags),
            unk_flags48 = flags == null ? null : new[] { flags.Value.Item1, flags.Value.Item2 },
            no_first_anim_offset = Field(tae, "NoFirstAnimOffset"),
            des_skeleton_name_at_anims = Field(tae, "DesSkeletonNameAtAnims"),
            no_header_tail = Field(tae, "NoHeaderTail"),
            shared_name_offset = Field(tae, "SharedNameOffset"),
            skeleton_name = tae.SkeletonName,
            sib_name = tae.SibName,
            animations = tae.Animations.Select((a, i) => AnimationValues(tae, a, i)),
            event_bank = tae.EventBank
        };
    }

    private static object AnimationValues(TAE tae, TAE.Animation animation, int index) => new
    {
        id = animation.ID,
        events = animation.Events.Select((e, i) => new
        {
            event_type = e.Type,
            group = e.Group == null ? null : (int?)animation.EventGroups.IndexOf(e.Group),
            unk04 = e.Unk04,
            start_time = e.StartTime,
            end_time = e.EndTime,
            read_end_time_as_placeholder_value = Field(e, "ReadEndTimeAsPlaceholderValue"),
            parameter_bytes = Ints(e.GetParameterBytes(tae.BigEndian)),
            read_index = i
        }),
        event_groups = animation.EventGroups.Select(g => new
        {
            group_type = g.GroupType,
            cutscene_entity = tae.Format is TAE.TAEFormat.DES or TAE.TAEFormat.DS1 or TAE.TAEFormat.DESR
                && g.GroupType == 128 && (bool)Field(g, "HasDataStruct") ? new
                {
                    entity_type = g.GroupData.CutsceneEntityType,
                    entity_id_part1 = g.GroupData.CutsceneEntityIDPart1,
                    entity_id_part2 = g.GroupData.CutsceneEntityIDPart2,
                    area = g.GroupData.Area,
                    block = g.GroupData.Block
                } : null,
            raw_group_data = Ints(g.RawGroupData),
            read_order = ((List<TAE.Event>)Field(g, "ReadOrder")).Select(e => animation.Events.IndexOf(e))
        }),
        mini_header = animation.MiniHeader switch
        {
            TAE.Animation.AnimMiniHeader.Standard h => (object)new
            {
                type = "Standard",
                is_loop_by_default = h.IsLoopByDefault,
                imports_hkx = h.ImportsHKX,
                allow_delay_load = h.AllowDelayLoad,
                import_hkx_source_anim_id = h.ImportHKXSourceAnimID,
                unk03 = h.Unk03,
                des_leftover_bytes = Field(h, "DesLeftoverBytes"),
                des_loop_byte = Field(h, "DesLoopByte"),
                des_imports_byte = Field(h, "DesImportsByte")
            },
            TAE.Animation.AnimMiniHeader.ImportOtherAnim h => new
            {
                type = "ImportOtherAnim",
                import_from_anim_id = h.ImportFromAnimID,
                unknown = h.Unknown
            },
            _ => null
        },
        anim_file_name = animation.AnimFileName,
        empty_anim_file = Field(animation, "EmptyAnimFile"),
        no_anim_file_tail = Field(animation, "NoAnimFileTail"),
        read_times = Field(animation, "ReadTimes"),
        read_index = index,
        shared_body_source = Field(animation, "SharedBodySource") is TAE.Animation source ? (int?)tae.Animations.IndexOf(source) : null
    };

    // ---- TAE templates ----

    /// <summary>
    /// Every template in the assets, with its enums. For each event: its parameters, the bytes of a new event, and the
    /// values of random bytes.
    /// </summary>
    private void TaeTemplates()
    {
        var assets = Path.GetFullPath(Path.Join(Fixtures.Directory, "../../../../../src/Smithbox.Data/Assets/TAE"));
        var templates = new Dictionary<string, object>();
        foreach (var path in Directory.GetFiles(assets, "*.xml", SearchOption.AllDirectories).Order(StringComparer.Ordinal))
        {
            var bigEndian = path.Contains("DES");
            var template = TAE.Template.ReadXMLFile(path, EnumsOf(Path.Join(Path.GetDirectoryName(path), "..", "Enums")));
            templates[Path.GetRelativePath(assets, path).Replace('\\', '/')] = new
            {
                game = template.Game.ToString().Replace("BB", "DS3"),
                banks = template.Values.Select(b => new
                {
                    id = b.ID,
                    name = b.Name,
                    events = b.Values.Select(e => EventTemplateValues(e, bigEndian))
                })
            };
        }
        Json("tae_templates.json", templates);

        // What the assets don't use: banks, one based on another, and the other ways to give values and entries
        const string xml = """
            <?xml version="1.0" encoding="utf-8"?>
            <!-- comment -->
            <event_template game="DES">
              <bank id="1" name="One">
                <event id="5"><s32/><s32 name="A"/><s32 name="A"/><u8 group="G" name="A"/></event>
                <event id="6" name="Types">
                  <!-- comment -->
                  <b name="b"/><u8 name="u8" default="250"/><x8 name="x8" default="fA"/><s8 name="s8" default=" -3 "/>
                  <u16 name="u16"/><x16 name="x16"/><s16 name="s16"/><u32 name="u32"/><x32 name="x32"/><s32 name="s32"/>
                  <u64 name="u64" default="18446744073709551615"/><x64 name="x64" default="0123456789abcdef"/><s64 name="s64"/>
                  <f32 name="f32" default="1e-2"/><f32grad name="f32grad" default="0.5|1"/><f64 name="f64" default="-2.5"/>
                  <aob name="aob" length="3" default="01 2 fF"/><aob length="2"><assert>AB
                    CD</assert></aob>
                </event>
              </bank>
              <bank id="2" basedon="1">
                <event id="5" name="Own"><s16><entry name="None" value="-1"/><entry name="Some &amp; more" value="4"/><default>None</default></s16></event>
                <event id="7"><x8 default="Sixteen"><entry name="Sixteen" value="10"/></x8><s32 assert="7"/></event>
              </bank>
              <bank id="3" basedon="2"/>
            </event_template>
            """;
        Fixtures.Bytes("tae_template.xml", Encoding.UTF8.GetBytes(xml.ReplaceLineEndings("\n")));
        Json("tae_template.json", TAE.Template.ReadXMLText(xml).Values.Select(b => new
        {
            id = b.ID,
            name = b.Name,
            events = b.Values.Select(e => EventTemplateValues(e, true))
        }));
    }

    /// <summary>The text of floats of every size, a third of which are halfway between two texts</summary>
    private void TaeFloats()
    {
        var singles = new Dictionary<string, string>();
        var doubles = new Dictionary<string, string>();
        for (int i = 0; i < 900; i++)
        {
            var tie = Random.Next(1 << 24) / (float)(1 << Random.Next(1, 8));
            var single = i % 3 == 0 ? tie : i % 3 == 1 ? MathF.Round(Number() * MathF.Pow(10, Random.Next(-6, 12)), 3) : Random.NextSingle() * MathF.Pow(10, Random.Next(-12, 14));
            singles[single.ToString("E9")] = single.ToString();
            var wide = i % 3 == 0 ? Random.NextInt64(1L << 53) / (double)(1 << Random.Next(1, 8)) : Random.NextDouble() * Math.Pow(10, Random.Next(-12, 22));
            doubles[wide.ToString("E17")] = wide.ToString();
        }
        Json("floats.json", new { singles, doubles });
    }

    private object EventTemplateValues(TAE.Template.EventTemplate template, bool bigEndian)
    {
        // Random bytes that are valid booleans, and often numbers rather than any bits
        var bw = new BinaryWriterEx(bigEndian);
        foreach (var p in template.Values)
        {
            if (p.Type == TAE.Template.ParamType.b)
                bw.WriteBoolean(Chance());
            else if (p.Type == TAE.Template.ParamType.f32 && Chance())
                bw.WriteSingle(Random.Next(4) switch
                {
                    0 => MathF.Pow(10, Random.Next(-8, 12)),
                    1 => Random.Next(100000000),
                    _ => Number()
                });
            else
                bw.WriteBytes(Bytes(p.GetByteCount()));
        }
        var bytes = bw.FinishBytes();
        var evt = new TAE.Event(0, 1, template.ID, 0, bytes, bigEndian);
        evt.ApplyTemplate(bigEndian, template, true);

        string Text(TAE.Template.ParameterTemplate p, object value) => value == null ? "" : "=" + p.ValueToString(value);
        return new
        {
            id = template.ID,
            name = template.Name,
            // type key =assert =default enum key, entries and their checksum
            parameters = template.Select(p => $"{p.Value.Type}|{p.Key}|{Text(p.Value, p.Value.ValueToAssert)}|{Text(p.Value, p.Value.DefaultValue)}"
                + $"|{p.Value.EnumKey}|{Checksum(p.Value)}"),
            default_bytes = Convert.ToHexString(template.GetDefaultBytes(bigEndian)),
            bytes = Convert.ToHexString(bytes),
            values = template.Where(p => p.Value.ValueToAssert == null).Select(p => p.Value.ValueToString(evt.Parameters[p.Key])),
            written = Convert.ToHexString(evt.GetParameterBytes(bigEndian))
        };
    }

    /// <summary>FNV-1a over the enum entries, whose text would take up more room than everything else</summary>
    private static string Checksum(TAE.Template.ParameterTemplate p)
    {
        if (p.EnumEntries == null)
            return "";
        ulong hash = 14695981039346656037;
        foreach (var b in Encoding.UTF8.GetBytes(string.Concat(p.EnumEntries.Select(e => $"{e.Key}={e.Value}\n"))))
            hash = (hash ^ b) * 1099511628211;
        return $"{p.EnumEntries.Count}:{hash:X16}";
    }

    /// <summary>The enums of a game by key, with their English names, as Smithbox gives them to the templates</summary>
    private static TAE.Template.EnumResolver EnumsOf(string folder)
    {
        var enums = new Dictionary<string, List<KeyValuePair<string, string>>>();
        foreach (var path in Directory.Exists(folder) ? Directory.GetFiles(folder, "*.json") : [])
        {
            using var json = JsonDocument.Parse(File.ReadAllText(path));
            enums[json.RootElement.GetProperty("Key").GetString()] = json.RootElement.GetProperty("Options").EnumerateArray()
                .Select(o => new KeyValuePair<string, string>(
                    o.GetProperty("Names").EnumerateArray().First(n => n.GetProperty("Language").GetString() == "English").GetProperty("Text").GetString(),
                    o.GetProperty("Key").GetString()))
                .ToList();
        }
        return key => enums.GetValueOrDefault(key);
    }

    // ---- Damaged files ----

    /// <summary>
    /// What C# makes of files with one byte changed, or cut short: whether it can read them, and a hash of what it writes
    /// then. The lenient ones are read with the "Ignore asserts" setting on. A mistake in a condition or an offset shows
    /// here, even where no intact file reaches it.
    /// </summary>
    private void Damaged()
    {
        // Lists get the capacity a damaged count says, which could be all the memory there is.
        // Running out counts as unreadable: such a file ends before its list does.
        AppContext.SetData("GCHeapHardLimit", 1UL << 30);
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
                    // Most counts and offsets are at the start
                    int position = Random.Next(i % 2 == 0 ? Math.Min(bytes.Length, 0x180) : bytes.Length);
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
                    var cut = i % 8 == 7;
                    BinaryReaderEx.IgnoreAsserts = i % 5 == 4;
                    var change = cut ? "cut" : value.ToString("X");
                    var outcome = Outcome<T>(cut ? bytes[..position] : bytes);
                    text.Append($"{position:X} {change} {outcome}{(BinaryReaderEx.IgnoreAsserts ? " lenient" : "")}\n");
                    BinaryReaderEx.IgnoreAsserts = false;
                    bytes[position] = old;
                }
            }
        }
        Folder<FMG>("fmg");
        Folder<EMEVD>("emevd");
        Folder<EMELD>("emeld");
        Folder<LUAINFO>("luainfo");
        Folder<LUAGNL>("luagnl");
        Folder<GPARAM>("gparam");
        Folder<ESD>("esd");
        Folder<TAE>("tae");
        Fixtures.Bytes("damaged.txt", Encoding.ASCII.GetBytes(text.ToString()));
    }

    private static string Outcome<T>(byte[] bytes) where T : SoulsFile<T>, new()
    {
        T file;
        try
        {
            file = SoulsFile<T>.Read(bytes);
        }
        catch (Exception)
        {
            return "unreadable";
        }
        try
        {
            uint hash = 2166136261;
            foreach (var b in file.Write())
                hash = (hash ^ b) * 16777619;
            return hash.ToString("X8");
        }
        catch (Exception)
        {
            return "unwritable";
        }
    }
}
