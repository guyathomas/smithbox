using System.Buffers.Binary;
using System.Drawing;
using System.Numerics;
using SoulsFormats;
using DataType = SoulsFormats.MQB.Parameter.DataType;
using Files = Smithbox.Parity.FormatFixtures<SoulsFormats.MQB>;

namespace Smithbox.Parity;

/// <summary>Cutscenes (MQB): every version in both byte orders.</summary>
public sealed class MqbFixtures : IFixtureGenerator
{
    public string Crate => "sb-scripts";

    private Random _random;

    public void Generate(Fixtures fixtures)
    {
        _random = new Random(4711);
        var files = new Files(fixtures, "mqb", Values);

        foreach (var version in Enum.GetValues<MQB.MQBVersion>())
        {
            foreach (var bigEndian in new[] { false, true })
            {
                var name = $"{version}_{(bigEndian ? "be" : "le")}";
                files.Save($"{name}_empty", New(version, bigEndian));
                files.Save(name, Full(version, bigEndian));
            }
        }

        // Timelines without anything in them, then slots after them that no cut has
        foreach (var version in new[] { MQB.MQBVersion.DarkSouls2Scholar, MQB.MQBVersion.DarkSouls3 })
        {
            var mqb = New(version, false);
            mqb.Cuts.Add(new() { Name = "empty", Duration = 30 });
            mqb.Cuts.Add(new() { Name = "s10_00_0000_c001", Timelines = { new() { ParentIndex = -1 }, new() } });
            files.Save($"{version}_timelines", mqb);
            mqb.UnusedTimelineSlots = 3;
            files.Save($"{version}_slots", mqb);
        }

        files.Save("lossy", Lossy());
        files.SaveEdited("DarkSouls3_le", mqb =>
        {
            mqb.UnusedTimelineSlots = 1;
            mqb.Resources[0].Path = null;
            mqb.Resources[1].Path = "N:\\added";
            mqb.Cuts.RemoveAt(0);
            mqb.Cuts[0].Timelines[0].Events.Reverse();
            mqb.Cuts[0].Timelines[0].Parameters.Insert(0, new() { Name = "New" });
        });
        // Values that a file read from disk doesn't have
        files.SaveEdited("DarkSouls2Scholar_be", mqb =>
        {
            mqb.Name = new string('長', 40);
            mqb.Resources[0].Name = "cut\0off";
            mqb.Resources[1].Parameters.Insert(0, new()
            {
                Name = "p", MemberCount = -1, Type = DataType.String, Value = "nul\0inside",
                Sequences = { new() { PointType = 3, ValueIndex = -8, Points = { new() { Unk10 = 1, Unk14 = 2 } } } }
            });
            mqb.Cuts[1].Timelines[0].Events[0].Unk20 = 5;
        });
        files.SaveDamaged(new Random(1), 60);
    }

    private static MQB New(MQB.MQBVersion version, bool bigEndian) => new()
    {
        Version = version, BigEndian = bigEndian, Name = "s10_00_0000", Framerate = 30, Resources = [], Cuts = [],
        ResourceDirectory = ""
    };

    private MQB Full(MQB.MQBVersion version, bool bigEndian)
    {
        var mqb = New(version, bigEndian);
        mqb.Framerate = 29.97f;
        // As long as the field, which leaves no terminator
        mqb.Name = "s10_00_0000_ムービー_0123456789012";
        mqb.ResourceDirectory = @"N:\SPRJ\data\Sound\映像";
        for (int i = 0; i < 4; i++)
        {
            mqb.Resources.Add(new()
            {
                Name = $"Resource{i}", ParentIndex = i - 1, Type = _random.Next(300), Path = i % 3 == 1 ? null : $"path\\{i}.HKT",
                Parameters = Parameters(i)
            });
        }
        for (int c = 0; c < 2; c++)
        {
            var cut = new MQB.Cut { Name = $"cut{c}", Unk44 = Int(), Duration = Int() };
            for (int t = 0; t < c + 1; t++)
            {
                var timeline = new MQB.Timeline { ParentIndex = t - 1, Parameters = Parameters(t) };
                for (int e = 0; e < 2 - t; e++)
                {
                    var ev = new MQB.Event
                    {
                        ID = Int(), ResourceIndex = e, StartFrame = Int(), Duration = Int(), Unk14 = Int(), Unk18 = Int(),
                        Unk1C = Int(), Unk20 = e % 2, Parameters = Parameters(e)
                    };
                    for (int i = 0; i < e * 2; i++)
                    {
                        ev.Transforms.Add(new()
                        {
                            Frame = Float(), Translation = Vec3(), Unk10 = Vec3(), Unk1C = Vec3(), Rotation = Vec3(),
                            Unk34 = Vec3(), Unk40 = Vec3(), Scale = Vec3(), Unk58 = Vec3(), Unk64 = Vec3()
                        });
                    }
                    timeline.Events.Add(ev);
                }
                cut.Timelines.Add(timeline);
            }
            mqb.Cuts.Add(cut);
        }

        // Every type of value, without and with sequences
        mqb.Resources[3].Parameters.Clear();
        for (int i = 0; i < 28; i++)
            mqb.Resources[3].Parameters.Add(Parameter(i % 14, i >= 14));
        return mqb;
    }

    /// <summary>What C# doesn't keep: the changes it makes to the file on writing.</summary>
    private byte[] Lossy()
    {
        var mqb = New(MQB.MQBVersion.DarkSouls3, false);
        mqb.Resources.Add(new() { Name = "r", Parameters = { new() { Name = "p", Type = DataType.String, Value = "text" } } });
        var timeline = new MQB.Timeline { ParentIndex = -1 };
        for (int i = 0; i < 3; i++)
            timeline.Events.Add(new() { ID = i + 100 });
        mqb.Cuts.Add(new() { Name = "c", Timelines = { timeline } });
        var data = mqb.Write();

        int Find(ReadOnlySpan<byte> bytes) => data.AsSpan().IndexOf(bytes);
        // The unknown value in the header
        data[0x24 + 0x40 + 0xC] = 7;
        // After the terminators of a name and a text
        data[0x24 + 0x3E] = 0x41;
        data[Find("text"u8.ToArray().SelectMany(b => new byte[] { b, 0 }).ToArray()) + 12] = 0x42;
        // The timeline of the second event
        int first = Find([100, 0, 0, 0, 0, 0, 0, 0]);
        int second = Find([101, 0, 0, 0, 0, 0, 0, 0]);
        data[second + 8] = 9;
        // The third isn't in the timeline any more
        var record = BinaryPrimitives.ReadInt32LittleEndian(data.AsSpan(Find("c\0\0\0"u8) + 0x54));
        if (data[record + 4] != 3 || second <= first)
            throw new InvalidOperationException("The timeline isn't where it should be");
        data[record + 4] = 2;
        return data;
    }

    private List<MQB.Parameter> Parameters(int count) =>
        Enumerable.Range(0, count).Select(_ => Parameter(_random.Next(14), _random.Next(2) == 0)).ToList();

    private MQB.Parameter Parameter(int kind, bool sequences)
    {
        (DataType Type, int Members, object Value) value = kind switch
        {
            0 => (DataType.Bool, 1, true),
            1 => (DataType.SByte, 1, (sbyte)-5),
            2 => (DataType.Byte, 1, (byte)200),
            3 => (DataType.Short, 1, (short)-2000),
            4 => (DataType.Int, 1, Int()),
            5 => (DataType.UInt, 7, 0xFFFFFFF0),
            6 => (DataType.Float, 1, Float()),
            7 => (DataType.String, 1, new[] { "", "1234567", "12345678", "日本語😀" }[_random.Next(4)]),
            8 => (DataType.Custom, 1, new byte[_random.Next(4) * 4]),
            9 => (DataType.Color, 3, Color.FromArgb(1, 2, 250)),
            10 => (DataType.IntColor, 4, Color.FromArgb(9, 255, 0, 128)),
            11 => (DataType.Vector, 2, new Vector2(Float(), Float())),
            12 => (DataType.Vector, 3, Vec3()),
            _ => (DataType.Vector, 4, new Vector4(Float(), Float(), Float(), Float()))
        };
        if (value.Value is byte[] bytes)
            _random.NextBytes(bytes);
        var parameter = new MQB.Parameter
        {
            Name = $"Param{kind}", Type = value.Type, MemberCount = value.Members, Value = value.Value, Sequences = []
        };
        if (!sequences)
            return parameter;

        for (int i = 0; i < _random.Next(1, 4); i++)
        {
            var type = new[] { DataType.Byte, DataType.UInt, DataType.Float }[(kind + i) % 3];
            var sequence = new MQB.Parameter.Sequence
            {
                ValueType = type, PointType = _random.Next(3), ValueIndex = _random.Next(4) * 4, Points = []
            };
            for (int p = 0; p < _random.Next(4); p++)
            {
                var point = new MQB.Parameter.Sequence.Point
                {
                    Value = type switch
                    {
                        DataType.Byte => (object)(byte)_random.Next(256),
                        DataType.UInt => (uint)Int(),
                        _ => Float()
                    },
                    Unk08 = Int()
                };
                if (sequence.PointType == 2)
                    (point.Unk10, point.Unk14) = (Float(), Float());
                sequence.Points.Add(point);
            }
            parameter.Sequences.Add(sequence);
        }
        return parameter;
    }

    private int Int() => _random.Next(4) == 0 ? _random.Next(int.MinValue, int.MaxValue) : _random.Next(100);
    private float Float() => (float)(_random.NextDouble() * 200 - 100);
    private Vector3 Vec3() => new(Float(), Float(), Float());

    private static object Vector(Vector3 v) => new { x = v.X, y = v.Y, z = v.Z };

    private static object Values(MQB mqb) => new
    {
        big_endian = mqb.BigEndian,
        version = mqb.Version,
        name = mqb.Name,
        framerate = mqb.Framerate,
        resources = mqb.Resources.Select(r => new
        {
            name = r.Name, parent_index = r.ParentIndex, type = r.Type, parameters = r.Parameters.Select(Values), path = r.Path
        }),
        cuts = mqb.Cuts.Select(c => new
        {
            name = c.Name,
            unk44 = c.Unk44,
            duration = c.Duration,
            timelines = c.Timelines.Select(t => new
            {
                events = t.Events.Select(Values), parameters = t.Parameters.Select(Values), parent_index = t.ParentIndex
            })
        }),
        resource_directory = mqb.ResourceDirectory,
        unused_timeline_slots = mqb.UnusedTimelineSlots
    };

    private static object Values(MQB.Event e) => new
    {
        id = e.ID,
        resource_index = e.ResourceIndex,
        start_frame = e.StartFrame,
        duration = e.Duration,
        unk14 = e.Unk14,
        unk18 = e.Unk18,
        unk1c = e.Unk1C,
        unk20 = e.Unk20,
        parameters = e.Parameters.Select(Values),
        transforms = e.Transforms.Select(t => new
        {
            frame = t.Frame,
            translation = Vector(t.Translation),
            unk10 = Vector(t.Unk10),
            unk1c = Vector(t.Unk1C),
            rotation = Vector(t.Rotation),
            unk34 = Vector(t.Unk34),
            unk40 = Vector(t.Unk40),
            scale = Vector(t.Scale),
            unk58 = Vector(t.Unk58),
            unk64 = Vector(t.Unk64)
        })
    };

    private static object Values(MQB.Parameter p) => new
    {
        name = p.Name,
        member_count = p.MemberCount,
        value = p.Value switch
        {
            byte[] v => Tagged("Custom", Files.Ints(v)),
            Color c => Tagged(p.Type.ToString(), new { r = c.R, g = c.G, b = c.B, a = c.A }),
            Vector2 v => Tagged("Vector2", new { x = v.X, y = v.Y }),
            Vector3 v => Tagged("Vector3", Vector(v)),
            Vector4 v => Tagged("Vector4", new { x = v.X, y = v.Y, z = v.Z, w = v.W }),
            _ => Tagged(p.Type.ToString(), p.Value)
        },
        sequences = p.Sequences.Select(s => new
        {
            value_type = s.ValueType,
            point_type = s.PointType,
            value_index = s.ValueIndex,
            points = s.Points.Select(q => new
            {
                value = Tagged(s.ValueType.ToString(), q.Value), unk08 = q.Unk08, unk10 = q.Unk10, unk14 = q.Unk14
            })
        })
    };

    private static Dictionary<string, object> Tagged(string name, object value) => new() { [name] = value };
}
