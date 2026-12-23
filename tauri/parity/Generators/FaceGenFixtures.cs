using System.Buffers.Binary;
using System.Numerics;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.Json.Serialization.Metadata;
using SoulsFormats;

namespace Smithbox.Parity;

/// <summary>
/// The FaceGen files and FLVER2TRI.
///
/// Each file is a .bin with a .json of what C# reads from it, without a value if it can't. When C# writes something else
/// than it read, that is a .written.
/// </summary>
public sealed class FaceGenFixtures : IFixtureGenerator
{
    public string Crate => "sb-facegen";

    private static readonly JsonSerializerOptions Options = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        NumberHandling = JsonNumberHandling.AllowNamedFloatingPointLiterals,
        IncludeFields = true,
        PropertyNamingPolicy = new RustNames(),
        TypeInfoResolver = new DefaultJsonTypeInfoResolver { Modifiers = { DropComputed } }
    };

    private Fixtures _fixtures;
    private Random _random;
    private readonly List<string> _names = [];

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        _random = new Random(1953);

        // Lists get the capacity a damaged count says, which could be all the memory there is.
        // Running out counts as unreadable: such a file ends before its list does.
        // The limit can only be set while less is in use, and another generator may have done so.
        if (GC.GetGCMemoryInfo().TotalAvailableMemoryBytes > 1L << 30)
        {
            AppContext.SetData("GCHeapHardLimit", 1UL << 30);
            GC.RefreshMemoryLimit();
        }

        EgmFiles();
        EgtFiles();
        CtlFiles();
        TriFiles();
        F2trFiles();
        Damaged();
        Matches();
    }

    #region Helpers

    private sealed class RustNames : JsonNamingPolicy
    {
        public override string ConvertName(string name) => name == "UVs" ? "uvs" : SnakeCaseLower.ConvertName(name);
    }

    /// <summary>Leaves out the properties that are worked out from others, and the compression around the file.</summary>
    private static void DropComputed(JsonTypeInfo type)
    {
        if (type.Kind != JsonTypeInfoKind.Object || type.Type.Namespace != nameof(SoulsFormats))
            return;
        for (int i = type.Properties.Count - 1; i >= 0; i--)
        {
            if (type.Properties[i].Set == null || type.Properties[i].Name == "compression")
                type.Properties.RemoveAt(i);
        }
    }

    private void File<T>(string name, T file, Func<T, object> extra = null) where T : SoulsFile<T>, new() =>
        File(name, file.Write(), extra);

    private void File<T>(string name, byte[] data, Func<T, object> extra = null, bool lenient = false) where T : SoulsFile<T>, new()
    {
        name = $"{typeof(T).Name.ToLowerInvariant()}/{name}";
        _names.Add(name);
        BinaryReaderEx.IgnoreAsserts = lenient;
        T file = null;
        try
        {
            file = SoulsFile<T>.Read(data);
        }
        catch (Exception)
        {
            // The JSON says so
        }
        BinaryReaderEx.IgnoreAsserts = false;

        byte[] written = null;
        try
        {
            written = file?.Write();
        }
        catch (InvalidOperationException)
        {
            // The JSON says so
        }

        _fixtures.Bytes(name + ".bin", data);
        _fixtures.Bytes(name + ".json", JsonSerializer.SerializeToUtf8Bytes(new
        {
            matches = SoulsFile<T>.Is(data), lenient, value = file, can_write = written != null,
            extra = file == null ? null : extra?.Invoke(file)
        }, Options));
        if (written != null && !written.AsSpan().SequenceEqual(data))
            _fixtures.Bytes(name + ".written", written);
        else // One from an earlier run would be taken for what C# writes now
            System.IO.File.Delete(Path.Join(_fixtures.Directory, name + ".written"));
    }

    private float Float() => (float)(_random.NextDouble() * 4 - 2);

    private float[] Floats(int count) => [.. Enumerable.Range(0, count).Select(_ => Float())];

    private Vector3 Vector() => new(Float(), Float(), Float());

    private short[] Shorts(int count) => [.. Enumerable.Range(0, count).Select(_ => (short)_random.Next(-32768, 32768))];

    private sbyte[] SBytes(int count) => [.. Enumerable.Range(0, count).Select(_ => (sbyte)_random.Next(-128, 128))];

    private int[] Ints(int count, int limit = 100) => [.. Enumerable.Range(0, count).Select(_ => _random.Next(limit))];

    private List<T> Many<T>(int count, Func<int, T> make) => [.. Enumerable.Range(0, count).Select(make)];

    private static uint[] Bits(params float[] values) => [.. values.Select(BitConverter.SingleToUInt32Bits)];

    private static uint[] Bits(Vector3[] values) => [.. values.SelectMany(v => Bits(v.X, v.Y, v.Z))];

    private static byte[] Patch(byte[] data, int offset, int value, bool bigEndian = false)
    {
        data = [.. data];
        if (bigEndian)
            BinaryPrimitives.WriteInt32BigEndian(data.AsSpan(offset), value);
        else
            BinaryPrimitives.WriteInt32LittleEndian(data.AsSpan(offset), value);
        return data;
    }

    #endregion

    #region EGM and EGT

    private EGM Egm(bool bigEndian, int vertices, int symmetric, int asymmetric) => new()
    {
        BigEndian = bigEndian, VertexCount = vertices, BasisVersion = 0x9E3779B9,
        SymmetricModes = Many(symmetric, _ => new EGM.Mode { Scale = Float(), Deltas = Shorts(vertices * 3) }),
        AsymmetricModes = Many(asymmetric, _ => new EGM.Mode { Scale = Float(), Deltas = Shorts(vertices * 3) })
    };

    private object Applied(EGM egm)
    {
        object Apply(int positionCount, float[] symmetric, float[] asymmetric)
        {
            var positions = Enumerable.Range(0, positionCount).Select(_ => Vector()).ToArray();
            var before = Bits(positions);
            egm.Apply(positions, symmetric, asymmetric);
            return new { before, symmetric, asymmetric, after = Bits(positions) };
        }

        int symmetricCount = egm.SymmetricModes.Count, asymmetricCount = egm.AsymmetricModes.Count, count = Math.Max(0, egm.VertexCount);
        return new
        {
            apply = new[]
            {
                Apply(count, Floats(symmetricCount), Floats(asymmetricCount)),
                Apply(count, Floats(symmetricCount), null),
                Apply(count + 2, Floats(symmetricCount + 3), Floats(asymmetricCount / 2)),
                Apply(count / 2, [0, 1], [])
            },
            delta = count == 0 ? null : egm.SymmetricModes.Concat(egm.AsymmetricModes).Select(m => Bits([m.GetDelta(count - 1)]))
        };
    }

    private void EgmFiles()
    {
        foreach (var bigEndian in new[] { false, true })
        {
            var order = bigEndian ? "be" : "le";
            File($"full_{order}", Egm(bigEndian, 7, 5, 3), Applied);
            File($"symmetric_{order}", Egm(bigEndian, 40, 2, 0), Applied);
            File($"asymmetric_{order}", Egm(bigEndian, 1, 0, 2), Applied);
            File($"no_modes_{order}", Egm(bigEndian, 50, 0, 0), Applied);
            // The byte order is guessed from the count, so the big-endian ones are read as little-endian
            File($"empty_{order}", Egm(bigEndian, 0, 0, 0), Applied);
            File($"no_vertices_{order}", Egm(bigEndian, 0, 2, 1), Applied);
            // Both sides of what is taken for a count, and counts that can't be
            foreach (int count in new[] { 10_000_000, 10_000_001, -1, int.MinValue })
                File($"count_{count}_{order}", new EGM { BigEndian = bigEndian, VertexCount = count });
        }
        var special = Egm(false, 2, 3, 0);
        special.SymmetricModes[0].Scale = BitConverter.UInt32BitsToSingle(0x7FA12345);
        special.SymmetricModes[1].Scale = -0f;
        special.SymmetricModes[2].Scale = float.NegativeInfinity;
        File("special_floats", special);
        File<EGM>("trailing", [.. Egm(true, 2, 1, 1).Write(), 1, 2, 3]);
        File<EGM>("padding_used", Patch(Egm(false, 2, 1, 1).Write(), 40, 5));
        File<EGM>("negative_modes", Patch(Egm(false, 2, 1, 1).Write(), 12, -1));
        File<EGM>("short_header", Egm(false, 2, 0, 0).Write()[..50]);
    }

    private EGT Egt(bool bigEndian, int width, int height, int symmetric, int asymmetric)
    {
        EGT.Mode Mode(int _) => new()
        {
            Scale = Float(), Red = SBytes(width * height), Green = SBytes(width * height), Blue = SBytes(width * height)
        };
        return new EGT
        {
            BigEndian = bigEndian, Width = width, Height = height, BasisVersion = 0x12345678,
            SymmetricModes = Many(symmetric, Mode), AsymmetricModes = Many(asymmetric, Mode)
        };
    }

    private void EgtFiles()
    {
        foreach (var bigEndian in new[] { false, true })
        {
            var order = bigEndian ? "be" : "le";
            File($"full_{order}", Egt(bigEndian, 5, 3, 3, 2));
            File($"symmetric_{order}", Egt(bigEndian, 16, 32, 2, 0));
            File($"no_modes_{order}", Egt(bigEndian, 256, 128, 0, 0));
            File($"no_width_{order}", Egt(bigEndian, 0, 128, 1, 1));
            File($"no_height_{order}", Egt(bigEndian, 256, 0, 1, 1));
            File($"empty_{order}", Egt(bigEndian, 0, 0, 0, 0));
            // Two negative sizes make a positive one
            File($"negative_{order}", Egt(bigEndian, -2, -3, 1, 0));
        }
        File<EGT>("negative_width", Patch(Egt(false, 2, 3, 1, 0).Write(), 12, -2));
        File<EGT>("trailing", [.. Egt(false, 2, 2, 1, 1).Write(), 9]);
        File<EGT>("padding_used", Patch(Egt(false, 2, 1, 1, 1).Write(), 60, 5));
    }

    #endregion

    #region CTL

    private CTL Ctl(bool bigEndian, int gs, int ga, int ts, int ta, int controls)
    {
        string[] labels = ["Brow Ridge - high / low", "", "Größe", "after\0the end"];
        List<CTL.LinearControl> Controls(int dimension, int count) =>
            Many(count, i => new CTL.LinearControl { Coefficients = Floats(dimension), Label = labels[i % labels.Length] });
        CTL.OffsetControl Offset() => new()
        {
            GeometryCoefficients = Floats(gs), GeometryOffset = Float(), TextureCoefficients = Floats(ts), TextureOffset = Float()
        };
        return new CTL
        {
            BigEndian = bigEndian, GeometryBasisVersion = 0xFEDCBA98, TextureBasisVersion = 0x12345678,
            GeometrySymmetricModes = gs, GeometryAsymmetricModes = ga, TextureSymmetricModes = ts, TextureAsymmetricModes = ta,
            GeometrySymmetricControls = Controls(gs, controls), GeometryAsymmetricControls = Controls(ga, controls / 2),
            TextureSymmetricControls = Controls(ts, controls / 3), TextureAsymmetricControls = Controls(ta, controls / 4),
            // The names aren't written
            Races = Many(5, _ => new CTL.Race
            {
                Age = Offset(), Gender = Offset(),
                Morphs = Many(4, _ => new CTL.RaceMorph
                {
                    GeometryCoefficients = Floats(gs), TextureCoefficients = Floats(ts), Offset = Float()
                }),
                GeometryMean = Floats(gs), TextureMean = Floats(ts), CombinedDensity = Floats((gs + ts) * (gs + ts)),
                GeometryDensity = Floats(gs * gs), TextureDensity = Floats(ts * ts)
            })
        };
    }

    private void CtlFiles()
    {
        object Extra(CTL ctl) => new { first = ctl.AllRaces.Name, names = CTL.RaceNames };
        foreach (var bigEndian in new[] { false, true })
        {
            var order = bigEndian ? "be" : "le";
            File($"full_{order}", Ctl(bigEndian, 4, 3, 2, 1, 8), Extra);
            File($"no_controls_{order}", Ctl(bigEndian, 1, 0, 1, 0, 0), Extra);
            File($"no_texture_{order}", Ctl(bigEndian, 2, 1, 0, 0, 4), Extra);
            File($"no_geometry_{order}", Ctl(bigEndian, 0, 0, 2, 0, 4), Extra);
            File($"empty_{order}", Ctl(bigEndian, 0, 0, 0, 0, 0), Extra);
        }
        var data = Ctl(false, 2, 0, 1, 0, 4).Write();
        File<CTL>("trailing", [.. data, 1]);
        File<CTL>("negative_unused_modes", Patch(Ctl(false, 2, 0, 1, 0, 0).Write(), 20, -7));
        File<CTL>("negative_modes", Patch(Ctl(false, 1, 1, 1, 0, 0).Write(), 24, -1));
        // The label's length is after the count and two coefficients
        File<CTL>("label_too_long", Patch(data, 44, 1 << 20));
        File<CTL>("label_negative", Patch(data, 44, -1));
        File<CTL>("cut", data[..^1]);
    }

    #endregion

    #region TRI

    private enum Uvs { None, Vertex, Face }

    private TRI Tri(bool bigEndian, Uvs uvs, int vertices, int stat, int triangles, int quads, int labels, int morphs)
    {
        int[] Face(int corners) => Ints(corners, Math.Max(1, vertices));
        string Label(int i) => i % 3 == 0 ? "" : i % 3 == 1 ? $"Anger {i}" : "Größe\0x";
        return new TRI
        {
            BigEndian = bigEndian,
            Vertices = Many(vertices + stat, _ => Vector()),
            StatMorphVertexCount = stat,
            Triangles = Many(triangles, _ => Face(3)),
            Quads = Many(quads, _ => Face(4)),
            LabelledVertices = Many(labels, i => new TRI.LabelledVertex { VertexIndex = i, Label = Label(i) }),
            LabelledSurfacePoints = Many(labels, i => new TRI.LabelledSurfacePoint
                { TriangleIndex = i, Barycentric = Vector(), Label = Label(i + 1) }),
            // The other flags are kept
            ExtensionFlags = uvs == Uvs.None ? 0x7FFFFFF0 : bigEndian ? 1 : 0x101,
            UVs = Many(uvs switch { Uvs.None => 0, Uvs.Vertex => vertices, _ => vertices + 3 }, _ => new Vector2(Float(), Float())),
            UVTriangles = uvs == Uvs.Face ? Many(triangles, _ => Face(3)) : null,
            UVQuads = uvs == Uvs.Face ? Many(quads, _ => Face(4)) : null,
            DifferenceMorphs = Many(morphs, i => new TRI.DifferenceMorph { Label = Label(i), Scale = Float(), Deltas = Shorts(vertices * 3) }),
            StatMorphs = Many(morphs, i => new TRI.StatMorph { Label = Label(i + 1), VertexIndices = Ints(i) })
        };
    }

    private void TriFiles()
    {
        object Extra(TRI tri) => new
        {
            tri.MeshVertexCount,
            Deltas = tri.MeshVertexCount <= 0 ? null : tri.DifferenceMorphs.Select(m => Bits([m.GetDelta(tri.MeshVertexCount - 1)]))
        };
        foreach (var bigEndian in new[] { false, true })
        {
            var order = bigEndian ? "be" : "le";
            foreach (var uvs in Enum.GetValues<Uvs>())
                File($"full_{uvs.ToString().ToLowerInvariant()}_{order}", Tri(bigEndian, uvs, 9, 4, 5, 2, 4, 3), Extra);
            File($"triangles_{order}", Tri(bigEndian, Uvs.Face, 6, 0, 4, 0, 0, 0), Extra);
            File($"quads_{order}", Tri(bigEndian, Uvs.Face, 6, 0, 0, 4, 0, 0), Extra);
            File($"points_{order}", Tri(bigEndian, Uvs.Vertex, 3, 0, 0, 0, 0, 0), Extra);
            File($"morphs_{order}", Tri(bigEndian, Uvs.None, 2, 5, 0, 0, 0, 4), Extra);
            // Without vertices the byte order is guessed wrongly
            File($"only_stat_vertices_{order}", Tri(bigEndian, Uvs.Vertex, 0, 5, 0, 0, 0, 2), Extra);
            File($"empty_{order}", new TRI { BigEndian = bigEndian }, Extra);
        }

        // The number of UVs isn't kept when there are none
        File<TRI>("unused_uv_count", Patch(Tri(false, Uvs.None, 3, 0, 1, 0, 0, 1).Write(), 28, 77), Extra);
        // UVs that aren't written, as their flag is missing
        var tri = Tri(false, Uvs.Face, 3, 0, 1, 1, 0, 1);
        tri.ExtensionFlags = 0;
        File("missing_flag", tri, Extra);
        File<TRI>("negative_uv_count", Patch(Tri(false, Uvs.Vertex, 3, 0, 1, 0, 0, 0).Write(), 28, -5), Extra);
        // A negative number of mesh vertices that the stat morphs make up for. With UVs it can't be written
        foreach (var uvs in new[] { Uvs.None, Uvs.Vertex })
        {
            var negative = Patch(Tri(true, uvs, 0, 6, 0, 0, 0, 0).Write(), 8, -2, true);
            var name = uvs.ToString().ToLowerInvariant();
            File<TRI>($"negative_mesh_vertices_{name}", Patch(negative, 44, 8, true), Extra);
            File<TRI>($"negative_vertices_{name}", Patch(negative, 44, 1, true), Extra);
        }

        // Labels whose terminator is missing, and what is behind one
        var labels = Tri(false, Uvs.None, 1, 0, 0, 0, 0, 0);
        labels.LabelledVertices = [new TRI.LabelledVertex { VertexIndex = 3, Label = "Nose Tip" }];
        var data = labels.Write();
        File<TRI>("label_junk", [.. data[..^5], 0, 0x54, 0x69, 0x70, 0x01], Extra);
        File<TRI>("label_unterminated", [.. data[..^1], 0x2E], Extra);
        File<TRI>("label_not_ascii", [.. data[..^3], 0xE9, 0x80, 0], Extra);
        File<TRI>("label_empty", Patch(data[..^9], data.Length - 13, 0), Extra);
        File<TRI>("label_too_long", Patch(data, data.Length - 13, 10), Extra);
        File<TRI>("trailing", [.. data, 1, 2], Extra);
        File<TRI>("padding_used", Patch(data, 60, 1), Extra);
    }

    #endregion

    #region F2TR

    private F2TR F2tr(bool bigEndian, short version, int entries, int groups) => new()
    {
        BigEndian = bigEndian, Version = version,
        Entries = Many(entries, i =>
        {
            int count = i == 3 ? 0 : 3 + 2 * i;
            return new F2TR.Entry
            {
                Name = i == 1 ? "" : i == 2 ? "顔_𝄞.tri" : $"face_{i}.tri", Indices = [.. Shorts(count)],
                // Version 1 has no place for these
                ExtraData = i % 2 == 1 ? [.. Ints(count, int.MaxValue)] : null,
                ExtraData2 = i is 1 or 2 or 3 ? [.. Ints(count, int.MaxValue)] : null
            };
        }),
        Groups = Many(groups, i => new F2TR.Group
        {
            Name = i == 1 ? "" : "face.tri", ID = (short)(i - 1),
            Points = Many(i * 2, _ => new F2TR.Point { Position = Vector(), Index = _random.Next() })
        })
    };

    private void F2trFiles()
    {
        foreach (var bigEndian in new[] { false, true })
        {
            var order = bigEndian ? "be" : "le";
            foreach (short version in new short[] { 1, 4 })
            {
                File($"{version}_full_{order}", F2tr(bigEndian, version, 5, 4));
                File($"{version}_entries_{order}", F2tr(bigEndian, version, 1, 0));
                File($"{version}_groups_{order}", F2tr(bigEndian, version, 0, 3));
                File($"{version}_empty_{order}", F2tr(bigEndian, version, 0, 0));
                // The offsets can point anywhere, and be shared
                var data = F2tr(bigEndian, version, 1, 0).Write();
                int start = version == 1 ? 0x10 : 0x18, size = version == 1 ? 4 : 8, low = bigEndian ? size - 4 : 0;
                byte[] name = bigEndian ? [0x26, 0x05, 0, 0, 0, 0] : [0x05, 0x26, 0, 0, 0, 0];
                File<F2TR>($"{version}_moved_{order}",
                    Patch(Patch([.. data, .. name], start + low, data.Length, bigEndian), start + size + low, data.Length, bigEndian));
            }
            // Other versions are only read without asserts, and are taken for the nearest
            foreach (short version in new short[] { 0, 3, 5 })
            {
                File<F2TR>($"{version}_unknown_{order}", F2tr(bigEndian, version, 3, 2).Write());
                File<F2TR>($"{version}_unknown_lenient_{order}", F2tr(bigEndian, version, 3, 2).Write(), lenient: true);
            }
        }

        // Without asserts, any other byte order is little-endian
        var changed = F2tr(false, 4, 2, 1).Write();
        changed[4] = 1;
        File<F2TR>("byte_order", changed);
        File<F2TR>("byte_order_lenient", changed, lenient: true);
        File("1_most_indices", new F2TR { Entries = [new F2TR.Entry { Name = "a", Indices = [.. new short[32767]] }] });
        // One more makes the count negative, which can't be read
        File("1_too_many_indices", new F2TR { Entries = [new F2TR.Entry { Name = "a", Indices = [.. new short[32768]] }] });
        File("4_many_indices", new F2TR { Version = 4, Entries = [new F2TR.Entry { Name = "a", Indices = [.. new short[32769]] }] });

        // From 21 on, two of the names C# keeps offsets under are the same, and it fails. The tests cover what Rust does
        File("4_most_entries", F2tr(false, 4, 20, 0));
        try
        {
            F2tr(false, 4, 21, 0).Write();
            throw new InvalidOperationException("C# can write more than 20 entries now. Add a fixture.");
        }
        catch (ArgumentException)
        {
        }
    }

    #endregion

    /// <summary>
    /// Files that are cut short or changed: "position (new value | cut) (hash of what is written | unreadable |
    /// unwritable) [lenient]".
    /// </summary>
    private void Damaged()
    {
        var text = new StringBuilder();
        foreach (var name in _names)
        {
            var bytes = System.IO.File.ReadAllBytes(Path.Join(_fixtures.Directory, name + ".bin"));
            if (bytes.Length > 10_000)
                continue;
            text.Append($">{name}\n");
            for (int i = 0; i < 30; i++)
            {
                // Most counts and offsets are at the start
                int position = _random.Next(i % 2 == 0 ? Math.Min(bytes.Length, 0x60) : bytes.Length);
                var damaged = (byte[])bytes.Clone();
                damaged[position] = _random.Next(5) switch
                {
                    0 => 0, 1 => 1, 2 => 0xFF, 3 => (byte)(damaged[position] ^ 1 << _random.Next(8)), _ => (byte)_random.Next(256)
                };
                var cut = i % 6 == 5;
                var lenient = i % 5 == 4;
                var data = cut ? damaged[..position] : damaged;
                BinaryReaderEx.IgnoreAsserts = lenient;
                var outcome = name.Split('/')[0] switch
                {
                    "egm" => Outcome<EGM>(data),
                    "egt" => Outcome<EGT>(data),
                    "ctl" => Outcome<CTL>(data),
                    "tri" => Outcome<TRI>(data),
                    _ => Outcome<F2TR>(data)
                };
                BinaryReaderEx.IgnoreAsserts = false;
                text.Append($"{position:X} {(cut ? "cut" : damaged[position].ToString("X"))} {outcome}{(lenient ? " lenient" : "")}\n");
            }
        }
        _fixtures.Bytes("damaged.txt", Encoding.ASCII.GetBytes(text.ToString()));
    }

    /// <summary>From which size on a file with nothing but the start of each format is taken for one.</summary>
    private void Matches()
    {
        static IEnumerable<bool> Sizes<T>(string start) where T : SoulsFile<T>, new() => Enumerable.Range(0, 80)
            .Select(length => SoulsFile<T>.Is([.. Encoding.ASCII.GetBytes(start).Concat(new byte[80]).Take(length)]));
        _fixtures.Bytes("matches.json", JsonSerializer.SerializeToUtf8Bytes(new
        {
            egm = Sizes<EGM>("FREGM002"), egt = Sizes<EGT>("FREGT003"), ctl = Sizes<CTL>("FRCTL001"),
            tri = Sizes<TRI>("FRTRI003"), f2tr = Sizes<F2TR>("F2TR")
        }));
    }

    private static string Outcome<T>(byte[] data) where T : SoulsFile<T>, new()
    {
        T file;
        try
        {
            file = SoulsFile<T>.ReadIgnoreCompression(data);
        }
        catch (Exception)
        {
            return "unreadable";
        }
        try
        {
            return file.Write().Aggregate(2166136261, (hash, b) => (hash ^ b) * 16777619).ToString("X8");
        }
        catch (Exception)
        {
            return "unwritable";
        }
    }
}
