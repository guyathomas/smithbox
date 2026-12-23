using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using Havok;
using Havok.Builders;
using Havok.Files;
using Havok.Formats;
using Havok.Formats.Packfile;
using Havok.Formats.Tagfile;

namespace Smithbox.Parity;

/// <summary>
/// MOPP code for triangles, what queries of it find, and collision files of the hkp games before and after their meshes
/// are rebuilt. crates/sb-hkgeom/tests/mopp_build.rs makes the same input with the same random numbers, so only the
/// results are here: hashes of the large ones.
/// </summary>
public sealed class HavokMoppBuild : IFixtureGenerator
{
    public string Crate => "sb-hkgeom";

    private Fixtures _fixtures;
    private HavokProfile _profile;
    private IHavokClassSet _set;

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        WriteCodes();
        WritePrograms();
        foreach (var (name, profile) in new[] { ("des", HavokProfile.DES), ("ds1", HavokProfile.DS1), ("ds2", HavokProfile.DS2), ("ds2s", HavokProfile.DS2S), ("ds1r", HavokProfile.DS1R) })
            WriteFiles(name, profile);
    }

    /// <summary>splitmix64, which the test has as well.</summary>
    private sealed class Rng(ulong state)
    {
        public ulong Next()
        {
            state += 0x9E3779B97F4A7C15;
            var z = state;
            z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9;
            z = (z ^ (z >> 27)) * 0x94D049BB133111EB;
            return z ^ (z >> 31);
        }

        public int Below(int limit) => (int)(Next() % (ulong)limit);

        public float Real(float range) => ((int)(Next() >> 40) - (1 << 23)) / (float)(1 << 23) * range;

        public Vector3 Point(float range)
        {
            var x = Real(range);
            var y = Real(range);
            return new Vector3(x, y, Real(range));
        }
    }

    /// <summary>FNV-1a, 64 bits.</summary>
    private sealed class Hash
    {
        private ulong _value = 0xCBF29CE484222325;

        public Hash Add(ReadOnlySpan<byte> data)
        {
            foreach (var b in data) _value = (_value ^ b) * 0x100000001B3;
            return this;
        }

        public Hash Add(uint value) => Add(BitConverter.GetBytes(value));

        public Hash Add(Vector3 v) => Add(BitConverter.SingleToUInt32Bits(v.X)).Add(BitConverter.SingleToUInt32Bits(v.Y)).Add(BitConverter.SingleToUInt32Bits(v.Z));

        public override string ToString() => $"{_value:X16}";
    }

    #region Code

    private static readonly string[] Kinds = ["soup", "terrain", "wide", "same", "storages", "keys", "flat", "points", "huge", "line", "broken"];

    private static List<MoppCompiler.Triangle> Triangles(string kind, int count)
    {
        var random = new Rng((ulong)(count * 31 + Array.IndexOf(Kinds, kind)));
        var result = new List<MoppCompiler.Triangle>();
        for (var i = 0; i < count; i++)
        {
            var center = random.Point(50);
            Vector3 a = center + random.Point(2), b = center + random.Point(2), c = center + random.Point(2);
            var key = (uint)i;
            switch (kind)
            {
                case "terrain":
                    float x = i % 40, z = i / 40;
                    a = new Vector3(x, a.Y / 8, z);
                    b = new Vector3(x + 1, b.Y / 8, z);
                    c = new Vector3(x, c.Y / 8, z + 1);
                    break;
                case "wide":
                    (a, b, c) = (a * 100, b * 100, c * 100);
                    break;
                case "same":
                    (a, b, c) = (new Vector3(1, 2, 3), new Vector3(2, 2, 3), new Vector3(1, 2, 4));
                    key = (uint)(count - i);
                    break;
                case "storages":
                    key = (uint)random.Below(7) << 20 | (uint)i;
                    break;
                // Some keys twice
                case "keys":
                    key = i % 5 == 4 ? result[i - 3].Key : (uint)random.Next();
                    break;
                case "flat":
                    a.Y = b.Y = c.Y = 1e-3f;
                    break;
                // In few places, so that many are in the same byte even at the finest scale
                case "points":
                    a = b = c = new Vector3(i % 3, i % 2, 0);
                    key = (uint)random.Below(1000);
                    break;
                case "huge":
                    (a, b, c) = (a * 1e30f, b * 1e30f, c * 1e30f);
                    break;
                case "line":
                    a = b = c = new Vector3(0, 0, i * 0.37f);
                    key = (uint)i * 300;
                    break;
                case "broken" when i % 4 == 1:
                    a.X = i % 8 == 1 ? float.PositiveInfinity : float.NaN;
                    c.Y = float.NegativeInfinity;
                    break;
            }
            result.Add(new MoppCompiler.Triangle(a, b, c, key));
        }
        return result;
    }

    private static List<(Vector3, Vector3)> Boxes(List<MoppCompiler.Triangle> triangles)
    {
        var random = new Rng((ulong)triangles.Count);
        var boxes = new List<(Vector3, Vector3)> { (new Vector3(-1e9f), new Vector3(1e9f)), (Vector3.One, Vector3.Zero), (new Vector3(float.NaN), new Vector3(float.NaN)) };
        for (var i = 0; i < 30; i++)
        {
            var center = triangles.Count == 0 ? random.Point(2) : triangles[random.Below(triangles.Count)].A;
            var size = random.Real(i % 3 == 0 ? 0.01f : 5);
            size = MathF.Abs(size);
            boxes.Add((center - new Vector3(size), center + new Vector3(size)));
        }
        return boxes;
    }

    private void WriteCodes()
    {
        int[] counts = [0, 1, 2, 3, 7, 33, 100, 257, 1000];
        var cases = Kinds.SelectMany(kind => counts.Where(count => count > 0 || kind == "soup").Select(count => (kind, count))).ToList();
        // Long enough for every kind of jump
        cases.AddRange([("soup", 5000), ("terrain", 40000), ("storages", 9000), ("keys", 20000)]);

        _fixtures.Json("mopp_build/codes.json", cases.Select(c =>
        {
            var triangles = Triangles(c.kind, c.count);
            var (code, offset) = MoppCompiler.Compile(triangles);
            var found = new Hash();
            var count = 0;
            foreach (var (min, max) in Boxes(triangles))
            {
                var keys = Walk(() => MoppCode.Query(code, offset, min, max));
                found.Add((uint?)keys?.Count ?? uint.MaxValue);
                keys?.ForEach(key => found.Add(key));
                count += keys?.Count ?? 0;
            }
            var all = new Hash();
            var terminals = Walk(() => MoppCode.AllTerminals(code));
            terminals?.ForEach(key => all.Add(key));
            return string.Join(" ", c.kind, c.count,
                string.Join(",", new[] { offset.X, offset.Y, offset.Z, offset.W }.Select(v => float.IsNaN(v) ? "NaN" : $"{BitConverter.SingleToUInt32Bits(v):X8}")),
                code.Length, new Hash().Add(code), count, found, terminals == null ? "error" : all, code.Length <= 48 ? Convert.ToHexString(code) : "-");
        }));
    }

    /// <summary>What a walk through code finds, or null if the code is damaged.</summary>
    private static List<uint> Walk(Func<List<uint>> walk)
    {
        try
        {
            return walk();
        }
        catch (Exception e) when (e is InvalidOperationException or IndexOutOfRangeException)
        {
            return null;
        }
    }

    /// <summary>
    /// Code with the instructions the compiler doesn't write: a whole tree, or a row of instructions whose jumps lead
    /// anywhere. It only jumps ahead, as C# would never end otherwise.
    /// </summary>
    private static byte[] Program(int index)
    {
        var random = new Rng((ulong)index);
        var code = new List<byte>();
        byte Small() => (byte)random.Below(random.Below(3) == 0 ? 256 : 12);
        void Fill(int count)
        {
            for (var i = 0; i < count; i++) code.Add(Small());
        }
        void Jump(int skipped)
        {
            var size = random.Below(5);
            code.Add((byte)(size == 4 ? 0x70 : 5 + size));
            code.AddRange(new byte[size == 4 ? 3 : size]);
            code.Add((byte)(size == 4 ? code.Count + 1 + skipped : skipped));
        }
        void Instruction()
        {
            switch (random.Below(5))
            {
                case 0:
                    code.Add((byte)(1 + random.Below(4)));
                    Fill(3);
                    break;
                case 1:
                    var size = random.Below(3);
                    code.Add((byte)(9 + size));
                    Fill(1 << size);
                    break;
                case 2:
                    code.AddRange([(byte)(0x26 + random.Below(3)), (byte)random.Below(4), Small()]);
                    break;
                case 3:
                    code.Add((byte)(0x4F + random.Below(4)));
                    Fill(3);
                    break;
                case 4:
                    code.Add((byte)(0x30 + random.Below(32)));
                    break;
            }
        }
        // Gives the place of the jump to the right side, which follows
        int Split()
        {
            var kind = random.Below(3);
            code.Add((byte)(kind == 0 ? 0x10 + random.Below(13) : kind == 1 ? 0x20 + random.Below(3) : 0x23 + random.Below(3)));
            Fill(kind == 1 ? 1 : 2);
            if (kind == 2) code.AddRange(new byte[3]);
            code.Add(0);
            return code.Count - 1;
        }
        void Node(int depth)
        {
            for (var i = random.Below(3); i > 0; i--)
            {
                if (random.Below(4) > 0)
                {
                    Instruction();
                    continue;
                }
                var skipped = random.Below(6);
                Jump(skipped);
                Fill(skipped);
            }
            if (depth == 0 || random.Below(5) == 0)
            {
                code.Add((byte)(0x30 + random.Below(35)));
                Fill(3);
                return;
            }
            var jump = Split();
            Node(depth - 1);
            code[jump] = (byte)(code.Count - jump - 1);
            Node(depth - 1);
        }

        if (index % 3 != 0)
        {
            Node(1 + index % 4);
            return code.ToArray();
        }
        while (code.Count < 60)
        {
            var kind = random.Below(4);
            if (kind == 0) Jump(random.Below(9));
            else if (kind == 1) code[Split()] = (byte)random.Below(20);
            else Instruction();
        }
        return code.ToArray();
    }

    /// <summary>Splits whose right side is another split, a number of times.</summary>
    private static byte[] Nested(int depth) =>
        Enumerable.Repeat(new byte[] { 0x20, 0, 1, 0x31 }, depth).SelectMany(x => x).Append((byte)0x30).ToArray();

    private void WritePrograms()
    {
        var results = new List<string>();
        void Add(byte[] code)
        {
            var hash = new Hash();
            string Run(Func<List<uint>> walk)
            {
                var keys = Walk(walk);
                keys?.ForEach(key => hash.Add(key));
                return keys == null ? "error" : $"{keys.Count}";
            }
            var offset = new Vector4(-1, 0, 1, 1 << 16);
            var counts = new[]
            {
                Run(() => MoppCode.AllTerminals(code)),
                Run(() => MoppCode.Query(code, offset, new Vector3(-1, 0, 1), new Vector3(3, 2, 5))),
                Run(() => MoppCode.Query(code, offset, new Vector3(4, 9, 3), new Vector3(4, 9, 3))),
            };
            results.Add($"{string.Join(" ", counts)} {hash}");
        }
        for (var i = 0; i < 300; i++) Add(Program(i));
        Add([]);
        Add(Nested(4096));
        Add(Nested(4097));
        _fixtures.Json("mopp_build/programs.json", results);
    }

    #endregion

    #region Files

    private dynamic New(string identity)
    {
        var type = _set.Registry.GetType(identity) ?? _set.Registry.GetType(identity.Replace("::", "")) ??
            throw new InvalidDataException($"{_profile.Game} has no {identity}.");
        dynamic result = _set.Instantiate(type).Object;
        FillUnserialized(result);
        return result;
    }

    private dynamic Add(dynamic list)
    {
        dynamic item = Activator.CreateInstance(((object)list).GetType().GetGenericArguments()[0]);
        FillUnserialized(item);
        list.Add(item);
        return item;
    }

    private static T Kept<T>(string table) =>
        (T)typeof(HavokPackfileSerializer).GetField(table, BindingFlags.NonPublic | BindingFlags.Static).GetValue(null);

    /// <summary>
    /// Gives an object bytes for its members that aren't serialized, as if it was read with them, which shows whether they
    /// move to its copies. Records in it have none, unless they get their own.
    /// </summary>
    private void FillUnserialized(object target)
    {
        var bytes = Kept<ConditionalWeakTable<object, Dictionary<string, byte[]>>>("UnserializedRead").GetOrCreateValue(target);
        foreach (var field in _set.Registry.GetType(target.GetType()).Fields.Where(f => f.NonSerializable && f.Type.Size > 0))
            bytes[field.Name] = Enumerable.Range(1, field.Type.Size).Select(i => (byte)i).ToArray();
    }

    /// <summary>A capacity word such as Havok 5.5 has in some arrays.</summary>
    private static void FlagArray(object list) => Kept<ConditionalWeakTable<object, StrongBox<uint>>>("ArrayFlagsRead")
        .AddOrUpdate(list, new StrongBox<uint>((uint)((System.Collections.IList)list).Count | 0xC0000000));

    /// <summary>The file whose container is used: its layout for the older packfiles, its types for tagfiles.</summary>
    private byte[] _source;

    private byte[] Write(params object[] variants)
    {
        var document = _source == null ? null : HavokFile.Read(_source, _profile);
        dynamic root = document?.Root ?? _set.Instantiate(_set.Registry.GetType("hkRootLevelContainer")).Object;
        root.m_namedVariants.Clear();
        foreach (dynamic variant in variants)
        {
            dynamic entry = Activator.CreateInstance(((object)root.m_namedVariants).GetType().GetGenericArguments()[0]);
            root.m_namedVariants.Add(entry);
            entry.m_name = "v";
            entry.m_className = ((object)variant).GetType().Name;
            if (_profile.Sdk == HavokSdk.Hk5x) entry.m_variant.m_object = variant;
            else entry.m_variant = variant;
        }
        if (document != null) return HavokFile.Write(document);
        return _profile.Sdk == HavokSdk.Hk2014
            ? new HavokPackfileSerializer(_set).Write((object)root)
            : new HavokTagfileSerializer(_set, HavokFile.DialectFor(_profile.Sdk)).Write((object)root);
    }

    /// <summary>C# can't write these types to a DS1R file made from nothing, as it has no hash for them.</summary>
    private bool HasAllTypes => _profile.Sdk != HavokSdk.Hk2015 || _source != null;

    private dynamic Tree(dynamic child)
    {
        var tree = New("hkpMoppBvTreeShape");
        FillUnserialized((object)tree.m_child);
        tree.m_child.m_childShape = child;
        tree.m_userData = 77;
        var code = New("hkpMoppCode");
        tree.m_code = code;
        code.m_info.m_offset = new Vector4(1, 2, 3, 4);
        code.m_data.AddRange(new byte[] { 0x26, 0xFF, 0 });
        FlagArray(code.m_data);
        return tree;
    }

    /// <param name="materials">For each storage. FromSoftware's meshes have a parameter for each but the last.</param>
    private dynamic Mesh(Rng random, bool plain, params uint[] materials)
    {
        var mesh = New(plain ? "hkpStorageExtendedMeshShape" : "CustomParamStorageExtendedMeshShape");
        mesh.m_numBitsForSubpartIndex = 12;
        mesh.m_triangleRadius = 0.05f;
        mesh.m_cachedNumChildShapes = plain ? int.MinValue : 57;
        mesh.m_aabbCenter = new Vector4(9);
        mesh.m_weldingInfo.AddRange(new ushort[] { 1, 2, 3 });
        FillUnserialized((object)mesh.m_embeddedTrianglesSubpart);
        for (var s = 0; s < materials.Length; s++)
        {
            var storage = New("hkpStorageExtendedMeshShape::MeshSubpartStorage");
            mesh.m_meshstorage.Add(storage);
            var count = 6 + random.Below(5);
            for (var i = 0; i < count; i++) storage.m_vertices.Add(new Vector4(random.Point(10), i));
            for (var i = 0; i < 4 * (5 + s) + s; i++)
            {
                // One past the end now and then, which leaves the triangle out
                var index = random.Below(i % 4 == 3 || random.Below(9) == 0 ? count + 1 : count);
                if (s % 3 == 2) storage.m_indices32.Add((uint)index);
                else if (s % 3 == 1 && _profile.Sdk != HavokSdk.Hk5x) storage.m_indices8.Add((byte)index);
                else storage.m_indices16.Add((ushort)index);
            }
            FlagArray(storage.m_vertices);
            FlagArray(storage.m_indices16);

            var subpart = Add(mesh.m_trianglesSubparts);
            subpart.m_numVertices = count;
            subpart.m_numTriangleShapes = 5 + s;
            subpart.m_vertexStriding = (dynamic)Convert.ChangeType(16, ((object)subpart.m_vertexStriding).GetType());
            subpart.m_extrusion = new Vector4(s);

            if (plain)
            {
                if (materials[s] == 0 || !HasAllTypes) continue;
                var material = Add(storage.m_materials);
                material.m_filterInfo = materials[s];
                if (_profile.Sdk != HavokSdk.Hk5x) material.m_userData = 5ul + (ulong)s;
                storage.m_materialIndices.AddRange(new byte[5 + s]);
            }
            else if (s < materials.Length - 1)
            {
                var parameter = New("CustomMeshParameter");
                mesh.m_materialArray.Add(parameter);
                parameter.m_version = 3u + (uint)s;
                parameter.m_vertexDataStride = s % 2;
                parameter.m_vertexDataBuffer.AddRange(new byte[s % 2 * count]);
                // As DS2S has them, and as the others do. A material's bytes don't count if there is a name
                if ((s + materials.Length) % 2 == 1) parameter.m_primitiveDataBuffer.AddRange(new byte[] { (byte)(materials[s] >> 8), (byte)materials[s], 0, 0x0B });
                else parameter.m_materialNameData = materials[s];
                if (s == 0 && materials.Length % 2 == 0) parameter.m_primitiveDataBuffer.AddRange(new byte[] { 9, 9, 0, 0x0B });
            }
        }
        FlagArray(mesh.m_trianglesSubparts);
        FlagArray(mesh.m_meshstorage);
        return mesh;
    }

    /// <summary>A body with a mesh, and shapes by themselves: supported ones first, then those that aren't.</summary>
    private byte[] Host(Rng random)
    {
        var body = New("hkpRigidBody");
        body.m_name = "h0001B1";
        body.m_collidable.m_shape = Tree(Mesh(random, plain: false, 1, 20, 301, 9));
        var shapes = new List<object> { body, Tree(Mesh(random, plain: true, 4, 0, 7)), Tree(Mesh(random, plain: true, 0, 7, 7)) };

        // Meshes some operations fail with
        var missing = Mesh(random, plain: false, 1, 20, 20, 5, 5);
        missing.m_meshstorage[1] = null;
        shapes.Add(Tree(missing));
        var negative = Mesh(random, plain: false, 1);
        negative.m_meshstorage[0].m_indices16.Clear();
        negative.m_meshstorage[0].m_indices32.AddRange(new[] { 0u, 1u, uint.MaxValue, 0u });
        negative.m_materialArray.Add(null);
        shapes.Add(Tree(negative));
        var uncoded = Tree(Mesh(random, plain: true, 1));
        uncoded.m_code = null;
        uncoded.m_child.m_childShape.m_trianglesSubparts.Clear();
        shapes.Add(uncoded);
        var hollow = Mesh(random, plain: false);
        hollow.m_meshstorage.Add(New("hkpStorageExtendedMeshShape::MeshSubpartStorage"));
        shapes.Add(Tree(hollow));
        var gone = Mesh(random, plain: true, 0);
        gone.m_meshstorage.Add(null);
        shapes.Add(Tree(gone));

        if (HasAllTypes)
        {
            var twice = Mesh(random, plain: true, 1);
            Add(twice.m_meshstorage[0].m_materials);
            shapes.Add(Tree(twice));
            var mixed = Mesh(random, plain: false, 1);
            mixed.m_shapestorage.Add(New("hkpStorageExtendedMeshShape::ShapeSubpartStorage"));
            shapes.Add(Tree(mixed));
        }
        shapes.Add(Tree(New("hkpStorageExtendedMeshShape")));
        shapes.Add(Tree(New("hkpBoxShape")));
        shapes.Add(Tree(null));
        return Write([.. shapes]);
    }

    private static List<object> Trees(HavokDocument document) =>
        document.Objects.Where(o => o.GetType().Name == "hkpMoppBvTreeShape").ToList();

    private static object Body(HavokDocument document) => document.Objects.Single(o => o.GetType().Name == "hkpRigidBody");

    private sealed record NewMesh(List<Vector3> Vertices, List<int> Indices, List<uint> Materials);

    /// <summary>The input of a new mesh.</summary>
    private static NewMesh Input(string kind)
    {
        var random = new Rng(99);
        var (vertices, indices, materials) = (new List<Vector3>(), new List<int>(), new List<uint>());
        void Soup(int count, int triangles, Func<int, uint> material)
        {
            for (var i = 0; i < count; i++) vertices.Add(random.Point(30));
            for (var i = 0; i < triangles; i++)
            {
                for (var j = 0; j < 3; j++) indices.Add(random.Below(count));
                materials.Add(material(i));
            }
        }
        switch (kind)
        {
            // Materials the models have and one they don't. Some triangles have a corner twice, so no area
            case "small":
                uint[] known = [1, 20, 7, 0, 70001];
                Soup(9, 40, i => known[i % 5]);
                break;
            case "few materials":
                Soup(30, 12, _ => 301);
                materials.RemoveRange(1, 11);
                materials.Add(20);
                break;
            case "no materials":
                Soup(30, 12, _ => 0);
                materials.Clear();
                break;
            case "many materials":
                Soup(200, 300, i => (uint)i % 60);
                break;
            case "too many materials":
                Soup(200, 5000, i => (uint)i);
                break;
            case "empty":
                break;
            case "no area":
                vertices.AddRange([Vector3.Zero, Vector3.UnitX, Vector3.UnitX * 2]);
                indices.AddRange([0, 1, 2, 1, 1, 0]);
                materials.AddRange([1, 1]);
                break;
            // On both sides of the smallest area
            case "small area":
                for (var i = 0; i < 8; i++)
                {
                    var size = 0.0009f + i * 0.00003f;
                    vertices.AddRange([Vector3.Zero, Vector3.UnitX * size, Vector3.UnitZ * size]);
                    indices.AddRange([i * 3, i * 3 + 1, i * 3 + 2]);
                }
                break;
            case "missing vertex":
                Soup(5, 3, _ => 1);
                indices.AddRange([0, 1, 5]);
                break;
            case "negative vertex":
                Soup(5, 3, _ => 1);
                indices.AddRange([0, 1, -1]);
                break;
            // More vertices than a storage holds
            case "large":
                for (var i = 0; i < 270 * 270; i++) vertices.Add(new Vector3(i % 270, random.Real(1), i / 270));
                for (var i = 0; i < 269 * 269; i++)
                {
                    var corner = i / 269 * 270 + i % 269;
                    indices.AddRange([corner, corner + 1, corner + 270]);
                    materials.Add(i % 1000 == 0 ? 2u : 1u);
                }
                break;
        }
        return new NewMesh(vertices, indices, materials);
    }

    private void WriteFiles(string name, HavokProfile profile)
    {
        _profile = profile;
        _set = HavokFile.ClassSetFor(profile);
        _source = profile.Sdk switch
        {
            HavokSdk.Hk5x or HavokSdk.Hk2010 or HavokSdk.Hk2012 =>
                File.ReadAllBytes(Path.Join(_fixtures.Directory, "..", "..", "..", "sb-havok", "tests", "fixtures", "packfile", $"{name}.hkx")),
            _ => null
        };
        if (!HasAllTypes) _source = Host(new Rng(5));
        var host = Host(new Rng(5));
        _fixtures.Bytes($"mopp_build/{name}.hkx", host);

        var document = HavokFile.Read(host, profile);
        var trees = Trees(document);
        var meshes = trees.Select(tree =>
        {
            if (!HkpMeshShapeRebuild.IsSupported(tree)) return HkpMeshShapeRebuild.Read(tree) == null ? "unsupported" : throw new InvalidDataException();
            try
            {
                var mesh = HkpMeshShapeRebuild.Read(tree);
                var hash = new Hash();
                for (var s = 0; s < mesh.StorageVertices.Count; s++)
                {
                    foreach (var v in mesh.StorageVertices[s]) hash.Add(v);
                    foreach (var (a, b, c) in mesh.StorageTriangles[s]) hash.Add((uint)a).Add((uint)b).Add((uint)c);
                }
                return $"shift {mesh.KeyShift}, vertices {string.Join(" ", mesh.StorageVertices.Select(v => v.Length))}, " +
                    $"triangles {string.Join(" ", mesh.StorageTriangles.Select(t => t.Count))}, materials {string.Join(" ", mesh.StorageMaterials)}, {hash}";
            }
            catch (Exception e) when (e is ArgumentNullException)
            {
                return "error";
            }
        }).ToList();
        Console.WriteLine($"{name}: {host.Length} bytes, {string.Join("; ", meshes)}");

        var edits = new SortedDictionary<string, string>(StringComparer.Ordinal);
        // Puts the shape an edit makes on the body, and writes the file without the other shapes
        void Edit(string edit, int tree, Func<object, object> build, bool keep = false, bool otherFile = false)
        {
            var edited = HavokFile.Read(host, profile);
            object shape;
            try
            {
                shape = build(Trees(otherFile ? HavokFile.Read(host, profile) : edited)[tree]);
            }
            catch (Exception e) when (e is ArgumentException or NullReferenceException or IndexOutOfRangeException or MissingFieldException)
            {
                edits.Add($"{edit}, {tree}", "error");
                return;
            }
            if (shape == null)
            {
                edits.Add($"{edit}, {tree}", "none");
                return;
            }
            var body = Body(edited);
            if (HkpMeshShapeRebuild.GetBodyName(body) != "h0001B1" || !HkpMeshShapeRebuild.SetBodyName(body, "h9999B1") || !HkpMeshShapeRebuild.SetBodyShape(body, shape))
                throw new InvalidDataException("The body can't be edited.");
            dynamic root = edited.Root;
            root.m_namedVariants.RemoveRange(1, root.m_namedVariants.Count - 1);
            var data = HavokFile.Write(edited);
            edits.Add($"{edit}, {tree}", $"{data.Length} {new Hash().Add(data)}");
            if (keep) _fixtures.Bytes($"mopp_build/{name}_{edit}{tree}.hkx", data);
        }

        List<Vector3[]> Moved(object tree) =>
            HkpMeshShapeRebuild.Read(tree)?.StorageVertices.Select(s => s.Select(v => v * 0.75f + new Vector3(1, -2, 3.5f)).ToArray()).ToList() ?? [];

        // Numbers of bits that make no sense
        foreach (var bits in name == "ds1" ? new[] { -5, 0, 1, 2, 20, 30, 31, 32, 45 } : [])
        {
            object WithBits(object tree)
            {
                ((dynamic)tree).m_child.m_childShape.m_numBitsForSubpartIndex = bits;
                return tree;
            }
            Edit($"{bits} bits moved", 0, tree => HkpMeshShapeRebuild.Rebuild(WithBits(tree), Moved(tree)));
            Edit($"{bits} bits few materials", 0, tree => { var (vertices, indices, materials) = Input("few materials"); return HkpMeshShapeRebuild.BuildNew(WithBits(tree), vertices, indices, materials, out _); });
        }
        for (var t = 0; t < trees.Count; t++)
        {
            Edit("moved", t, tree => HkpMeshShapeRebuild.Rebuild(tree, Moved(tree)), keep: t == 0 && name != "ds2");
            Edit("flat", t, tree => HkpMeshShapeRebuild.Rebuild(tree, Moved(tree).Select(s => s.Select(v => v with { Y = -0f }).ToArray()).ToList(), new HashSet<uint> { 0, 2, 1 << 20, 3 << 20 }));
            Edit("skipped", t, tree => HkpMeshShapeRebuild.Rebuild(tree, Moved(tree), new HashSet<uint>(Enumerable.Range(0, 40).Select(i => (uint)(i / 10 << 20 | i % 10)))));
            // The others need no more than to be refused
            if (meshes[t] == "unsupported") continue;
            Edit("fewer storages", t, tree => HkpMeshShapeRebuild.Rebuild(tree, Moved(tree).Skip(1).ToList()));
            Edit("fewer vertices", t, tree => HkpMeshShapeRebuild.Rebuild(tree, Moved(tree).Select((s, i) => i == 0 ? s.Skip(1).ToArray() : s).ToList()));

            foreach (var kind in new[] { "small", "few materials", "no materials", "many materials", "too many materials", "empty", "no area", "small area", "missing vertex", "negative vertex", "large" })
            {
                // Large enough to do once
                if (kind == "large" && (name != "ds2s" || t != 0)) continue;
                object Build(object tree)
                {
                    var (vertices, indices, materials) = Input(kind);
                    var shape = HkpMeshShapeRebuild.BuildNew(tree, vertices, indices, materials, out var keys);
                    if (shape != null)
                    {
                        var hash = new Hash();
                        foreach (var key in keys) hash.Add(key);
                        edits.Add($"keys of {kind}, {t}", $"{keys.Count(key => key != uint.MaxValue)} {hash}");
                        if (((dynamic)shape).m_child.m_childShape.GetType().Name == "hkpStorageExtendedMeshShape")
                        {
                            var storages = ((IEnumerable<dynamic>)((dynamic)shape).m_child.m_childShape.m_meshstorage).Take(5);
                            edits.Add($"materials of {kind}, {t}", string.Join(" ", storages.Select(s => $"{s.m_materials[0].m_filterInfo}x{s.m_materialIndices.Count}")));
                        }
                    }
                    return shape;
                }
                Edit(kind, t, Build, keep: kind == "small" && t < 2 && name == "ds2s");
            }
            Edit("other file", t, tree => { var (vertices, indices, materials) = Input("small"); return HkpMeshShapeRebuild.BuildNew(tree, vertices, indices, materials, out _); }, otherFile: true);
        }
        _fixtures.Json($"mopp_build/{name}.json", new { Meshes = meshes, Edits = edits });
    }

    #endregion
}
