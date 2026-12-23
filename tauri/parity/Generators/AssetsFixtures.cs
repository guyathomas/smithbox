using System.Buffers.Binary;
using System.Drawing;
using System.Numerics;
using System.Reflection;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;
using SoulsFormats;
using SoulsFormats.Utilities;
using LayoutSemantic = SoulsFormats.FLVER.LayoutSemantic;
using LayoutType = SoulsFormats.FLVER.LayoutType;

namespace Smithbox.Parity;

/// <summary>
/// Models, textures, materials, and the lighting and streaming files that go with them.
///
/// Each file fixture is a .bin with a .json of what C# reads from it. When C# writes something else than it read, that
/// is a .written; when it can't write the file at all, the JSON says so.
/// </summary>
public sealed class AssetsFixtures : IFixtureGenerator
{
    public string Crate => "sb-assets";

    private const BindingFlags Hidden =
        BindingFlags.Instance | BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public;

    private static readonly JsonSerializerOptions Options = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        NumberHandling = JsonNumberHandling.AllowNamedFloatingPointLiterals,
        IncludeFields = true,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
        Converters =
        {
            new EnumNames(), new Values<Color>(c => new { r = c.R, g = c.G, b = c.B, a = c.A }),
            // Texture data is compared by its hash
            new Values<byte[]>(b => b.Length > 200 ? null : b.Select(v => (int)v)),
            new Values<FLVER.VertexBoneWeights>(w => new[] { w[0], w[1], w[2], w[3] }),
            new Values<FLVER.VertexBoneIndices>(w => new[] { w[0], w[1], w[2], w[3] }),
            new Values<FLVER2.GXList>(l => new { items = l.ToArray(), l.TerminatorID, l.TerminatorLength }),
            // A list as well, otherwise
            new Values<TPF>(t => new { t.Textures, t.Platform, t.Encoding, t.Flag2 })
        }
    };

    private Fixtures _fixtures;
    private Random _random;

    public void Generate(Fixtures fixtures)
    {
        Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);
        _fixtures = fixtures;
        _random = new Random(20005);

        Vertices();
        EdgeIndexes();
        Flver2Files();
        Flver0Files();
        Transforms();
        TpfFiles();
        Dds();
        Headerize();
        FromDds();
        MtdFiles();
        MatbinFiles();
        BtlFiles();
        BtabFiles();
        EnflFiles();
        Damaged();
    }

    #region Helpers

    /// <summary>Names of enums, except those that are combined or that Rust keeps as numbers.</summary>
    private sealed class EnumNames : JsonConverterFactory
    {
        private readonly JsonStringEnumConverter _names = new();

        public override bool CanConvert(Type type) =>
            type.IsEnum && type.GetCustomAttribute<FlagsAttribute>() == null
            && type != typeof(FLVER.Node.NodeFlags) && type != typeof(FLVER2.FaceSet.FSFlags)
            && type.DeclaringType != typeof(DDS) && type.DeclaringType != typeof(DDS.PIXELFORMAT);

        public override JsonConverter CreateConverter(Type type, JsonSerializerOptions options) =>
            _names.CreateConverter(type, options);
    }

    private sealed class Values<T>(Func<T, object> convert) : JsonConverter<T>
    {
        public override T Read(ref Utf8JsonReader reader, Type type, JsonSerializerOptions options) =>
            throw new NotSupportedException();

        public override void Write(Utf8JsonWriter writer, T value, JsonSerializerOptions options) =>
            JsonSerializer.Serialize(writer, convert(value), options);
    }

    private void Json(string name, object value) =>
        _fixtures.Bytes(name, JsonSerializer.SerializeToUtf8Bytes(value, Options));

    private T File<T>(string name, T file) where T : SoulsFile<T>, new() => File<T>(name, file.Write());

    private T File<T>(string name, byte[] data, Func<T, object> extra = null) where T : SoulsFile<T>, new()
    {
        // BTL and BTAB can't tell, which is the same as false
        bool matches;
        try
        {
            matches = SoulsFile<T>.Is(data);
        }
        catch (NotImplementedException)
        {
            matches = false;
        }

        var file = SoulsFile<T>.Read(data);
        var value = JsonSerializer.SerializeToElement(file, Options);
        var extraValue = extra?.Invoke(file);

        byte[] written = null;
        try
        {
            written = file.Write();
        }
        catch (Exception e) when (e is NotImplementedException or NotSupportedException)
        {
        }

        _fixtures.Bytes(name + ".bin", data);
        if (written != null && !written.AsSpan().SequenceEqual(data))
            _fixtures.Bytes(name + ".written", written);
        else // One from an earlier run would be taken for what C# writes now
            System.IO.File.Delete(Path.Join(_fixtures.Directory, name + ".written"));
        Json(name + ".json", new { matches, canWrite = written != null, value, extra = extraValue });
        return file;
    }

    /// <summary>FNV-1a, for results too large to store.</summary>
    private static string Hash(ReadOnlySpan<byte> data)
    {
        ulong hash = 0xCBF29CE484222325;
        foreach (var b in data)
            hash = (hash ^ b) * 0x100000001B3;
        return hash.ToString("x16");
    }

    /// <summary>Data that is different everywhere; the tests make the same.</summary>
    private static byte[] Pattern(int length)
    {
        var data = new byte[length];
        for (int i = 0; i < length; i++)
            data[i] = (byte)((uint)i * 2654435761 >> 24);
        return data;
    }

    private static string Try(Func<byte[]> run)
    {
        try
        {
            var data = run();
            return $"{data.Length} {Hash(data)}";
        }
        catch (Exception)
        {
            return "error";
        }
    }

    private float Float() => (float)(_random.NextDouble() * 4 - 2);
    private Vector2 Vec2() => new(Float(), Float());
    private Vector3 Vec3() => new(Float(), Float(), Float());
    private Vector4 Vec4() => new(Float(), Float(), Float(), Float());
    private byte Byte() => (byte)_random.Next(256);
    private short Short() => (short)_random.Next(-32768, 32768);
    private int Int() => _random.Next(int.MinValue, int.MaxValue);
    private bool Bool() => _random.Next(2) == 1;
    private Color Rgba() => Color.FromArgb(Byte(), Byte(), Byte(), Byte());

    private byte[] RandomBytes(int length)
    {
        var data = new byte[length];
        _random.NextBytes(data);
        return data;
    }

    private static void Put(byte[] data, int offset, int value, bool bigEndian)
    {
        if (bigEndian)
            BinaryPrimitives.WriteInt32BigEndian(data.AsSpan(offset), value);
        else
            BinaryPrimitives.WriteInt32LittleEndian(data.AsSpan(offset), value);
    }

    private static int Get(byte[] data, int offset, bool bigEndian) =>
        bigEndian
            ? BinaryPrimitives.ReadInt32BigEndian(data.AsSpan(offset))
            : BinaryPrimitives.ReadInt32LittleEndian(data.AsSpan(offset));

    #endregion

    #region Vertices

    private static readonly MethodInfo ReadVertex = typeof(FLVER.Vertex).GetMethod("Read", Hidden);
    private static readonly MethodInfo WriteVertex = typeof(FLVER.Vertex).GetMethod("Write", Hidden);
    private static readonly MethodInfo PrepareVertex = typeof(FLVER.Vertex).GetMethod("PrepareWrite", Hidden);

    /// <summary>Every type of every member, read from every 16-bit value and written from values that need care.</summary>
    private void Vertices()
    {
        var numbers = Enumerable.Range(0, 0x10000).Select(i => (ushort)i).ToArray();
        _random.Shuffle(numbers);
        var bytes = System.Runtime.InteropServices.MemoryMarshal.AsBytes(numbers.AsSpan()).ToArray();
        _fixtures.Bytes("vertex/bytes.bin", bytes);

        // Halfway between two results of each scale, where rounding matters, and what doesn't fit in the result
        var floats = new List<float>
        {
            0, -0f, 1, -1, 0.5f, -0.5f, 2, -2, 1.0000001f, 0.99999994f, 1e-40f, 1e9f, -1e9f, 3e9f, -3e9f, 1e20f, -1e20f,
            float.MaxValue, float.MinValue, float.NaN, float.PositiveInfinity, float.NegativeInfinity, 128 / 127f,
            -128 / 127f, 256 / 255f, 32768 / 32767f, -32768 / 32767f, 65536 / 65535f, 0.5000076f, 0.50001526f
        };
        foreach (var scale in new[] { 127f, 255f, 32767f, 65535f, 1024f, 2048f })
        {
            for (int i = 0; i < 600; i++)
                floats.Add((_random.Next(-(int)scale - 3, (int)scale + 4) + 0.5f) / scale);
        }
        while (floats.Count < 8192)
            floats.Add(Float() * (floats.Count % 2 == 0 ? 1 : 20));
        var floatArray = floats.ToArray();
        _fixtures.Bytes("vertex/floats.bin", System.Runtime.InteropServices.MemoryMarshal.AsBytes(floatArray.AsSpan()));

        var vertices = Enumerable.Range(0, floatArray.Length).Select(i => TestVertex(floatArray, i)).ToArray();
        var cases = new List<object>();
        foreach (var semantic in Enum.GetValues<LayoutSemantic>())
        foreach (var type in Enum.GetValues<LayoutType>())
        foreach (var bigEndian in new[] { false, true })
        foreach (var uvFactor in semantic == LayoutSemantic.UV ? [1024f, 2048f] : new[] { 1024f })
        {
            var layout = new List<FLVER.LayoutMember> { new(type, semantic) };
            cases.Add(new
            {
                Semantic = semantic,
                Type = type,
                bigEndian,
                uvFactor,
                Read = Try(() => ReadVertices(bytes, floatArray, layout, bigEndian, uvFactor, false)),
                Rewrite = Try(() => ReadVertices(bytes, floatArray, layout, bigEndian, uvFactor, true)),
                Write = Try(() => WriteVertices(vertices, layout, bigEndian, uvFactor))
            });
        }
        Json("vertex/cases.json", cases);
    }

    private static FLVER.Vertex TestVertex(float[] floats, int index)
    {
        int next = index;
        float Next() => floats[(next += 31) % floats.Length];
        int NextInt() => BitConverter.SingleToInt32Bits(Next());
        var vertex = new FLVER.Vertex { Position = new(Next(), Next(), Next()) };
        for (int i = 0; i < 4; i++)
            vertex.BoneWeights[i] = Next();
        for (int i = 0; i < 4; i++)
            vertex.BoneIndices[i] = NextInt();
        vertex.Normal = new(Next(), Next(), Next());
        vertex.NormalW = NextInt();
        vertex.UVs.Add(new(Next(), Next(), Next()));
        vertex.UVs.Add(new(Next(), Next(), Next()));
        vertex.Tangents.Add(new(Next(), Next(), Next(), Next()));
        vertex.Bitangent = new(Next(), Next(), Next(), Next());
        vertex.Colors.Add(new(Next(), Next(), Next(), Next()));
        return vertex;
    }

    private static byte[] ReadVertices(
        byte[] bytes, float[] floats, List<FLVER.LayoutMember> layout, bool bigEndian, float uvFactor, bool rewrite)
    {
        int size = layout[0].Size;
        var data = bytes;
        if (layout[0].Type <= LayoutType.Float4)
        {
            // The fourth is unused for positions and a whole number for normals
            var bw = new BinaryWriterEx(bigEndian);
            for (int i = 0; i < floats.Length; i++)
            {
                bw.WriteSingle((i % 4, layout[0].Semantic) switch
                {
                    (3, LayoutSemantic.Position) => 0,
                    (3, LayoutSemantic.Normal) => i - 4000,
                    _ => floats[i]
                });
            }
            data = bw.FinishBytes();
        }

        var br = new BinaryReaderEx(bigEndian, data);
        var result = new BinaryWriterEx(rewrite && bigEndian);
        for (int i = 0; i < data.Length / size; i++)
        {
            var vertex = new FLVER.Vertex();
            ReadVertex.Invoke(vertex, [br, layout, uvFactor]);
            if (rewrite)
            {
                PrepareVertex.Invoke(vertex, null);
                WriteVertex.Invoke(vertex, [result, layout, uvFactor]);
            }
            else
            {
                Dump(result, vertex);
            }
        }
        return result.FinishBytes();
    }

    private static void Dump(BinaryWriterEx bw, FLVER.Vertex vertex)
    {
        bw.WriteVector3(vertex.Position);
        for (int i = 0; i < 4; i++)
            bw.WriteSingle(vertex.BoneWeights[i]);
        for (int i = 0; i < 4; i++)
            bw.WriteInt32(vertex.BoneIndices[i]);
        bw.WriteVector3(vertex.Normal);
        bw.WriteInt32(vertex.NormalW);
        bw.WriteInt32(vertex.UVs.Count);
        vertex.UVs.ForEach(bw.WriteVector3);
        bw.WriteInt32(vertex.Tangents.Count);
        vertex.Tangents.ForEach(bw.WriteVector4);
        bw.WriteVector4(vertex.Bitangent);
        bw.WriteInt32(vertex.Colors.Count);
        vertex.Colors.ForEach(c => bw.WriteSingles([c.A, c.R, c.G, c.B]));
    }

    private static byte[] WriteVertices(
        FLVER.Vertex[] vertices, List<FLVER.LayoutMember> layout, bool bigEndian, float uvFactor)
    {
        var bw = new BinaryWriterEx(bigEndian);
        foreach (var vertex in vertices)
        {
            PrepareVertex.Invoke(vertex, null);
            WriteVertex.Invoke(vertex, [bw, layout, uvFactor]);
        }
        return bw.FinishBytes();
    }

    #endregion

    #region Edge geometry

    /// <summary>A block of compressed indices that has enough of everything, whatever its triangles need.</summary>
    private byte[] EdgeIndexBlock(int numIndexes, int bitsPerIndex, int maxDelta = int.MaxValue)
    {
        int num1Bytes = numIndexes / 8 + 1;
        int uniqueCount = num1Bytes * 8;
        var bw = new BinaryWriterEx(true);
        bw.WriteUInt16((ushort)uniqueCount);
        bw.WriteUInt16((ushort)(maxDelta == int.MaxValue ? _random.Next(0, 100) : 0));
        bw.WriteUInt16((ushort)num1Bytes);
        bw.WriteByte((byte)bitsPerIndex);
        bw.WriteByte(0);
        bw.WriteBytes(RandomBytes(num1Bytes));
        bw.WriteBytes(RandomBytes((numIndexes / 3 * 2 + 7) / 8));
        bw.WriteBytes(RandomBytes((uniqueCount * bitsPerIndex + 8) / 8));
        return bw.FinishBytes();
    }

    private void EdgeIndexes()
    {
        var bw = new BinaryWriterEx(true);
        for (int bits = 0; bits <= 16; bits++)
        {
            foreach (var count in new[] { 0, 3, 12, 93, 300 })
            {
                var block = EdgeIndexBlock(count, bits);
                var indexes = EdgeGeom.DecompressIndexes(new BinaryReaderEx(true, block), count);
                bw.WriteInt32(block.Length);
                bw.WriteInt32(count);
                bw.WriteBytes(block);
                bw.WriteUInt16s(indexes);
            }
        }
        _fixtures.Bytes("edge_indexes.bin", bw.FinishBytes());
    }

    /// <summary>Two groups of index buffers, and the vertex buffers that go with them.</summary>
    private (byte[] Indices, byte[] Vertices, int VertexCount) EdgeBuffers()
    {
        int[][] groups = [[9, 30], [12]];
        const int vertexCount = 40; // In each buffer
        var indices = new BinaryWriterEx(true);
        var vertices = new BinaryWriterEx(true);
        var blocks = new List<byte[]>();
        for (int g = 0; g < groups.Length; g++)
        {
            bool hasNext = g < groups.Length - 1;
            indices.WriteInt16((short)groups[g].Length);
            indices.WriteInt16(1);
            indices.WriteInt16(2);
            indices.WriteByte(3);
            indices.WriteBoolean(hasNext);
            indices.WriteInt32(g * 80); // Base index
            indices.WriteInt32(hasNext ? 0x20 : 0); // From the end of the headers to the next group
            foreach (var count in groups[g])
            {
                int index = blocks.Count;
                blocks.Add(EdgeIndexBlock(count, 5, 0));
                indices.WriteInt32(blocks[^1].Length);
                indices.ReserveInt32($"Indexes{index}");
                indices.WriteInt32s([0, 0]);
                indices.WriteBytes([1, 2, 3, 4]);
                indices.WriteUInt16((ushort)(index % 2 * vertexCount));
                indices.WriteInt16(0);
                indices.WriteInt32(0x30 + vertexCount * 6);

                indices.WriteInt32((int)vertices.Position);
                indices.WriteInt32s([5, 6, 0, 0]);
                indices.WriteBytes([0x13, 0, 1, 2, 3, 4, 0x21, 5]);
                indices.WriteUInt16(vertexCount);
                indices.WriteUInt16((ushort)count);
                indices.WriteInt32(0);

                vertices.WriteVector4(Vec4());
                vertices.WriteVector4(Vec4());
                vertices.WriteInt32(0x30 + vertexCount * 6);
                vertices.WriteInt32(0x30 + vertexCount * 6 + (index == 2 ? 0x10 : 0));
                vertices.WriteBytes([(byte)(index == 2 ? 8 : 0), 0, 0, 0, 0, 0, 0, 0]);
                vertices.WriteBytes(RandomBytes(vertexCount * 6));
                if (index == 2)
                    vertices.WriteBytes(RandomBytes(0x10)); // Bone indices
            }
            if (hasNext)
                indices.WritePattern(0x20, 0);
        }
        for (int i = 0; i < blocks.Count; i++)
        {
            indices.Pad(0x10);
            indices.FillInt32($"Indexes{i}", (int)indices.Position);
            indices.WriteBytes(blocks[i]);
        }
        return (indices.FinishBytes(), vertices.FinishBytes(), vertexCount * blocks.Count);
    }

    #endregion

    #region FLVER2

    private FLVER.Dummy Dummy() => new()
    {
        Position = Vec3(), Forward = Vec3(), Upward = Vec3(), ReferenceID = Short(), ParentBoneIndex = Short(),
        AttachBoneIndex = Short(), Color = Rgba(), FollowAttachBone = Bool(), UseUpwardVector = Bool(), Unk30 = Int(),
        Unk34 = Int()
    };

    private FLVER.Node Node(string name, short parent) => new()
    {
        Name = name, ParentIndex = parent, FirstChildIndex = Short(), NextSiblingIndex = Short(),
        PreviousSiblingIndex = Short(), Translation = Vec3(), Rotation = Vec3(), Scale = Vec3(),
        BoundingBoxMin = Vec3(), BoundingBoxMax = Vec3(), Flags = (FLVER.Node.NodeFlags)_random.Next(16)
    };

    private FLVER.Vertex Vertex(int uvs, int tangents, int colors)
    {
        var vertex = new FLVER.Vertex
        {
            Position = Vec3(), Normal = Vec3(), NormalW = _random.Next(100), Bitangent = Vec4()
        };
        for (int i = 0; i < 4; i++)
        {
            vertex.BoneIndices[i] = _random.Next(100);
            vertex.BoneWeights[i] = _random.NextSingle();
        }
        for (int i = 0; i < uvs; i++)
            vertex.UVs.Add(Vec3());
        for (int i = 0; i < tangents; i++)
            vertex.Tangents.Add(Vec4());
        for (int i = 0; i < colors; i++)
            vertex.Colors.Add(new(_random.NextSingle(), _random.NextSingle(), _random.NextSingle(), _random.NextSingle()));
        return vertex;
    }

    private static FLVER.LayoutMember Member(LayoutType type, LayoutSemantic semantic, int index = 0, short modifier = 0) =>
        new(type, semantic, index, 0, modifier);

    private FLVER2 Model2(int version, bool bigEndian, bool unicode)
    {
        var model = new FLVER2
        {
            Header = new()
            {
                BigEndian = bigEndian, Version = version, Unicode = unicode, BoundingBoxMin = Vec3(),
                BoundingBoxMax = Vec3(), Unk4A = Bool(), Unk4B = Bool(), Unk4C = Int(), Unk5C = Byte(), Unk5D = Byte(),
                Unk68 = version >= 0x20010 ? 4 : 1, Unk74 = Bool() ? 0x10 : 0
            },
            Dummies = [Dummy(), Dummy()],
            Nodes = [Node("Master", -1), Node(unicode ? "Köpfe 🐉" : "頭", 0), Node("", 1)]
        };

        for (int i = 0; i < 2; i++)
        {
            var list = new FLVER2.GXList
            {
                new(version <= 0x20010 ? "12345" : "GX00", 100 + i, RandomBytes(i * 8))
            };
            if (version >= 0x20010)
            {
                list.Add(new(version <= 0x20010 ? "-7" : "GXMD", 131, RandomBytes(5)));
                list.TerminatorID = i == 0 ? int.MaxValue : -1;
                list.TerminatorLength = i * 12;
            }
            model.GXLists.Add(list);
        }
        FLVER2.Texture Texture(string name) => new(name, $@"N:\表\{name}.tga", Vec2(),
            (FLVER2.Texture.TilingType)_random.Next(6), FLVER2.Texture.TilingType.Repeat, Float(), Float(), Float());
        model.Materials =
        [
            new() { Name = "Stoff", MTD = @"N:\C[DSB]_表.mtd", GXIndex = 0, Index = 7, Textures = [Texture("g_Diffuse"), Texture("g_Bumpmap")] },
            new() { Name = "", MTD = "leer.matxml", GXIndex = -1, Index = 1 },
            new() { Name = "c", MTD = "c.mtd", GXIndex = 1, Index = 2, Textures = [Texture("")] },
            new() { Name = "d", MTD = "d.mtd", GXIndex = 0, Index = 3 }
        ];

        model.BufferLayouts =
        [
            [
                Member(LayoutType.Float3, LayoutSemantic.Position),
                Member(LayoutType.Byte4, LayoutSemantic.Normal),
                Member(LayoutType.UByte4Norm, LayoutSemantic.Tangent),
                Member(LayoutType.UByte4, LayoutSemantic.BoneIndices),
                Member(LayoutType.Short4Norm, LayoutSemantic.BoneWeights),
                Member(LayoutType.Short2, LayoutSemantic.UV)
            ],
            [
                new FLVER.LayoutMember(LayoutType.Color, LayoutSemantic.VertexColor, 0, 1),
                new FLVER.LayoutMember(LayoutType.Color, LayoutSemantic.VertexColor, 1, 1),
                new FLVER.LayoutMember(LayoutType.Short4, LayoutSemantic.UV, 1, 1)
            ],
            [
                Member(LayoutType.Float3, LayoutSemantic.Position),
                Member(LayoutType.Float2, LayoutSemantic.UV),
                Member(LayoutType.Short4Norm, LayoutSemantic.Normal)
            ]
        ];
        // A strip that restarts and has degenerate triangles, in two levels of detail, with one more in motion blur
        List<int> strip = [0, 1, 2, 3, 0xFFFF, 4, 5, 1, 1, 0, 2, 0xFFFF, 3, 4, 5];
        model.Meshes =
        [
            new()
            {
                UseBoneWeights = true, MaterialIndex = 0, NodeIndex = 1, BoneIndices = [2, 0, 1],
                FaceSets =
                [
                    new(FLVER2.FaceSet.FSFlags.None, true, true, 0, strip),
                    new(FLVER2.FaceSet.FSFlags.LodLevel1, true, false, 5, [0, 1, 2]),
                    new(FLVER2.FaceSet.FSFlags.MotionBlur, true, false, -1, strip)
                ],
                VertexBuffers = [new(0), new(1)],
                Vertices = Enumerable.Range(0, 6).Select(_ => Vertex(3, 1, 2)).ToList()
            },
            new()
            {
                MaterialIndex = 2, NodeIndex = 0,
                FaceSets = [new(FLVER2.FaceSet.FSFlags.None, false, true, 0, [0, 1, 2, 2, 1, 0])],
                VertexBuffers = [new(2)],
                Vertices = Enumerable.Range(0, 3).Select(_ => Vertex(1, 0, 0)).ToList()
            }
        ];
        if (version >= 0x20010)
            model.Meshes[0].BoundingBox = new() { Min = Vec3(), Max = Vec3(), Unk = Vec3() };

        if (version >= 0x2001A)
        {
            model.Skeletons = new();
            for (int i = 0; i < 3; i++)
            {
                FLVER2.SkeletonSet.Bone Bone() => new(i)
                {
                    ParentIndex = Short(), FirstChildIndex = Short(), NextSiblingIndex = Short(),
                    PreviousSiblingIndex = Short()
                };
                model.Skeletons.AllSkeletons.Add(Bone());
                if (i > 0)
                    model.Skeletons.BaseSkeleton.Add(Bone());
            }
        }
        return model;
    }

    private static object Faces(FLVER2 model) => model.Meshes.Select(mesh => new
    {
        Faces = mesh.FaceSets.Count > 0 && mesh.Vertices.Count > 0
            ? mesh.GetFaces().Select(f => f.Select(v => mesh.Vertices.IndexOf(v)).ToArray()).ToArray()
            : null,
        Triangles = mesh.FaceSets.SelectMany(f => new[] { false, true },
            (f, all) => new[] { f.Triangulate(true, all), f.Triangulate(false, all) }).ToArray()
    }).ToArray();

    private void Flver2Files()
    {
        int[] versions =
        [
            0x20005, 0x20007, 0x20009, 0x2000B, 0x2000C, 0x2000D, 0x2000E, 0x2000F, 0x20010, 0x20013, 0x20014, 0x20016,
            0x20017, 0x2001A, 0x2001B, 0x20021, 0x20022
        ];
        foreach (var version in versions)
        {
            foreach (var bigEndian in new[] { false, true })
            {
                var model = Model2(version, bigEndian, bigEndian || version % 2 == 0);
                var data = model.Write();
                // C# writes one int where it reads two shorts, so it can't read its own files of these versions
                if (bigEndian && version >= 0x20014)
                    Put(data, 0x68, model.Header.Unk68 << 16, true);
                File<FLVER2>($"flver2/{version:X}_{(bigEndian ? "be" : "le")}", data, Faces);
            }
        }

        File("flver2/empty", new FLVER2());
        File("flver2/empty_mesh", new FLVER2
        {
            Materials = [new()], Meshes = [new() { FaceSets = [], VertexBuffers = [], Vertices = [], BoneIndices = [] }]
        });

        // The terminator's length is counted in another way with this value
        var terminator = Model2(0x20014, false, true);
        terminator.Header.Unk68 = 5;
        File("flver2/terminator", terminator);

        // Members with the modifier aren't in the vertices
        foreach (var bigEndian in new[] { false, true })
        {
            var speedtree = Model2(0x20014, bigEndian, true);
            speedtree.Header.SpecialModifier = short.MinValue;
            speedtree.BufferLayouts[0].Insert(2, Member(LayoutType.Float4, LayoutSemantic.Tangent, 0, short.MinValue));
            File($"flver2/speedtree_{(bigEndian ? "be" : "le")}", speedtree);
        }

        // The size is in the header in old versions, and in each face set in new ones
        foreach (var version in new[] { 0x2000D, 0x20014 })
        {
            var large = Model2(version, false, true);
            large.Meshes[1].FaceSets[0].Indices = [0, 65535, 2, 65537, 70000, 1];
            File($"flver2/indices32_{version:X}", large);
            // Counts as 16-bit, and wraps
            large.Meshes[1].FaceSets[0].Indices = [0, 65536, 2];
            File($"flver2/indices65536_{version:X}", large);
        }

        // Header value that is dropped
        var newest = Model2(0x20022, false, true).Write();
        Put(newest, 0x60, 0x1234, false);
        File<FLVER2>("flver2/20022_header", newest);

        // Index counts that leave the next indices unaligned, every kind of face set, and unusual header values
        foreach (var version in new[] { 0x2000C, 0x20014, 0x2001A })
        {
            foreach (var bigEndian in new[] { false, true })
            {
                var uneven = Model2(version, bigEndian, true);
                uneven.Header.Unk5C = 0x12;
                uneven.Header.Unk5D = 0x34;
                uneven.Meshes[0].FaceSets =
                [
                    new(FLVER2.FaceSet.FSFlags.LodLevel2, false, false, short.MinValue, [2]),
                    new((FLVER2.FaceSet.FSFlags)0x8F010203, false, true, 1, [0, 1, 2, 3, 4]),
                    new(FLVER2.FaceSet.FSFlags.LodLevelEx, true, true, 2, [])
                ];
                uneven.Meshes[0].BoneIndices = [-1];
                uneven.Meshes[1].BoneIndices = [int.MaxValue, 5];
                // A mesh with the layout of another, and one without a material
                var third = Model2(version, bigEndian, true).Meshes[1];
                third.MaterialIndex = -1;
                third.NodeIndex = -5;
                uneven.Meshes.Insert(1, third);
                var data = uneven.Write();
                if (bigEndian && version >= 0x20014)
                    Put(data, 0x68, uneven.Header.Unk68 << 16, true);
                File<FLVER2>($"flver2/uneven_{version:X}_{(bigEndian ? "be" : "le")}", data);
            }
        }

        FitVertexSizes();
        EdgeModels();
    }

    /// <summary>Offsets of a model's face sets, vertex buffers and buffer layouts.</summary>
    private static (int FaceSets, int VertexBuffers, int Layouts) Tables(FLVER2 model)
    {
        int faceSets = 0x80 + model.Dummies.Count * 0x40 + model.Materials.Count * 0x20 + model.Nodes.Count * 0x80
                       + model.Meshes.Count * 0x30;
        int buffers = faceSets + model.Meshes.Sum(m => m.FaceSets.Count) * (model.Header.Version > 0x20007 ? 0x20 : 0x10);
        return (faceSets, buffers, buffers + model.Meshes.Sum(m => m.VertexBuffers.Count) * 0x20);
    }

    /// <summary>Buffers whose vertices are smaller or larger than their layout.</summary>
    private void FitVertexSizes()
    {
        foreach (var (name, difference, tangent) in new[]
                 {
                     ("smaller", -4, true), ("larger", 4, true), ("larger_without", 4, false), ("much_larger", 28, true)
                 })
        {
            var model = Model2(0x2000D, false, true);
            if (!tangent)
                model.BufferLayouts[0].RemoveAll(m => m.Semantic == LayoutSemantic.Tangent);
            // The other mesh has the same layout, and vertices that fit it
            model.Meshes[1].VertexBuffers[0].LayoutIndex = 0;
            model.Meshes[1].Vertices.ForEach(v => v.Tangents.Add(Vec4()));
            int size = model.BufferLayouts[0].Size;
            var data = model.Write();
            Array.Resize(ref data, data.Length + 0x200);
            Put(data, Tables(model).VertexBuffers + 8, size + difference, false);
            File<FLVER2>($"flver2/{name}", data);
        }
    }

    private void EdgeModels()
    {
        var (indices, vertices, vertexCount) = EdgeBuffers();
        foreach (var name in new[] { "edge", "edge_with_positions", "edge_flag" })
        {
            // The first buffer's edge data goes at the end of the file, and its layout and size are changed to match
            var model = new FLVER2
            {
                Header = new() { BigEndian = true, Version = 0x2000D },
                Materials = [new() { Name = "edge" }],
                BufferLayouts =
                [
                    [Member(LayoutType.Float3, LayoutSemantic.Position)],
                    name == "edge_with_positions"
                        ? [Member(LayoutType.Float3, LayoutSemantic.Position), Member(LayoutType.Short2, LayoutSemantic.UV)]
                        : [Member(LayoutType.Short2, LayoutSemantic.UV)]
                ],
                Meshes =
                [
                    new()
                    {
                        FaceSets = [new(FLVER2.FaceSet.FSFlags.None, false, true, 0, [0, 1, 2])],
                        VertexBuffers = [new(0), new(1)],
                        Vertices = Enumerable.Range(0, vertexCount).Select(_ => Vertex(1, 0, 0)).ToList()
                    }
                ]
            };
            var data = model.Write();
            var tables = Tables(model);
            int dataOffset = Get(data, 0xC, true);
            Put(data, tables.VertexBuffers, 0x60000000, true);
            if (name != "edge_flag")
            {
                int indicesOffset = data.Length;
                data = [.. data, .. indices];
                Array.Resize(ref data, (data.Length + 0xF) / 0x10 * 0x10);
                int verticesOffset = data.Length;
                data = [.. data, .. vertices];

                data[0x48] = 8;
                Put(data, tables.FaceSets, 0x40000000, true);
                Put(data, tables.FaceSets + 8, indices.Length, true);
                Put(data, tables.FaceSets + 0xC, indicesOffset - dataOffset, true);
                Put(data, tables.VertexBuffers + 8, 1, true);
                Put(data, tables.VertexBuffers + 0x1C, verticesOffset - dataOffset, true);
                int members = Get(data, tables.Layouts + 0xC, true);
                Put(data, members + 8, (int)LayoutType.EdgeCompressed, true);
            }
            File<FLVER2>($"flver2/{name}", data);
        }
    }

    #endregion

    #region FLVER0

    private FLVER0 Model0(int version, bool bigEndian, bool unicode)
    {
        FLVER0.BufferLayout full =
        [
            Member(LayoutType.Float3, LayoutSemantic.Position),
            Member(LayoutType.UByte4, LayoutSemantic.BoneIndices),
            Member(LayoutType.Short4Norm, LayoutSemantic.BoneWeights),
            Member(LayoutType.Byte4Norm, LayoutSemantic.Tangent),
            Member(LayoutType.UByte4Norm, LayoutSemantic.Normal),
            Member(LayoutType.UByte4Norm, LayoutSemantic.VertexColor),
            Member(LayoutType.Short2, LayoutSemantic.UV)
        ];
        FLVER0.BufferLayout small =
        [
            Member(LayoutType.Float3, LayoutSemantic.Position), Member(LayoutType.Byte4, LayoutSemantic.Normal),
            Member(LayoutType.Short4, LayoutSemantic.UV)
        ];
        FLVER0.Mesh Mesh(byte material, int layout, List<int> indices, int count)
        {
            var mesh = new FLVER0.Mesh
            {
                Dynamic = (byte)_random.Next(3), MaterialIndex = material, CullBackfaces = Bool(), TriangleStrip = layout == 0,
                NodeIndex = (short)_random.Next(3), Indices = indices, LayoutIndex = layout,
                Vertices = Enumerable.Range(0, count).Select(_ => Vertex(2, 1, 1)).ToList()
            };
            for (int i = 0; i < material * 14; i++)
                mesh.BoneIndices[i] = (short)i;
            return mesh;
        }
        return new FLVER0
        {
            Header = new()
            {
                BigEndian = bigEndian, Version = version, Unicode = unicode, BoundingBoxMin = Vec3(),
                BoundingBoxMax = Vec3(), Unk4A = Byte(), Unk4B = Byte(), Unk4C = Int(), Unk5C = Byte(),
                VertexIndexSize = 16
            },
            Dummies = [Dummy(), Dummy()],
            Nodes = [Node("Master", -1), Node(unicode ? "Köpfe 🐉" : "頭", 0), Node("", 1)],
            Materials =
            [
                new()
                {
                    Name = "Stoff", MTD = @"N:\A01_表.mtd", Layouts = [full],
                    Textures = [new("g_Diffuse", @"N:\表\a.tga"), new(null, @"N:\b.tga"), new("", "")]
                },
                // One layout, or a list whose second is used
                new() { Name = "", MTD = "x.mtd", Layouts = version > 0xF ? [full, small] : [small] }
            ],
            Meshes =
            [
                Mesh(0, 0, [0, 1, 2, 3, 0xFFFF, 4, 5, 1, 1, 0, 2, 0xFFFF, 3, 4, 5], 6),
                Mesh(1, version > 0xF ? 1 : 0, [0, 1, 2, 2, 1, 0], 3),
                Mesh(1, 0, [], 0)
            ]
        };
    }

    private void Flver0Files()
    {
        object Extra(FLVER0 model) => model.Meshes.Select(mesh => new
        {
            Triangles = new[] { mesh.Triangulate(model.Header.Version, false, false), mesh.Triangulate(model.Header.Version, true, false), mesh.Triangulate(model.Header.Version, false, true) },
            FaceCounts = new[] { mesh.GetFaceCount(model.Header.Version, false), mesh.GetFaceCount(model.Header.Version, true) }
        }).ToArray();

        foreach (var version in new[] { 0x0E, 0x0F, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x10002, 0x10003 })
        {
            foreach (var bigEndian in new[] { false, true })
            {
                var model = Model0(version, bigEndian, bigEndian || version % 2 == 0);
                File<FLVER0>($"flver0/{version:X}_{(bigEndian ? "be" : "le")}", model.Write(), Extra);
            }
        }

        File("flver0/empty", new FLVER0 { Header = new() { Version = 0x14, VertexIndexSize = 16 } });

        foreach (var size in new byte[] { 16, 32 })
        {
            var large = Model0(0x15, true, true);
            large.Header.VertexIndexSize = size;
            if (size == 16)
                large.Meshes[1].Indices = [0, 65536, 2];
            File<FLVER0>($"flver0/indices32_{size}", large.Write());
        }

        // Offsets and counts in the other byte order
        var reversed = Model0(0x15, true, true);
        var data = reversed.Write();
        void Reverse(int offset) => data.AsSpan(offset, 4).Reverse();
        int materials = 0x80 + reversed.Dummies.Count * 0x40;
        for (int i = 0; i < reversed.Materials.Count; i++)
        {
            int header = Get(data, materials + i * 0x20 + 0x14, true);
            int count = Get(data, header, true);
            Reverse(materials + i * 0x20 + 0x14);
            Reverse(header);
            Reverse(header + 4);
            for (int j = 0; j < count; j++)
                Reverse(header + 0x10 + j * 4);
        }
        int meshes = materials + reversed.Materials.Count * 0x20 + reversed.Nodes.Count * 0x80;
        for (int i = 0; i < reversed.Meshes.Count; i++)
        {
            int list = meshes + i * 0x64 + 0x58;
            int header = Get(data, list, true);
            Reverse(list);
            Reverse(header);
            Reverse(header + 4);
            Reverse(header + 0x14);
            Reverse(header + 0x18);
        }
        File<FLVER0>("flver0/reversed", data, Extra);
    }

    private void Transforms()
    {
        var model = new FLVER0
        {
            Nodes = [Node("a", -1), Node("b", 0), Node("c", 1), Node("d", 0)]
        };
        float[] Values(Matrix4x4 m) =>
            [m.M11, m.M12, m.M13, m.M14, m.M21, m.M22, m.M23, m.M24, m.M31, m.M32, m.M33, m.M34, m.M41, m.M42, m.M43, m.M44];
        Json("transforms.json", new
        {
            model.Nodes,
            Local = model.Nodes.Select(n => Values(n.ComputeLocalTransform())),
            World = model.Nodes.Select((_, i) => Values(model.ComputeBoneWorldMatrix(i)))
        });
    }

    #endregion

    #region TPF

    private static byte[] DdsFile(int width, int height, int mips, string fourCC, DDS.DXGI_FORMAT format, DDS.DDSCAPS2 caps2,
        int depth, int length)
    {
        var dds = new DDS
        {
            dwWidth = width, dwHeight = height, dwMipMapCount = mips, dwDepth = depth, dwCaps2 = caps2,
            header10 = fourCC == "DX10"
                ? new() { dxgiFormat = format, miscFlag = caps2.HasFlag(DDS.DDSCAPS2.CUBEMAP) ? DDS.RESOURCE_MISC.TEXTURECUBE : 0 }
                : null
        };
        dds.ddspf.dwFourCC = fourCC;
        return dds.Write(Pattern(length));
    }

    private static object TextureData(TPF tpf) => tpf.Textures.Select(t => $"{t.Bytes.Length} {Hash(t.Bytes)}").ToArray();

    private void TpfFiles()
    {
        TPF.TexHeader Header() => new()
        {
            Width = 16, Height = 8, TextureCount = 1, Unk1 = Int(), Unk2 = 0xD, Unk3 = Int(), Remap = 0xAAE4, DXGIFormat = 77
        };
        TPF Container(TPF.TPFPlatform platform, byte encoding, byte flag2)
        {
            var tpf = new TPF { Platform = platform, Encoding = encoding, Flag2 = flag2 };
            int index = 0;
            foreach (var (type, flags1, length) in new[]
                     {
                         (TPF.TexType.Texture, 0, 77), (TPF.TexType.Cubemap, 1, 64), (TPF.TexType.Volume, 0x80, 0),
                         (TPF.TexType.TextureArray, 0, 33)
                     })
            {
                bool isPc = platform == TPF.TPFPlatform.PC;
                tpf.Textures.Add(new(platform)
                {
                    Name = index == 1 ? "表_n" : $"texture_{index}", Format = (byte)(index * 5), Type = type, Mipmaps = (byte)index,
                    Flags1 = (byte)flags1, Header = isPc ? null : Header(),
                    Bytes = isPc
                        ? DdsFile(16, 8, index, "DXT5", 0, type switch
                        {
                            TPF.TexType.Cubemap => DDS.DDSCAPS2.CUBEMAP, TPF.TexType.Volume => DDS.DDSCAPS2.VOLUME, _ => 0
                        }, 0, length)
                        : RandomBytes(length),
                    FloatStruct = index == 1 ? new() { Unk00 = Int(), Values = [Float(), Float(), Float()] } : null
                });
                index++;
            }
            return tpf;
        }

        foreach (var platform in Enum.GetValues<TPF.TPFPlatform>())
        {
            foreach (var (encoding, flag2) in new (byte, byte)[] { (0, 0), (1, 3), (2, 1), (1, 2) })
                File<TPF>($"tpf/{platform}_{encoding}{flag2}", Container(platform, encoding, flag2).Write(), TextureData);
        }
        File("tpf/empty", new TPF());

        // Each of the ways the data is laid out in the games' files
        int layoutIndex = 0;
        foreach (var layout in new TPF.TpfLayout[]
                 {
                     new() { FirstAlign = 0x100, DataAlign = 0x80, TrailAlign = 0x10, SizeRule = TPF.TpfLayout.DataSizeRule.FileEndMinusFirstStart },
                     new() { FirstAlign = 0x10, DataAlign = 4, TrailAlign = 1, SizeRule = TPF.TpfLayout.DataSizeRule.FileEndMinusNamesEnd },
                     new() { FirstAlign = 0x10, DataAlign = 0x10, TrailAlign = 0x40, SizeRule = TPF.TpfLayout.DataSizeRule.SumOfSizes },
                     new() { FirstAlign = 0x10, DataAlign = 0x10, TrailAlign = 0x40, SizeRule = TPF.TpfLayout.DataSizeRule.LastEndMinusFirstStart },
                     new() { FirstGap = [1, 2, 3], DataAlign = 8, Trailing = [4, 5, 6, 0, 0], SizeRule = TPF.TpfLayout.DataSizeRule.LastEndMinusFirstStart }
                 })
        {
            var tpf = Container(TPF.TPFPlatform.PS3, 1, 1);
            tpf.Layout = layout;
            var data = tpf.Write();
            File<TPF>($"tpf/layout_{layoutIndex}", data, TextureData);
            if (layoutIndex == 0)
            {
                // Padding that isn't zeroes
                int first = Get(data, 0x10, true) - 1;
                int second = Get(data, 0x10 + 0x20, true) - 1;
                data[first] = 0xEE;
                data[second] = 0xDD;
                data[^1] = 0xCC;
                File<TPF>("tpf/layout_padding", data, TextureData);
            }
            layoutIndex++;
        }
        // The size matches nothing, so the layout is lost
        var odd = Container(TPF.TPFPlatform.PS3, 1, 1).Write();
        Put(odd, 4, 1, true);
        File<TPF>("tpf/layout_unknown", odd, TextureData);

        // The image count of a cubemap, corrected when read and restored when written
        var cubemap = new TPF();
        var cubemapDds = DdsFile(8, 8, 1, "DX10", DDS.DXGI_FORMAT.BC7_UNORM, DDS.DDSCAPS2.CUBEMAP, 0, 64 * 6);
        cubemapDds[0x8C] = 6;
        cubemap.Textures.Add(new("cube", 102, 0, cubemapDds, TPF.TPFPlatform.PC));
        cubemap.Textures.Add(new("plain", 0, 0, DdsFile(8, 8, 1, "DXT1", 0, 0, 0, 32), TPF.TPFPlatform.PC));
        File<TPF>("tpf/cubemap", cubemap.Write(), TextureData);

        // Editing a texture: the type and mipmaps follow the new file
        var edited = SoulsFile<TPF>.Read(cubemap.Write());
        edited.Textures[0].Bytes = DdsFile(32, 16, 0, "DXT5", 0, DDS.DDSCAPS2.VOLUME, 2, 1024);
        _fixtures.Bytes("tpf/edited.bin", edited.Write());

        CompressedTexture();
    }

    /// <summary>A PS3 texture with DCP_EDGE compression, which C# can only read.</summary>
    private void CompressedTexture()
    {
        var chunks = new[] { Pattern(0x10000), RandomBytes(300), new byte[0x234] };
        var body = new BinaryWriterEx(true);
        var table = new BinaryWriterEx(true);
        for (int i = 0; i < chunks.Length; i++)
        {
            bool isCompressed = i != 1;
            var data = chunks[i];
            if (isCompressed)
            {
                using var stream = new MemoryStream();
                using (var deflate = new System.IO.Compression.DeflateStream(stream, System.IO.Compression.CompressionMode.Compress))
                    deflate.Write(data);
                data = stream.ToArray();
            }
            table.WriteInt32s([0, (int)body.Position, data.Length, isCompressed ? 1 : 0]);
            body.WriteBytes(data);
            body.Pad(0x10);
        }
        var bodyBytes = body.FinishBytes();
        var dcp = new BinaryWriterEx(true);
        dcp.WriteASCII("DCP\0EDGE");
        dcp.WriteInt32s([0x20, 0x9000000, 0x10000, 0, 0, 0x100100]);
        dcp.WriteASCII("DCS\0");
        dcp.WriteInt32s([chunks.Sum(c => c.Length), bodyBytes.Length, 0]);
        dcp.WriteBytes(bodyBytes);
        dcp.WriteASCII("DCA\0");
        dcp.WriteInt32(0x8);
        dcp.WriteASCII("EgdT");
        dcp.WriteInt32s([0x10000, 0x20, 0x10, 0x10000, 0x20 + chunks.Length * 0x10, chunks.Length, 0x100000]);
        dcp.WriteBytes(table.FinishBytes());

        var tpf = new TPF { Platform = TPF.TPFPlatform.PS3 };
        tpf.Textures.Add(new(TPF.TPFPlatform.PS3) { Name = "edge", Bytes = dcp.FinishBytes(), Header = new() { Width = 1, Height = 1 } });
        foreach (var flags1 in new byte[] { 2, 3 })
        {
            var data = tpf.Write();
            data[0x10 + 0xB] = flags1;
            File<TPF>($"tpf/compressed_{flags1}", data, TextureData);
        }
    }

    private void Dds()
    {
        string[] fourCCs =
        [
            "DXT1", "DXT2", "DXT3", "DXT4", "DXT5", "ATI1", "ATI2", "BC4U", "BC4S", "BC5U", "BC5S", "RGBG", "GRGB", "YUY2",
            "$\0\0\0", "n\0\0\0", "o\0\0\0", "p\0\0\0", "q\0\0\0", "r\0\0\0", "s\0\0\0", "t\0\0\0", "\0\0\0\0", "BC4", "ABCDEF"
        ];
        var headers = new List<object>();
        void Header(byte[] data)
        {
            var dds = new DDS(data);
            var rewritten = dds.Write(data[dds.DataOffset..]);
            headers.Add(new
            {
                Data = Convert.ToHexString(data), Value = dds, Format = (int)dds.GetDXGIFormat(), dds.DataOffset,
                Rewritten = rewritten.AsSpan().SequenceEqual(data)
            });
        }
        foreach (var fourCC in fourCCs)
            Header(DdsFile(_random.Next(5000), _random.Next(5000), _random.Next(15), fourCC, 0, 0, _random.Next(5), 4));
        for (int i = 0; i < 5; i++)
        {
            // Values everywhere
            var dds = new DDS
            {
                dwFlags = (DDS.DDSD)Int(), dwHeight = Int(), dwWidth = Int(), dwPitchOrLinearSize = Int(), dwDepth = Int(),
                dwMipMapCount = Int(), dwCaps = (DDS.DDSCAPS)Int(), dwCaps2 = (DDS.DDSCAPS2)Int(), dwCaps3 = Int(),
                dwCaps4 = Int(), dwReserved2 = Int(),
                header10 = new()
                {
                    dxgiFormat = (DDS.DXGI_FORMAT)(i * 27), resourceDimension = (DDS.DIMENSION)(2 + i % 3),
                    miscFlag = (DDS.RESOURCE_MISC)Int(), arraySize = (uint)Int(), miscFlags2 = (DDS.ALPHA_MODE)i
                }
            };
            for (int j = 0; j < 11; j++)
                dds.dwReserved1[j] = Int();
            dds.ddspf = new()
            {
                dwFlags = (DDS.DDPF)Int(), dwFourCC = "DX10", dwRGBBitCount = Int(), dwRBitMask = (uint)Int(),
                dwGBitMask = (uint)Int(), dwBBitMask = (uint)Int(), dwABitMask = (uint)Int()
            };
            Header(dds.Write([1, 2, 3]));
        }

        var mipCounts = new List<int[]>();
        var determineMipCount = typeof(Headerizer).GetMethod("DetermineMipCount", Hidden);
        for (int size = 1; size <= short.MaxValue; size++)
        {
            int count = (int)determineMipCount.Invoke(null, [size, 1]);
            if (mipCounts.Count == 0 || mipCounts[^1][1] != count)
                mipCounts.Add([size, count]);
        }

        Json("dds.json", new
        {
            Headers = headers,
            Names = Enumerable.Range(0, 116).Select(i => ((DDS.DXGI_FORMAT)i).ToString()),
            Known = Enumerable.Range(0, 300).Where(i => Enum.IsDefined((DDS.DXGI_FORMAT)i)),
            TextureFormats = Headerizer.textureFormatMap.ToDictionary(p => p.Key, p => (int)p.Value),
            // Bytes of a block or pixel, size of a block, and bits per pixel, of the library that undoes the swizzling
            Sizes = Enumerable.Range(0, 192).Select(i =>
            {
                try
                {
                    DrSwizzler.Util.GetsourceBytesPerPixelSetAndPixelSize((DrSwizzler.DDS.DXEnums.DXGIFormat)i, out int bytes, out int block, out int bits);
                    return new[] { bytes, block, bits };
                }
                catch (Exception)
                {
                    return null;
                }
            }).Select(s => s ?? []),
            // Where the count changes
            MipCounts = mipCounts
        });
    }

    private void Headerize()
    {
        byte[] formats =
        [
            0, 1, 3, 5, 6, 8, 9, 10, 16, 22, 23, 24, 25, 26, 29, 33, 100, 102, 103, 104, 105, 106, 107, 108, 109, 110, 112, 113,
            115
        ];
        (int, int)[] sizes =
        [
            (64, 64), (128, 32), (32, 128), (256, 4), (4, 256), (100, 60), (60, 100), (1, 1), (3, 5), (8, 8), (4, 4), (16, 16),
            (17, 33), (0, 0), (512, 16)
        ];
        var data = Pattern(0x40000);
        var cases = new List<string>();
        void Case(TPF.TPFPlatform platform, byte format, TPF.TexType type, int width, int height, int mips, int count, int length)
        {
            var texture = new TPF.Texture(platform)
            {
                Format = format, Type = type, Mipmaps = (byte)mips, Bytes = data[..length],
                Header = new()
                {
                    Width = (short)width, Height = (short)height, TextureCount = count,
                    DXGIFormat = (int)Headerizer.textureFormatMap[format]
                }
            };
            cases.Add($"{(int)platform} {format} {(int)type} {width} {height} {mips} {count} {length} " + Try(texture.Headerize));
        }

        foreach (var platform in new[] { TPF.TPFPlatform.PC, TPF.TPFPlatform.PS3, TPF.TPFPlatform.PS4 })
        {
            // Each format, whole and with mipmaps, then anything
            foreach (var format in formats)
            {
                Case(platform, format, TPF.TexType.Texture, 64, 64, 1, 1, 64 * 64 * 8);
                Case(platform, format, TPF.TexType.Texture, 64, 32, 6, 0, 0x10000);
                Case(platform, format, TPF.TexType.Cubemap, 32, 32, 0, 6, 0x40000);
            }
            for (int i = 0; i < 700; i++)
            {
                var (width, height) = sizes[_random.Next(sizes.Length)];
                var type = (TPF.TexType)_random.Next(4);
                int count = type == TPF.TexType.Texture ? 1 : _random.Next(0, 8);
                Case(platform, formats[_random.Next(formats.Length)], type, width, height, _random.Next(12), count,
                    _random.Next(4) == 0 ? _random.Next(4, 0x2000) : 0x40000);
            }
        }
        _fixtures.Bytes("headerize.txt", Encoding.ASCII.GetBytes(string.Join('\n', cases)));
    }

    /// <summary>Textures made from DDS files.</summary>
    private void FromDds()
    {
        (string, DDS.DXGI_FORMAT)[] formats =
        [
            ("DXT1", 0), ("DXT5", 0), ("ATI2", 0), ("q\0\0\0", 0), ("\0\0\0\0", 0), ("DX10", DDS.DXGI_FORMAT.BC7_UNORM),
            ("DX10", DDS.DXGI_FORMAT.B8G8R8A8_UNORM), ("DX10", DDS.DXGI_FORMAT.A8_UNORM), ("DX10", DDS.DXGI_FORMAT.B5G5R5A1_UNORM),
            ("DX10", DDS.DXGI_FORMAT.UNKNOWN), ("DX10", DDS.DXGI_FORMAT.R1_UNORM)
        ];
        (int, int)[] sizes = [(64, 64), (128, 32), (32, 128), (256, 4), (100, 60), (1, 1), (3, 5), (8, 8), (4, 4), (17, 33)];
        var cases = new List<string>();
        foreach (var platform in new[] { TPF.TPFPlatform.PC, TPF.TPFPlatform.PS3, TPF.TPFPlatform.PS4 })
        {
            for (int i = 0; i < 400; i++)
            {
                int formatIndex = _random.Next(formats.Length);
                var (fourCC, format) = formats[formatIndex];
                var (width, height) = sizes[_random.Next(sizes.Length)];
                int mips = _random.Next(9);
                int depth = _random.Next(4);
                var caps2 = (i % 4) switch
                {
                    1 => DDS.DDSCAPS2.CUBEMAP, 2 => DDS.DDSCAPS2.VOLUME, _ => (DDS.DDSCAPS2)0
                };
                int length = _random.Next(8) == 0 ? 0x400 : 0x40000;
                var file = DdsFile(width, height, mips, fourCC, format, caps2, depth, length);
                string result;
                try
                {
                    var texture = new TPF.Texture("name", 5, 0, file, platform);
                    var h = texture.Header;
                    result = $"{(int)texture.Type} {texture.Mipmaps} {h?.Width} {h?.Height} {h?.TextureCount} {h?.Unk2} {h?.DXGIFormat} "
                             + $"{texture.Bytes.Length} {Hash(texture.Bytes)}";
                }
                catch (Exception)
                {
                    result = "error";
                }
                cases.Add($"{(int)platform} {formatIndex} {width} {height} {mips} {depth} {(uint)caps2} {length} {Hash(file)} | {result}");
            }
        }
        _fixtures.Bytes("from_dds.txt", Encoding.ASCII.GetBytes(string.Join('\n', cases)));
    }

    #endregion

    #region Materials, lights and lists

    private void MtdFiles()
    {
        var mtd = new MTD { ShaderPath = @"N:\表\shader.spx", Description = "説明 of it" };
        object[] values = [null, true, 5, new[] { 1, -2 }, 0.5f, new[] { 1f, 2.5f }, new[] { 1f, 2, 3 }, new[] { 1f, 2, 3, 4.25f }];
        foreach (var type in Enum.GetValues<MTD.ParamType>())
            mtd.Params.Add(new("g_" + type, type, values[(int)type]));
        mtd.Params.Add(new("g_BlendMode", MTD.ParamType.Int, (int)MTD.BlendMode.LSWaterWave));
        mtd.Textures.Add(new() { Type = "g_表", UVNumber = 1, ShaderDataIndex = 2 });
        mtd.Textures.Add(new() { Type = "g_Bumpmap", Extended = true, Path = @"N:\表.tif", UVNumber = 2, UnkFloats = [1, 0.25f] });
        mtd.Textures.Add(new() { Type = "", Extended = true });
        File("mtd/full", mtd);
        File("mtd/empty", new MTD { ShaderPath = "", Description = "" });
        File("mtd/default", new MTD());

        // Type names in another case
        var data = mtd.Write();
        int position = data.AsSpan().IndexOf("float2"u8);
        data[position] = (byte)'F';
        File<MTD>("mtd/type_case", data);
    }

    private void MatbinFiles()
    {
        var matbin = new MATBIN { ShaderPath = @"N:\表\shader.spx", SourcePath = "Quelle 🐉.matxml", Key = 0xDEADBEEF };
        foreach (var (type, value) in new (MATBIN.ParamType, object)[]
                 {
                     (MATBIN.ParamType.Bool, true), (MATBIN.ParamType.Bool, false), (MATBIN.ParamType.Int, -5),
                     (MATBIN.ParamType.Int2, new[] { 1, -2 }), (MATBIN.ParamType.Float, 0.1f),
                     (MATBIN.ParamType.Float2, new[] { 1f, 2.5f }), (MATBIN.ParamType.Float3, new[] { 1f, 2, 3 }),
                     (MATBIN.ParamType.Float4, new[] { 1f, 2, 3, 4.25f }), (MATBIN.ParamType.Float5, new[] { 1f, 2, 3, 4, 5.5f })
                 })
            matbin.Params.Add(new() { Name = $"p_{type}", Type = type, Value = value, Key = (uint)Int() });
        matbin.Samplers.Add(new() { Type = "g_表", Path = @"N:\表.tif", Key = 7, Unk14 = Vec2() });
        matbin.Samplers.Add(new());
        File("matbin/full", matbin);
        File("matbin/empty", new MATBIN());

        // The two floats after a Float3, which become 1
        var data = matbin.Write();
        var param = SoulsFile<MATBIN>.Read(data).Params.FindIndex(p => p.Type == MATBIN.ParamType.Float3);
        int valueOffset = Get(data, 0x38 + param * 0x28 + 8, false);
        Put(data, valueOffset + 0xC, 0, false);
        File<MATBIN>("matbin/float3", data);
    }

    private BTL.Light Light(string name, string texture) => new()
    {
        Name = name, Type = (BTL.LightType)_random.Next(3), Position = Vec3(), Rotation = Vec3(), Radius = Float(),
        DiffuseColor = Color.FromArgb(255, Rgba()), DiffusePower = Float(), SpecularColor = Color.FromArgb(255, Rgba()), SpecularPower = Float(),
        CastShadows = Bool(), ShadowColor = Rgba(), FlickerIntervalMin = Float(), FlickerIntervalMax = Float(),
        FlickerBrightnessMult = Float(), VerticalFov = Float(), HorizontalFov = Float(), NearDistance = Float(), EventID = Int(),
        TranslucencyIntensity = Float(), TranslucencyPower = Float(), ShadowDepthBias = (sbyte)Byte(), ShadowModelCullFlip = Bool(),
        SourceRadius = Float(), ShadowIntensity = Float(), BakesIrradianceVolumeDirect = Bool(), BakesIrradianceVolumeIndirect = Bool(),
        CachesShadow = Bool(), BakesShadow = Bool(), ViewDistance = Float(), IrradianceVolumeDirectScale = Float(),
        IrradianceVolumeIndirectScale = Float(), ScatteringScale = Float(), ScatteringFlickerInfluence = Float(), ScatteringG = Float(),
        OverridesScatteringG = Bool(), AntiExposureRate = Float(), ShadowSpecLevel = Byte(), UnkE5 = (sbyte)Byte(),
        UsesProjectionTexture = Bool(), ProjectionTextureName = texture, Unk1C = Bool(), Unk30 = Float(), Unk34 = Float(), Unk50 = Int(),
        Unk54 = Float(), Unk5C = Int(), Unk64 = RandomBytes(4), Unk68 = Float(), Unk70 = Float(), Unk84 = RandomBytes(4), Unk88 = Float(),
        Unk90 = Float(), LightingModel = Byte(), UnkA1 = Byte(), UnkE8 = Int(), UnkEC = Int(), UniqueIdTime = (uint)Int(),
        UniqueIdPart1 = (uint)Int(), UniqueIdPart2 = (uint)Int(), UniqueIdPart3 = (uint)Int()
    };

    private void BtlFiles()
    {
        foreach (var version in new[] { 1, 2, 5, 6, 15, 16, 18, 19 })
        {
            foreach (var size in new[] { 0xC0, 0xC8, 0xE8, 0xF0 })
            {
                File($"btl/{version}_{size:X}", new BTL
                {
                    Version = version, LightSize = size, LongOffsets = size != 0xC0,
                    // Names of each length modulo the padding
                    Lights = [Light("", ""), Light("動的 light", "projection"), Light("1234567", ""), Light("m10_00", "p")]
                });
            }
        }
        File("btl/empty", new BTL());

        var light = new BTL.Light { UniqueIdTime = 0, UniqueIdPart1 = 0, UniqueIdPart2 = 0, UniqueIdPart3 = 0 };
        File("btl/default", new BTL { Lights = [light] });
    }

    private void BtabFiles()
    {
        foreach (var bigEndian in new[] { false, true })
        {
            foreach (var longFormat in new[] { false, true })
            {
                BTAB.Entry Entry(string part, string material) => new()
                {
                    PartName = part, MaterialName = material, AtlasID = Int(), UVOffset = Vec2(), UVScale = Vec2()
                };
                var suffix = (bigEndian ? "be" : "le") + (longFormat ? "64" : "32");
                File($"btab/{suffix}", new BTAB
                {
                    BigEndian = bigEndian, LongFormat = longFormat,
                    Entries = [Entry("m000", "材質 #1"), Entry("", "abc"), Entry("ab", ""), new()]
                });
                File($"btab/empty_{suffix}", new BTAB { BigEndian = bigEndian, LongFormat = longFormat, Entries = [] });
            }
        }
    }

    private void EnflFiles()
    {
        ENFL List(int count) => new()
        {
            Strings = Enumerable.Range(0, count).Select(i => $"map:/m{i % 7:D2}/表_{_random.Next(100000):D6}.mapbnd").ToList(),
            Struct2s = Enumerable.Range(0, count).Select(_ => new ENFL.Struct2(_random.NextInt64())).ToList()
        };
        foreach (var count in new[] { 0, 1, 40, 250, 251, 1100 })
            File($"enfl/{count}", List(count));

        // A table that is larger than it has to be stays so
        var large = List(30);
        large.Struct1s = Enumerable.Range(0, 600).Select(_ => new ENFL.Struct1()).ToList();
        File("enfl/large_table", large);

        // Entries out of order, which writing sorts
        var unsorted = List(300);
        unsorted.RebuildHashTable();
        Json("enfl_unsorted.json", new
        {
            Hashes = unsorted.Struct2s.Select(s => s.Unk1).Reverse(), Strings = unsorted.Strings.AsEnumerable().Reverse(),
        });
        unsorted.Struct2s.Reverse();
        unsorted.Strings.Reverse();
        _fixtures.Bytes("enfl_unsorted.bin", unsorted.Write());

        Json("enfl_buckets.json", Enumerable.Range(0, 9000).Where(i => i % 97 == 0 || i is 250 or 251 or 508 or 509 or 1020 or 1021 or 2038 or 2039 or 3066 or 3067)
            .Select(i => new[] { i, ENFL.GetBucketCount(i) }));
    }

    #endregion

    #region Damaged files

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
            foreach (var path in System.IO.Directory.GetFiles(Path.Join(_fixtures.Directory, folder), "*.bin").Order(StringComparer.Ordinal))
            {
                var bytes = System.IO.File.ReadAllBytes(path);
                text.Append($">{folder}/{Path.GetFileNameWithoutExtension(path)}\n");
                for (int i = 0; i < 24; i++)
                {
                    // Most counts and offsets are at the start
                    int position = _random.Next(i % 2 == 0 ? Math.Min(bytes.Length, 0x180) : bytes.Length);
                    byte old = bytes[position];
                    byte value = _random.Next(6) switch
                    {
                        0 => 0,
                        1 => 1,
                        2 => 0xFF,
                        3 => (byte)(old + 4),
                        4 => (byte)(old ^ 1 << _random.Next(8)),
                        _ => (byte)_random.Next(256)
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
        Folder<FLVER0>("flver0");
        Folder<FLVER2>("flver2");
        Folder<TPF>("tpf");
        Folder<MTD>("mtd");
        Folder<MATBIN>("matbin");
        Folder<BTL>("btl");
        Folder<BTAB>("btab");
        Folder<ENFL>("enfl");
        _fixtures.Bytes("damaged.txt", Encoding.ASCII.GetBytes(text.ToString()));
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

    #endregion
}
