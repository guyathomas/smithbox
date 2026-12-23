using System.Numerics;
using System.Text;
using Havok;
using Havok.Files;
using Havok.Formats;
using Havok.Formats.Packfile;
using Havok.Formats.Tagfile;
using Havok.Shared;
using StudioCore.Editors.MapEditor;
using Veldrid.Utilities;

namespace Smithbox.Parity;

/// <summary>
/// What the Collision Editor tells of the bodies of a file, what it does to their meshes, and the files with the shapes
/// it makes for them. crates/sb-collision/tests/shapes.rs does the same with the same random numbers and writes the
/// same lines, in which large lists are hashes.
/// </summary>
public sealed class CollisionShapes : IFixtureGenerator
{
    public string Crate => "sb-collision";

    private Fixtures _fixtures;
    private HavokProfile _profile;
    private IHavokClassSet _set;
    private string _name;

    private bool IsHkp => _name is "des" or "ds1" or "ds2" or "ds2s" or "ds1r";

    private StringBuilder _lines;

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        foreach (var (name, profile) in new[] { ("ds3", HavokProfile.DS3), ("bb", HavokProfile.BB), ("sdt", HavokProfile.SDT), ("er", HavokProfile.ER), ("ac6", HavokProfile.AC6) })
        {
            Start(name, profile);
            var host = Host();
            fixtures.Bytes($"shapes/{name}.hkx", host);
            Run(host);
        }
        foreach (var (name, profile) in new[] { ("des", HavokProfile.DES), ("ds1", HavokProfile.DS1), ("ds2", HavokProfile.DS2), ("ds2s", HavokProfile.DS2S), ("ds1r", HavokProfile.DS1R) })
        {
            Start(name, profile);
            Run(File.ReadAllBytes(Path.Join(fixtures.Directory, "..", "..", "..", "sb-hkgeom", "tests", "fixtures", "mopp_build", $"{name}.hkx")));
        }
    }

    private void Start(string name, HavokProfile profile)
    {
        (_name, _profile, _set, _lines) = (name, profile, HavokFile.ClassSetFor(profile), new StringBuilder());
    }

    #region Numbers

    /// <summary>splitmix64.</summary>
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

    private static string Bits(float value) => $"{BitConverter.SingleToUInt32Bits(value):X8}";

    private static string Bits(Vector3 v) => $"{Bits(v.X)} {Bits(v.Y)} {Bits(v.Z)}";

    /// <summary>The count of numbers and their hash (FNV-1a over 32 bits at a time).</summary>
    private static string Hash(IEnumerable<uint> values)
    {
        var (count, hash) = (0, 0xCBF29CE484222325);
        foreach (var value in values)
        {
            count++;
            hash = (hash ^ value) * 0x100000001B3;
        }
        return $"{count}:{hash:X16}";
    }

    private static string Hash(IEnumerable<int> values) => Hash(values.Select(v => (uint)v));

    private static string Hash(IEnumerable<Vector3> values) =>
        Hash(values.SelectMany(v => new[] { v.X, v.Y, v.Z }).Select(BitConverter.SingleToUInt32Bits));

    private static string Hash(IEnumerable<(int Vertex, float Weight)> values) =>
        Hash(values.SelectMany(v => new[] { (uint)v.Vertex, BitConverter.SingleToUInt32Bits(v.Weight) }));

    private void Line(string text) => _lines.Append(text).Append('\n');

    #endregion

    #region Files

    private dynamic New(string identity) => _set.Instantiate(_set.Registry.GetType(identity)).Object;

    private static dynamic Add(dynamic list)
    {
        dynamic item = Activator.CreateInstance(((object)list).GetType().GetGenericArguments()[0]);
        list.Add(item);
        return item;
    }

    /// <summary>A hilly square of quads, with a material for each triangle.</summary>
    private static (List<Vector3> Vertices, List<int> Indices, List<uint> Materials) Terrain(Rng random, int size)
    {
        var vertices = new List<Vector3>();
        for (var x = 0; x <= size; x++)
            for (var z = 0; z <= size; z++) vertices.Add(new Vector3(x * 1.5f, random.Real(0.5f), z * 1.5f));
        var (indices, materials) = (new List<int>(), new List<uint>());
        for (var x = 0; x < size; x++)
        {
            for (var z = 0; z < size; z++)
            {
                var corner = x * (size + 1) + z;
                indices.AddRange([corner, corner + 1, corner + size + 2, corner, corner + size + 2, corner + size + 1]);
                materials.Add(Material(random));
                materials.Add(Material(random));
            }
        }
        return (vertices, indices, materials);
    }

    private static uint Material(Rng random) => new uint[] { 1, 20, 301, 0 }[random.Below(4)];

    private dynamic MassProperties(float mass)
    {
        var properties = New("hkRefCountedProperties");
        // Neither of the first two has a mass
        Add(properties.m_entries);
        Add(properties.m_entries).m_object = New("hknpSphereShape");
        var entry = Add(properties.m_entries);
        entry.m_key = (ushort)0xF100;
        entry.m_object = New("hknpShapeMassProperties");
        entry.m_object.m_compressedMassProperties.m_mass = mass;
        return properties;
    }

    /// <summary>A system with a body of each kind of shape.</summary>
    private byte[] Host()
    {
        var random = new Rng((ulong)_name.Length + _name[0]);
        var sphere = New("hknpSphereShape");
        sphere.m_convexRadius = 2f;
        sphere.m_userData = 5ul;
        if (_name == "ds3") sphere.m_flags = Havok.hk2014.hknpShape.FlagsEnum.NO_GET_SHAPE_KEYS_ON_SPU;

        var (vertices, indices, materials) = Terrain(random, 4);
        var mesh = CollisionEditorShapes.BuildShape((object)sphere, vertices, indices, materials).Shape as dynamic;
        mesh.m_convexRadius = 0.03f;
        mesh.m_userData = 0x123456789Aul;
        mesh.m_properties = MassProperties(3.5f);

        // A plain mesh has what FromSoftware's has, less its materials
        var plain = New("hknpCompressedMeshShape");
        foreach (var field in ((object)plain).GetType().GetFields()) field.SetValue(plain, field.GetValue(mesh));
        plain.m_userData = 7ul;
        plain.m_properties = null;

        List<Vector3> corners = Enumerable.Range(0, 8).Select(i => new Vector3(i & 1, 2 * (i >> 1 & 1), 3 * (i >> 2))).ToList();
        List<Vector3> cloud = Enumerable.Range(0, 20).Select(_ => random.Point(3)).ToList();
        var box = CollisionEditorShapes.BuildShape((object)sphere, CollisionEditorShapes.ShapeKind.Box, corners, Enumerable.Range(0, 8).ToList(), [], 12).Shape as dynamic;
        var hull = CollisionEditorShapes.BuildShape((object)sphere, CollisionEditorShapes.ShapeKind.ConvexHull, cloud, Enumerable.Range(0, 20).ToList(), [], 6).Shape as dynamic;
        hull.m_userData = 9ul;

        var system = New("hknpPhysicsSystemData");
        var i = 0;
        foreach (dynamic shape in new object[] { mesh, plain, box, hull, sphere, null, mesh, sphere })
        {
            var body = Add(system.m_bodyCinfos);
            body.m_shape = shape;
            body.m_name = i == 4 ? null : i == 5 ? "short" : $"h{100 + i:D6}";
            body.m_position = new Vector4(random.Point(10), 0.5f);
            body.m_orientation = Quaternion.Normalize(new Quaternion(random.Point(1), 1));
            body.m_motionId = (uint)(i % 4 + (i == 3 ? 5000 : 0));
            if (_profile.Sdk != HavokSdk.Hk2014) body.m_motionType = (byte)(i % 3);
            i++;
        }
        if (_profile.Sdk == HavokSdk.Hk2014)
            foreach (var inverseMass in new[] { 0.25f, 0, 0.5f }) Add(system.m_motionCinfos).m_inverseMass = inverseMass;

        var scene = New("hknpPhysicsSceneData");
        scene.m_systemDatas.Add(system);
        var root = New("hkRootLevelContainer");
        var variant = Add(root.m_namedVariants);
        (variant.m_name, variant.m_className, variant.m_variant) = ("Physics", "hknpPhysicsSceneData", scene);
        return _profile.Sdk == HavokSdk.Hk2014
            ? new HavokPackfileSerializer(_set).Write((object)root)
            : new HavokTagfileSerializer(_set, HavokFile.DialectFor(_profile.Sdk)).Write((object)root);
    }

    private static List<IHavokBody> Bodies(HavokDocument document) => CollisionGeometry.Bodies(document.Objects).ToList();

    /// <summary>The file with only one of its bodies.</summary>
    private HavokDocument Single(byte[] host, int body)
    {
        var document = HavokFile.Read(host, _profile);
        dynamic system = document.Objects.FirstOrDefault(o => o.GetType().Name == "hknpPhysicsSystemData");
        if (system != null)
        {
            system.m_bodyCinfos.RemoveRange(0, body);
            system.m_bodyCinfos.RemoveRange(1, system.m_bodyCinfos.Count - 1);
        }
        return document;
    }

    #endregion

    private void Run(byte[] host)
    {
        var random = new Rng((ulong)_name.Length);
        var document = HavokFile.Read(host, _profile);
        var bodies = Bodies(document);
        Line($"document {CollisionEditorShapes.IsTemplate(document)} {CollisionEditorShapes.GetReplaceableBody(document) != null} {CollisionEditorShapes.GetBodyNeedingTemplate(document) != null}");
        foreach (var body in bodies) Describe(body, document);
        if (IsHkp)
        {
            dynamic motion = ((dynamic)bodies[0]).m_motion;
            Type type = ((object)motion.m_type).GetType();
            for (var i = 11; i >= 0; i--)
            {
                motion.m_type = (dynamic)(type.IsEnum ? Enum.ToObject(type, i) : (byte)i);
                Describe(bodies[0], document);
            }
        }

        // Meshes that are changed and built again
        foreach (var body in bodies.Take(6))
        {
            if (CollisionEditorBody.Decode(body) is not { } mesh)
            {
                Line("no mesh");
                continue;
            }
            Edit(random, mesh);
            var (vertices, indices, materials, keys) = mesh.GetBuildInput();
            Line($"input {Hash(vertices)} {Hash(indices)} {Hash(materials)} {Hash(keys)}");
            var moved = CollisionEditorShapes.BuildHkpShape(body.Shape, vertices, indices, keys);
            Put(body, moved);
            if (moved == null || mesh.IsMaterialEdited) Put(body, CollisionEditorShapes.BuildShape(body.Shape, vertices, indices, materials));
            State(CollisionEditorBody.Decode(body));
            mesh.Reset();
            State(mesh);
        }
        Save("edited", document);

        // Convex shapes from points
        document = HavokFile.Read(host, _profile);
        bodies = Bodies(document);
        for (var i = 0; i < 10; i++)
        {
            var kind = i % 2 == 0 ? CollisionEditorShapes.ShapeKind.Box : CollisionEditorShapes.ShapeKind.ConvexHull;
            var body = bodies[i / 2 % bodies.Count];
            if (body.Shape == null) continue;
            var points = Points(random, i);
            var indices = Enumerable.Range(0, 3 * points.Count).Select(_ => random.Below(points.Count)).ToList();
            Put(body, CollisionEditorShapes.BuildShape(body.Shape, kind, points, indices, [], CollisionEditorShapes.GetBodyMass(body, document.Objects)));
            Describe(body, document);
        }
        if (!IsHkp) Save("convex", document);

        // New files on the model of this one. The mesh of the last has more than one chunk
        foreach (var size in new[] { 5, 50 })
        {
            document = Single(host, 0);
            var (vertices, indices, materials) = Terrain(random, size);
            Line($"new {CollisionEditorShapes.IsTemplate(document)} {CollisionEditorShapes.MakeNewCollision(document, "001234", vertices, indices, materials, size == 5 ? "h1234B1" : null)}");
            Describe(Bodies(document)[0], document);
            var mesh = CollisionEditorBody.Decode(Bodies(document)[0]);
            Edit(random, mesh);
            if (size == 5) Save("new", document);
            else Line(FileHash(document));
        }

        // A body whose shape is no mesh
        document = Single(host, 4);
        var target = Bodies(document)[0];
        if (IsHkp)
            CollisionEditorShapes.SetShape(target, document.Objects.First(o => o.GetType().Name == "hkpBoxShape"));
        Line($"other {CollisionEditorShapes.IsTemplate(document)} {CollisionEditorShapes.GetReplaceableBody(document) != null} {CollisionEditorShapes.GetBodyNeedingTemplate(document) != null}");
        Describe(target, document);
        {
            var (vertices, indices, materials) = Terrain(random, 3);
            Line($"new {CollisionEditorShapes.MakeNewCollision(document, "001234", vertices, indices, materials)}");
            Put(target, CollisionEditorShapes.BuildShape(target.Shape, vertices, indices, materials));
            Put(target, CollisionEditorShapes.BuildShapeFromTemplate(Bodies(HavokFile.Read(host, _profile))[0].Shape, vertices, indices, materials));
            Describe(target, document);
        }
        Line(FileHash(document));
        Limits(host);

        _fixtures.Bytes($"shapes/{_name}.txt", Encoding.UTF8.GetBytes(_lines.ToString()));
        Console.WriteLine($"{_name}: {_lines.ToString().Count(c => c == '\n')} lines");
    }

    /// <summary>
    /// A flat mesh with distances that are equal or just at a radius, whose materials have zeroes of either sign, and
    /// which is then moved but not painted.
    /// </summary>
    private void Limits(byte[] host)
    {
        var document = Single(host, 0);
        var body = Bodies(document)[0];
        var (vertices, indices, materials) = (new List<Vector3>(), new List<int>(), new List<uint>());
        for (var i = 0; i < 16; i++)
        {
            foreach (var (x, z) in i % 2 == 0 ? new[] { (0, 0), (0, 1), (1, 1) } : [(0, 0), (1, 1), (1, 0)])
            {
                indices.Add(vertices.Count);
                vertices.Add(new Vector3(i / 2 % 4 + x, i % 2 == 0 ? 0 : -0f, i / 8 + z));
            }
            materials.Add(i % 2 == 0 ? 1u : 20);
        }
        Put(body, CollisionEditorShapes.BuildShape(body.Shape, vertices, indices, materials));

        var mesh = CollisionEditorBody.Decode(body);
        State(mesh);
        var center = mesh.Vertices[mesh.Indices[0]];
        Line($"near {Hash(mesh.GetBrushFalloff(center, 1))} {Hash(mesh.GetLinkedFalloff(center, 1.5f, -1))} {Hash(mesh.GetTrianglesNear(center, 0))}");
        var (a, b, c) = mesh.GetTriangle(0);
        Line($"nearest {mesh.NearestCorner(0, (a + c) / 2)} {mesh.NearestCorner(0, (a + b) / 2)}");
        foreach (var direction in new[] { new Vector3(0, -1, 0), new Vector3(1, -2e-6f, 0) })
        {
            var hit = mesh.RayCast(new Ray(new Vector3(1, 0, 1) - direction, direction), out var triangle, out var distance);
            Line(hit ? $"ray {triangle} {Bits(distance)}" : "ray");
        }

        // So thin that it nearly has no area
        mesh.SetVertex(mesh.Indices[1], a + new Vector3(0, 0, 6e-6f));
        var (moved, corners, colors, keys) = mesh.GetBuildInput();
        Line($"input {Hash(moved)} {Hash(corners)} {Hash(colors)} {Hash(keys)}");
        Put(body, CollisionEditorShapes.BuildHkpShape(body.Shape, moved, corners, keys) ?? CollisionEditorShapes.BuildShape(body.Shape, moved, corners, colors));
        State(CollisionEditorBody.Decode(body));
        Line(FileHash(document));
    }

    private void Save(string suffix, HavokDocument document) => _fixtures.Bytes($"shapes/{_name}_{suffix}.hkx", HavokFile.Write(document));

    private static string FileHash(HavokDocument document) => $"file {Hash(HavokFile.Write(document).Select(b => (uint)b))}";

    private static List<Vector3> Points(Rng random, int i)
    {
        var rotation = Quaternion.Normalize(new Quaternion(random.Point(1), 1));
        return (i / 2) switch
        {
            0 => Enumerable.Range(0, 8).Select(c => Vector3.Transform(new Vector3(c & 1, 2 * (c >> 1 & 1), 3 * (c >> 2)), rotation)).ToList(),
            1 => Enumerable.Range(0, 30).Select(_ => random.Point(5)).ToList(),
            // More points than a hull is made of
            2 => Enumerable.Range(0, 900).Select(_ => Vector3.Normalize(random.Point(1)) * 40).ToList(),
            // No volume
            3 => Enumerable.Range(0, 9).Select(_ => random.Point(5) * new Vector3(1, 0, 1)).ToList(),
            _ => Enumerable.Range(0, 12).Select(_ => random.Point(0.2f)).ToList()
        };
    }

    private void Describe(IHavokBody body, HavokDocument document)
    {
        var replaceable = CollisionEditorShapes.CanReplaceBody(body, out var needsTemplate);
        Line($"body {CollisionEditorShapes.GetBodyName(body) ?? "-"} {CollisionEditorShapes.GetBodyMotion(body) ?? "-"}"
            + $" {CollisionEditorShapes.IsDynamicBody(body, document.Objects)} {Bits(CollisionEditorShapes.GetBodyMass(body, document.Objects))}"
            + $" {CollisionEditorShapes.GetShapeKind(body.Shape)} {CollisionEditorShapes.GetBuildableKinds(body.Shape).Count}"
            + $" {CollisionEditorShapes.IsSupportedShape(body.Shape)} {CollisionEditorShapes.IsDecodableMeshShape(body.Shape)}"
            + $" {(!replaceable ? "None" : needsTemplate ? "FromTemplate" : "FromItsOwn")}");
    }

    private void Put(IHavokBody body, CollisionEditorShapes.BuiltShape built)
    {
        Line(built == null ? "not built" : $"built {Hash(built.StoredKeys)} {CollisionEditorShapes.SetShape(body, built.Shape)}");
    }

    private void State(CollisionEditorBody mesh)
    {
        Line($"mesh {Hash(mesh.Vertices)} {Hash(mesh.OriginalVertices)} {Hash(mesh.Indices)} {Hash(mesh.Materials)} {Hash(mesh.OriginalMaterials)} {Hash(mesh.Keys)}"
            + $" {Hash(mesh.MaterialTriangleCounts.OrderBy(c => c.Key).SelectMany(c => new[] { c.Key, (uint)c.Value }))} {mesh.RepaintedCount} {mesh.IsGeometryEdited} {mesh.IsEdited}"
            + $" {Hash(Enumerable.Range(0, mesh.ChunkCount).Select(mesh.GetOverlayVersion))}");
        Line($"bounds {Bits(mesh.Bounds.Min)} {Bits(mesh.Bounds.Max)}");
    }

    private void Edit(Rng random, CollisionEditorBody mesh)
    {
        State(mesh);
        Line($"placed {Bits(Vector3.Transform(Vector3.One, mesh.BodyTransform))}");
        for (var i = 0; i < 12; i++)
        {
            var origin = random.Point(12);
            var target = mesh.Vertices[random.Below(mesh.Vertices.Length)] + random.Point(0.5f);
            var hit = mesh.RayCast(new Ray(origin, i % 4 == 0 ? new Vector3(0, -1, 0) : Vector3.Normalize(target - origin)), out var triangle, out var distance);
            Line(hit ? $"ray {triangle} {Bits(distance)} {mesh.NearestCorner(triangle, target)}" : "ray");
        }

        for (var i = 0; i < 4; i++)
        {
            var center = mesh.Vertices[random.Below(mesh.Vertices.Length)] + random.Point(0.3f);
            var radius = i == 3 ? 0 : 1 + random.Real(1);
            var falloff = mesh.GetBrushFalloff(center, radius);
            Line($"near {Hash(falloff)} {Hash(mesh.GetLinkedFalloff(center, 0.5f, radius))} {Hash(mesh.GetTrianglesNear(center, radius))}");
            mesh.Move(falloff, random.Point(0.5f));
        }
        Line($"far {mesh.GetBrushFalloff(new Vector3(500), 3).Count} {mesh.GetTrianglesNear(new Vector3(500), 3).Count()}");
        State(mesh);

        mesh.Offset([]);
        mesh.Offset(Enumerable.Range(0, 3).Select(_ => (random.Below(mesh.Vertices.Length), random.Point(0.2f))).ToList());
        // Triangles without an area
        for (var i = 0; i < 2; i++)
        {
            var triangle = random.Below(mesh.TriangleCount);
            mesh.SetVertex(mesh.Indices[3 * triangle + 1], mesh.GetTriangle(triangle).A);
        }

        var changed = Enumerable.Range(0, 10).Count(_ => mesh.SetMaterial(random.Below(mesh.TriangleCount), Material(random)));
        Line($"painted {changed}");
        State(mesh);
    }
}
