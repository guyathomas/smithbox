using System.Buffers.Binary;
using System.Numerics;
using Havok;
using Havok.Files;
using Havok.Formats;
using Havok.Formats.Packfile;
using Havok.Formats.Tagfile;
using Havok.Reflection;
using Havok.Shared;

namespace Smithbox.Parity;

/// <summary>
/// Collision files with every kind of shape, and what CollisionGeometry makes of them; and navmesh files before and after
/// edits through the views of NavMeshEdit.cs. The numbers in them are random, some of them out of range, so that the
/// error paths are compared too. crates/sb-hkgeom/tests/geometry_read.rs reads the files.
/// </summary>
public sealed class HavokGeometryRead : IFixtureGenerator
{
    public string Crate => "sb-hkgeom";

    private Fixtures _fixtures;
    private Random _random;
    private HavokProfile _profile;
    private IHavokClassSet _set;

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        WriteHulls();
        fixtures.Json("shape_keys.json", new[] { 0, 1, 8, 17, 20, 31, 32, 33, 40, -3 }.SelectMany(bits =>
            new[] { (0, 0, 0), (3, 17, 1), (300, 255, 1), (70000, 100, 0) }.Select(k =>
                new { Bits = bits, Section = k.Item1, Primitive = k.Item2, Half = k.Item3, Key = CollisionGeometry.ShapeKey(bits, k.Item1, k.Item2, k.Item3) })));

        WriteClasses();

        foreach (var (name, profile) in new[] { ("ds3", HavokProfile.DS3), ("sdt", HavokProfile.SDT), ("er", HavokProfile.ER), ("ac6", HavokProfile.AC6) })
        {
            Start(name, profile);
            for (var i = 0; i < 3; i++) WriteCollision($"collision/{name}_{i}", KnpRoot(i));
            WriteNavigation(name);
            if (name is "ds3" or "er") WriteCollision($"collision/{name}_special", SpecialKnpRoot());
        }

        foreach (var (name, profile) in new[] { ("des", HavokProfile.DES), ("ds1", HavokProfile.DS1), ("ds2", HavokProfile.DS2), ("ds2s", HavokProfile.DS2S), ("ds1r", HavokProfile.DS1R) })
        {
            Start(name, profile);
            WriteCollision($"collision/{name}_map", MapRoot());
            WriteCollision($"collision/{name}_object", ObjectRoot(round: false));
            if (name is "des" or "ds2" or "ds2s") WriteCollision($"collision/{name}_round", ObjectRoot(round: true));
            if (name == "ds2s") WriteCollision($"collision/{name}_special", SpecialHkpRoot());
        }
    }

    /// <summary>
    /// For each game: the classes that CollisionGeometry has triangles for, whether a face tree at the root counts, and
    /// whether query mediators do.
    /// </summary>
    private void WriteClasses()
    {
        HavokProfile[] profiles = [HavokProfile.DES, HavokProfile.DES_51, HavokProfile.DS1, HavokProfile.DS1R, HavokProfile.DS2, HavokProfile.DS2S, HavokProfile.BB,
            HavokProfile.DS3, HavokProfile.SDT, HavokProfile.ER, HavokProfile.NR, HavokProfile.DB_NT, HavokProfile.DB, HavokProfile.AC6];
        _fixtures.Json("classes.json", profiles.Select(profile =>
        {
            Start("", profile);
            var classes = _set.Registry.Types.Where(t => t is { Type.IsAbstract: false, Kind: HavokType.TypeKind.Record });
            var shapes = classes.Where(t => CollisionGeometry.AppendTriangles(t.Instantiate(), Matrix4x4.Identity, new List<Vector3>()));
            return new
            {
                Shapes = shapes.Select(t => t.Identity).Order(StringComparer.Ordinal),
                LooseTree = Has("hkcdStaticAabbTree") && (object)Root(New("hkcdStaticAabbTree")) is IHavokRootContainerEdit { LooseFaceTrees.Count: 1 },
                Mediator = Has("hkaiStaticTreeNavMeshQueryMediator") && (object)New("hkaiStaticTreeNavMeshQueryMediator") is IHavokNavMeshQueryMediator,
            };
        }));
    }

    private void Start(string name, HavokProfile profile)
    {
        _random = new Random(name.Aggregate(7, (hash, c) => hash * 31 + c));
        _profile = profile;
        _set = HavokFile.ClassSetFor(profile);
    }

    #region Objects

    private dynamic New(string identity)
    {
        var type = _set.Registry.GetType(identity) ?? throw new InvalidDataException($"{_profile.Game} has no {identity}.");
        return _set.Instantiate(type).Object;
    }

    private bool Has(string identity) => _set.Registry.GetType(identity) is { Type: not null };

    /// <summary>Adds a new element of the list's class.</summary>
    private static dynamic Add(dynamic list)
    {
        dynamic item = Activator.CreateInstance(((object)list).GetType().GetGenericArguments()[0]);
        list.Add(item);
        return item;
    }

    private dynamic Root(params object[] variants)
    {
        var root = New("hkRootLevelContainer");
        foreach (dynamic variant in variants)
        {
            var entry = Add(root.m_namedVariants);
            entry.m_name = "variant " + root.m_namedVariants.Count;
            entry.m_className = ((object)variant)?.GetType().Name;
            if (_profile.Sdk == HavokSdk.Hk5x) entry.m_variant.m_object = variant;
            else entry.m_variant = variant;
        }
        return root;
    }

    private byte[] Write(object root)
    {
        if (_profile.DefaultContainer == HavokContainer.Tagfile)
            return new HavokTagfileSerializer(_set, HavokFile.DialectFor(_profile.Sdk)).Write(root);
        if (_profile.Sdk == HavokSdk.Hk2014)
            return new HavokPackfileSerializer(_set).Write(root);

        // The older packfiles are only written in the layout of one that was read: sb-havok's fixtures are
        var template = Path.Join(_fixtures.Directory, "..", "..", "..", "sb-havok", "tests", "fixtures", "packfile", $"{_profile.Game.ToLowerInvariant()}.hkx");
        var serializer = new HavokPackfileSerializer(_set);
        dynamic read = serializer.Read(File.ReadAllBytes(template));
        read.m_namedVariants.Clear();
        foreach (var entry in ((dynamic)root).m_namedVariants) read.m_namedVariants.Add(entry);
        return serializer.Write((object)read);
    }

    private float Real(float range = 20) => (float)(_random.NextDouble() * 2 - 1) * range;

    private Vector4 Point(float range = 20) => new(Real(range), Real(range), Real(range), Real());

    private Quaternion Rotation() => Quaternion.Normalize(new Quaternion(Real(), Real(), Real(), Real()));

    /// <summary>With numbers in the fourth column, as files have.</summary>
    private Matrix4x4 Transform(bool clean = false)
    {
        var m = Matrix4x4.CreateFromQuaternion(Rotation());
        m.Translation = new Vector3(Real(), Real(), Real());
        if (!clean) (m.M14, m.M24, m.M34, m.M44) = (Real(), 0, Real(), _random.Next(2));
        return m;
    }

    #endregion

    #region hknp

    private dynamic KnpRoot(int variant)
    {
        var systems = Enumerable.Range(0, 2).Select(_ => KnpSystem(variant)).ToList();
        if (variant == 2) return Root(systems[0], null, systems[1]);

        var scene = New("hknpPhysicsSceneData");
        scene.m_systemDatas.Add((dynamic)systems[0]);
        scene.m_systemDatas.Add(null);
        scene.m_systemDatas.Add((dynamic)systems[1]);
        // Only the first scene counts, whether its systems are those of the root or not
        var second = New("hknpPhysicsSceneData");
        second.m_systemDatas.Add((dynamic)KnpSystem(0));
        return variant == 0 ? Root(scene) : Root(scene, second);
    }

    private dynamic KnpSystem(int variant)
    {
        var system = New("hknpPhysicsSystemData");
        var shapes = new List<object> { null };
        for (var i = 0; i < 2; i++) shapes.Add(CompressedMesh(variant));
        shapes.Add(ExternMesh(true));
        shapes.Add(ExternMesh(false));
        shapes.Add(Polygons(0));
        shapes.Add(Polygons(variant));
        if (Has("hknpHeightFieldShape")) shapes.Add(null);
        if (Has("hknpCompoundShape"))
        {
            var inner = Compound(shapes.Where(s => s != null).Take(3).Append(null));
            shapes.Add(inner);
            shapes.Add(Compound([inner, shapes[^2], null, inner]));
        }

        foreach (dynamic shape in shapes)
        {
            var body = Add(system.m_bodyCinfos);
            body.m_shape = shape;
            body.m_position = Point();
            body.m_orientation = _random.Next(4) == 0 ? default : Rotation();
            body.m_name = _random.Next(4) == 0 ? null : $"body {system.m_bodyCinfos.Count}";
        }
        return system;
    }

    private dynamic Compound(IEnumerable<object> shapes)
    {
        var compound = New("hknpCompoundShape");
        foreach (dynamic shape in shapes) Place(compound.m_instances.m_elements, shape, clean: true);
        return compound;
    }

    private void Place(dynamic list, dynamic shape, bool clean)
    {
        var instance = Add(list);
        instance.m_shape = shape;
        instance.m_transform = Transform(clean);
        instance.m_scale = _random.Next(2) == 0 ? new Vector4(0, -0f, 0, Real()) : Point(3);
    }

    private dynamic CompressedMesh(int variant)
    {
        var shape = New("hknpCompressedMeshShape");
        if (_profile.Sdk >= HavokSdk.Hk2018)
        {
            Place(shape.m_externShapes, Polygons(0), clean: false);
            Place(shape.m_externShapes, Polygons(0), clean: false);
            shape.m_externShapes[1].m_isEmpty = 1;
            Place(shape.m_externShapes, null, clean: false);
        }
        if (_random.Next(5) == 0) return shape;

        var data = New("hknpCompressedMeshShapeData");
        shape.m_data = data;
        var tree = data.m_meshTree;
        tree.m_bitsPerKey = 10 + _random.Next(12);
        tree.m_domain.m_min = new Vector4(-Math.Abs(Real()), -Math.Abs(Real()), -Math.Abs(Real()), 0);
        tree.m_domain.m_max = new Vector4(Math.Abs(Real()), Math.Abs(Real()), Math.Abs(Real()), 0);
        for (var i = 0; i < 40; i++) tree.m_packedVertices.Add((uint)_random.NextInt64(1L << 32));
        for (var i = 0; i < 30; i++) tree.m_sharedVertices.Add((ulong)_random.NextInt64(long.MinValue, long.MaxValue));
        for (var i = 0; i < 40; i++) tree.m_sharedVerticesIndex.Add((ushort)_random.Next(31));
        // Descriptors of convex pieces: a count in the high byte, then the first entry
        for (var i = 0; i < 40; i += 5)
        {
            tree.m_sharedVerticesIndex[i] = (ushort)(_random.Next(12) << 8 | _random.Next(256));
            tree.m_sharedVerticesIndex[i + 1] = (ushort)_random.Next(28);
        }

        for (var s = 0; s < 3; s++)
        {
            var section = Add(tree.m_sections);
            for (var i = 0; i < 6; i++) section.m_codecParms[i] = i < 3 ? Real() : Real(0.01f);
            int first = tree.m_primitives.Count, count = 6 + _random.Next(6), packed = _random.Next(14), firstPacked = _random.Next(30);
            // Past the end, or so far that the index is negative, which fails
            if (variant == 1 && _random.Next(6) == 0) firstPacked = int.MinValue + 5;
            if (variant == 1 && _random.Next(6) == 0) first += 9;
            FillSection(section, firstPacked, packed, _random.Next(20), first, count);

            for (var p = 0; p < count; p++)
            {
                byte[] indices = [(byte)_random.Next(24), (byte)_random.Next(24), (byte)_random.Next(24), (byte)_random.Next(24)];
                switch (_random.Next(5))
                {
                    case 0: indices[3] = indices[2]; break;
                    case 1: indices[3] = indices[2] = indices[1]; indices[0] = (byte)(_random.Next(5) * 5); break;
                    case 2 when _random.Next(3) == 0: indices = [0xDE, 0xAD, 0xDE, 0xAD]; break;
                }
                indices.CopyTo(Add(tree.m_primitives).m_indices, 0);
            }
        }
        return shape;
    }

    private void FillSection(dynamic section, int firstPacked, int packed, int firstShared, int first, int count)
    {
        if (_profile.Sdk >= HavokSdk.Hk2018)
        {
            section.m_firstPackedVertexIndex = (uint)firstPacked;
            section.m_numPackedVertices = (byte)packed;
            section.m_firstSharedVertexIndex = (uint)firstShared;
            section.m_firstPrimitiveIndex = (uint)first;
            section.m_numPrimitives = (byte)count;
        }
        else
        {
            section.m_firstPackedVertex = (uint)firstPacked;
            section.m_sharedVertices.m_data = (uint)(firstShared << 8 | packed);
            section.m_primitives.m_data = (uint)(first << 8 | count);
        }
    }

    /// <summary>What the random files leave out.</summary>
    private dynamic SpecialKnpRoot()
    {
        var system = New("hknpPhysicsSystemData");
        void AddBody(object shape, Quaternion orientation)
        {
            var body = Add(system.m_bodyCinfos);
            body.m_shape = (dynamic)shape;
            body.m_position = Point();
            body.m_orientation = orientation;
        }

        // Many vertices, and vertices of one kind only
        AddBody(SpecialMesh(210, 60), Rotation());
        AddBody(SpecialMesh(20, 0), Rotation());
        // A rotation so small that it counts as none
        AddBody(SpecialMesh(0, 40), new Quaternion(7e-4f, 0, 0, 0));
        var compound = New("hknpCompoundShape");
        PlaceWithPadding(compound.m_instances.m_elements, Polygons(0));
        AddBody(compound, Rotation());
        if (_profile.Sdk >= HavokSdk.Hk2018)
        {
            var mesh = New("hknpCompressedMeshShape");
            PlaceWithPadding(mesh.m_externShapes, Polygons(0));
            AddBody(mesh, Rotation());
        }
        return Root(system);
    }

    /// <summary>With numbers in the whole fourth column.</summary>
    private void PlaceWithPadding(dynamic list, dynamic shape)
    {
        Place(list, shape, clean: false);
        list[0].m_transform = WithPadding(list[0].m_transform);
    }

    private static Matrix4x4 WithPadding(Matrix4x4 m)
    {
        (m.M14, m.M24, m.M34, m.M44) = (0.5f, -2, 3, 1);
        return m;
    }

    private dynamic SpecialMesh(int packed, int shared)
    {
        var shape = New("hknpCompressedMeshShape");
        var data = New("hknpCompressedMeshShapeData");
        shape.m_data = data;
        var tree = data.m_meshTree;
        tree.m_bitsPerKey = 17;
        tree.m_domain.m_min = new Vector4(-9, -8, -7, 1);
        tree.m_domain.m_max = new Vector4(5, 6, 7, 1);
        for (var i = 0; i < packed; i++) tree.m_packedVertices.Add((uint)_random.NextInt64(1L << 32));
        for (var i = 0; i < shared; i++)
        {
            tree.m_sharedVertices.Add((ulong)_random.NextInt64(long.MinValue, long.MaxValue));
            tree.m_sharedVerticesIndex.Add((ushort)i);
        }
        // Convex pieces of three points, which is taken for a triangle, and of four
        if (shared > 0) (tree.m_sharedVerticesIndex[0], tree.m_sharedVerticesIndex[2]) = ((ushort)(3 << 8), (ushort)(4 << 8));

        // The third is a marker, which is skipped though it has all its vertices in the first mesh
        byte[][] primitives = [[1, 2, 3, 3], [4, 5, 6, 7], [0xDE, 0xAD, 0xDE, 0xAD], [0, 1, 1, 1], [2, 1, 1, 1], [230, 209, 8, 8]];
        var section = Add(tree.m_sections);
        for (var i = 0; i < 6; i++) section.m_codecParms[i] = i < 3 ? Real() : Real(0.01f);
        FillSection(section, 0, packed, 0, 0, primitives.Length);
        foreach (var indices in primitives) indices.CopyTo(Add(tree.m_primitives).m_indices, 0);
        return shape;
    }

    private dynamic ExternMesh(bool filled)
    {
        var shape = New("hknpExternMeshShape");
        if (!filled) return shape;
        var holder = New("hknpDefaultExternMeshShapeGeometry");
        var geometry = New("hkGeometry");
        shape.m_geometry = holder;
        holder.m_geometry = geometry;
        for (var i = 0; i < 9; i++) geometry.m_vertices.Add(Point());
        for (var i = 0; i < 12; i++)
        {
            var triangle = Add(geometry.m_triangles);
            triangle.m_a = _random.Next(-1, 9);
            triangle.m_b = _random.Next(9);
            triangle.m_c = _random.Next(10);
        }
        return shape;
    }

    /// <summary>With another variant than 0, some faces go past the vertices or the indices.</summary>
    private dynamic Polygons(int variant)
    {
        dynamic shape, owner;
        if (_profile.Sdk == HavokSdk.Hk2019)
        {
            shape = New("hknpConvexShape");
            owner = shape.m_hull;
        }
        else
        {
            shape = owner = New("hknpConvexPolytopeShape");
        }

        var points = Enumerable.Range(0, 8).Select(_ => Point()).ToList();
        foreach (var point in points)
        {
            if (_profile.Sdk != HavokSdk.Hk2019)
            {
                owner.m_vertices.Add(point);
                continue;
            }
            var vertex = Add(owner.m_vertices);
            (vertex.m_x, vertex.m_y, vertex.m_z) = (point.X, point.Y, point.Z);
        }

        for (var f = 0; f < 6; f++)
        {
            var face = Add(owner.m_faces);
            var count = variant == 0 ? 3 + _random.Next(3) : _random.Next(6);
            face.m_firstIndex = (ushort)owner.m_indices.Count;
            face.m_numIndices = (byte)count;
            for (var i = 0; i < count; i++) owner.m_indices.Add((byte)_random.Next(variant == 0 ? 8 : 9));
        }
        if (variant != 0 && _random.Next(2) == 0) owner.m_faces[5].m_numIndices = (byte)9;
        return shape;
    }

    #endregion

    #region hkp

    private dynamic MapRoot()
    {
        var body = RigidBody(Mopp(MeshStorage()));
        return Root(body, MeshStorage(), RigidBody(Sphere()));
    }

    /// <summary>Bodies next to a mesh without triangles, and padding in a transform shape.</summary>
    private dynamic SpecialHkpRoot()
    {
        var empty = New("hkpStorageExtendedMeshShape");
        Add(empty.m_meshstorage).m_vertices.Add(Point());
        var transform = New("hkpTransformShape");
        transform.m_childShape.m_childShape = Box();
        transform.m_transform = WithPadding(Transform());
        return Root(empty, RigidBody(Box()), RigidBody(transform));
    }

    /// <summary>Primitive shapes only: their round ones use the C runtime's sine, so they are compared less strictly.</summary>
    private dynamic ObjectRoot(bool round)
    {
        List<object> shapes = round
            ? [Sphere(), Ended("hkpCylinderShape", true), Ended("hkpCylinderShape", false), Ended("hkpCapsuleShape", true), Ended("hkpCapsuleShape", false)]
            : [Box(), ConvexPoints(8, 30), ConvexPoints(12, 11), ConvexPoints(1, 3), ConvexPoints(0, 0), null];
        var translate = New("hkpConvexTranslateShape");
        translate.m_childShape.m_childShape = (dynamic)shapes[0];
        translate.m_translation = Point();
        shapes.Add(translate);
        shapes.Add(New("hkpConvexTranslateShape"));
        if (Has("hkpConvexTransformShape"))
        {
            for (var i = 0; i < 3; i++)
            {
                var transform = New("hkpConvexTransformShape");
                transform.m_childShape.m_childShape = (dynamic)shapes[i];
                transform.m_transform.m_translation = Point();
                transform.m_transform.m_rotation = i == 0 ? default : new Quaternion(Real(), Real(), Real(), Real());
                transform.m_transform.m_scale = i == 1 ? default : Point(2);
                shapes.Add(transform);
            }
        }
        if (Has("hkpListShape"))
        {
            var list = New("hkpListShape");
            foreach (var shape in shapes.Take(5).Append(null)) Add(list.m_childInfo).m_shape = (dynamic)shape;
            shapes.Add(list);
        }
        if (Has("hkpTransformShape"))
        {
            var transform = New("hkpTransformShape");
            transform.m_childShape.m_childShape = (dynamic)shapes[^1];
            transform.m_transform = Transform();
            shapes.Add(transform);
        }
        shapes.Add(Mopp(shapes[^1]));
        return Root(shapes.Select(s => (object)RigidBody(s)).ToArray());
    }

    private dynamic RigidBody(dynamic shape)
    {
        var body = New("hkpRigidBody");
        body.m_collidable.m_shape = shape;
        body.m_motion.m_motionState.m_transform = _random.Next(6) == 0 ? default : Transform();
        body.m_name = "rigid";
        return body;
    }

    private dynamic Mopp(dynamic child)
    {
        var mopp = New("hkpMoppBvTreeShape");
        mopp.m_child.m_childShape = child;
        return mopp;
    }

    private dynamic Box()
    {
        var box = New("hkpBoxShape");
        box.m_halfExtents = new Vector4(1.5f, 2.25f, Math.Abs(Real()), 7);
        box.m_radius = 0.05f;
        return box;
    }

    private dynamic Sphere()
    {
        var sphere = New("hkpSphereShape");
        sphere.m_radius = Math.Abs(Real());
        return sphere;
    }

    private dynamic Ended(string identity, bool upright)
    {
        var shape = New(identity);
        shape.m_vertexA = Point();
        shape.m_vertexB = upright ? shape.m_vertexA + new Vector4(0, 3, 0, 1) : Point();
        shape.m_radius = 0.75f;
        if (identity == "hkpCylinderShape") shape.m_cylRadius = 1.5f;
        return shape;
    }

    private dynamic ConvexPoints(int blocks, int count)
    {
        var shape = New("hkpConvexVerticesShape");
        shape.m_numVertices = count;
        for (var i = 0; i < blocks; i++)
        {
            Vector4 x = new(Real(), Real(), Real(), Real()), y = new(Real(), Real(), Real(), Real()), z = new(Real(), Real(), Real(), Real());
            switch (_profile.Sdk)
            {
                case HavokSdk.Hk5x:
                    var vectors = Add(shape.m_rotatedVertices);
                    (vectors.m_x, vectors.m_y, vectors.m_z) = (x, y, z);
                    break;
                case HavokSdk.Hk2012:
                    var points = Add(shape.m_rotatedVertices);
                    points.m_vertices[0] = x;
                    points.m_vertices[1] = y;
                    points.m_vertices[2] = z;
                    break;
                default:
                    shape.m_rotatedVertices.Add(MatrixOf(x, y, z));
                    break;
            }
        }
        return shape;
    }

    private static Matrix3x3 MatrixOf(Vector4 x, Vector4 y, Vector4 z) => (Matrix3x3)Matrix4x4.Create(x, y, z, default);

    private dynamic MeshStorage()
    {
        var shape = New("hkpStorageExtendedMeshShape");
        for (var i = 0; i < 4; i++)
        {
            var storage = Add(shape.m_meshstorage);
            for (var v = 0; v < 10; v++) storage.m_vertices.Add(Point());
            var kind = i == 0 && _profile.Sdk != HavokSdk.Hk5x ? 0 : i % 3;
            if (kind == 0 && _profile.Sdk == HavokSdk.Hk5x) kind = 1;
            for (var t = 0; t < 4 * 9 + i; t++)
            {
                if (kind == 0) storage.m_indices8.Add((byte)_random.Next(11));
                if (kind <= 1) storage.m_indices16.Add((ushort)_random.Next(11));
                storage.m_indices32.Add(_random.Next(20) == 0 ? uint.MaxValue : (uint)_random.Next(10));
            }
        }
        shape.m_meshstorage.Add(null);
        return shape;
    }

    #endregion

    /// <summary>
    /// The file, and then: its bodies, its submeshes, the shapes that failed, and the triangles of each compressed mesh.
    /// </summary>
    private void WriteCollision(string name, object root)
    {
        var data = Write(root);
        var document = HavokFile.Read(data, _profile);
        var stream = new MemoryStream();
        var writer = new BinaryWriter(stream);

        var bodies = CollisionGeometry.Bodies(document.Objects).ToList();
        writer.Write(bodies.Count);
        foreach (var body in bodies)
        {
            writer.Write(body.Shape == null ? -1 : IndexOf(document, body.Shape));
            Write(writer, body.Position);
            foreach (var value in new[] { body.Orientation.X, body.Orientation.Y, body.Orientation.Z, body.Orientation.W }) writer.Write(value);
            writer.Write(body.Name != null);
            writer.Write(body.Name ?? "");
        }

        var errors = new List<int>();
        var submeshes = CollisionGeometry.Submeshes(document.Objects, (shape, _) => errors.Add(IndexOf(document, shape)));
        writer.Write(submeshes.Count);
        foreach (var submesh in submeshes)
        {
            writer.Write(submesh.Count);
            submesh.ForEach(v => Write(writer, v));
        }
        writer.Write(errors.Count);
        errors.ForEach(writer.Write);

        foreach (var mesh in document.ObjectsOf<IHavokCompressedMesh>())
        {
            try
            {
                var triangles = CollisionGeometry.CompressedTriangles(mesh).ToList();
                writer.Write(triangles.Count);
                foreach (var (key, a, b, c) in triangles)
                {
                    writer.Write(key);
                    Write(writer, a);
                    Write(writer, b);
                    Write(writer, c);
                }
            }
            catch (Exception)
            {
                writer.Write(-1);
            }
        }

        Console.WriteLine($"{name}: {data.Length} bytes, {bodies.Count} bodies, {submeshes.Count} submeshes of {submeshes.Sum(s => s.Count) / 3} triangles, {errors.Count} errors");
        _fixtures.Bytes($"{name}.hkx", data);
        _fixtures.Bytes($"{name}.bin", stream.ToArray());
    }

    /// <summary>
    /// An object by its place among the referenced objects. A tagfile's Objects also have the structs in its arrays.
    /// </summary>
    private static int IndexOf(HavokDocument document, object target) =>
        document.Objects.Where(IsReferenced).Select((o, i) => (o, i)).First(e => ReferenceEquals(e.o, target)).i;

    private static bool IsReferenced(object o)
    {
        for (var type = o.GetType(); type != null; type = type.BaseType)
        {
            if (type.Name == "hkReferencedObject") return true;
        }
        return false;
    }

    private static void Write(BinaryWriter writer, Vector3 v)
    {
        writer.Write(v.X);
        writer.Write(v.Y);
        writer.Write(v.Z);
    }

    private void WriteHulls()
    {
        _random = new Random(4);
        var stream = new MemoryStream();
        var writer = new BinaryWriter(stream);
        for (var set = 0; set < 60; set++)
        {
            var points = new List<Vector3>();
            var count = set < 6 ? set : 4 + _random.Next(40);
            for (var i = 0; i < count; i++)
            {
                points.Add((set % 5) switch
                {
                    // Anywhere; on a sphere; on a grid, so many lie in the same planes; in one plane; near a line
                    0 => new Vector3(Real(), Real(), Real()),
                    1 => Vector3.Normalize(new Vector3(Real(), Real(), Real())) * 5,
                    2 => new Vector3(_random.Next(3), _random.Next(3), _random.Next(3)),
                    3 => new Vector3(Real(), 2, Real()),
                    _ => new Vector3(Real(), Real(1e-4f), Real(set % 2 == 0 ? 1 : 1e-5f)),
                });
            }
            if (set % 13 == 12) points[2] = new Vector3(float.NaN, 0, 0);

            var faces = CollisionGeometry.ConvexHull(points);
            writer.Write(points.Count);
            points.ForEach(p => Write(writer, p));
            writer.Write(faces.Count);
            foreach (var (a, b, c) in faces)
            {
                writer.Write(a);
                writer.Write(b);
                writer.Write(c);
            }
        }
        _fixtures.Bytes("hulls.bin", stream.ToArray());
    }

    #region Navigation

    private dynamic NavMesh()
    {
        var mesh = New("hkaiNavMesh");
        for (var i = 0; i < 12; i++) mesh.m_vertices.Add(Point());
        for (var i = 0; i < 6; i++)
        {
            var face = Add(mesh.m_faces);
            face.m_startEdgeIndex = i * 4;
            face.m_startUserEdgeIndex = -1;
            face.m_numEdges = (short)(3 + i % 2);
            face.m_clusterIndex = (short)(i / 2);
            face.m_padding = (ushort)_random.Next(65536);
            mesh.m_faceData.Add(_random.Next());
        }
        for (var i = 0; i < 24; i++)
        {
            var edge = Add(mesh.m_edges);
            edge.m_a = _random.Next(12);
            edge.m_b = _random.Next(12);
            edge.m_oppositeEdge = (uint)_random.Next();
            edge.m_oppositeFace = uint.MaxValue;
            ((IHavokNavEdge)edge).m_flags = (HavokNavEdgeFlags)_random.Next(256);
            edge.m_userEdgeCost = Real();
            if (_profile.Sdk == HavokSdk.Hk2019) edge.m_paddingByte = (byte)_random.Next(256);
            mesh.m_edgeData.Add(_random.Next());
        }
        mesh.m_faceDataStriding = 1;
        mesh.m_edgeDataStriding = 1;
        mesh.m_flags = (byte)1;
        mesh.m_erosionRadius = 0.4f;
        mesh.m_userData = 77UL;
        mesh.m_aabb.m_min = Point();
        mesh.m_aabb.m_max = Point();
        if (_profile.Sdk == HavokSdk.Hk2014)
        {
            // The class of the others' streaming sets has no hash in the registries, so their files can't be made with one
            Add(mesh.m_streamingSets);
            return mesh;
        }

        var seeding = New("hkaiNavMeshClearanceCacheSeeding::CacheDataSet");
        mesh.m_clearanceCacheSeedingDataSet = seeding;
        var caches = new[] { ClearanceCache(), ClearanceCache() };
        foreach (var cache in new[] { caches[1], caches[0], null, caches[1] }) Add(seeding.m_cacheDatas).m_initialCache = cache;
        return mesh;
    }

    private dynamic ClearanceCache()
    {
        var cache = New("hkaiNavMeshClearanceCache");
        cache.m_clearanceCeiling = 2.5f;
        cache.m_clearanceIntToRealMultiplier = 0.01f;
        cache.m_clearanceRealToIntMultiplier = 100f;
        cache.m_unusedEdgePairElements = 3;
        cache.m_uncalculatedFacesLowerBound = 5;
        for (var i = 0; i < 6; i++) cache.m_faceOffsets.Add((uint)_random.Next());
        for (var i = 0; i < 9; i++) cache.m_edgePairClearances.Add((byte)_random.Next(256));
        for (var i = 0; i < 4; i++) cache.m_vertexClearances.Add((byte)_random.Next(256));
        for (var i = 0; i < 5; i++)
        {
            var mcp = Add(cache.m_mcpData);
            mcp.m_interpolant = (byte)_random.Next(256);
            mcp.m_clearance = (byte)_random.Next(256);
        }
        return cache;
    }

    private dynamic Tree()
    {
        var tree = New("hkcdStaticAabbTree");
        dynamic nodes;
        if (_profile.Sdk == HavokSdk.Hk2014)
        {
            tree.m_treePtr = New("hkcdStaticTreeDefaultTreeStorage6");
            nodes = tree.m_treePtr;
        }
        else
        {
            tree.m_treePtr = New("hkcdStaticAabbTree::Impl");
            nodes = tree.m_treePtr.m_tree;
        }
        nodes.m_domain.m_min = Point();
        nodes.m_domain.m_max = Point();
        for (var i = 0; i < 7; i++)
        {
            var node = Add(nodes.m_nodes);
            for (var k = 0; k < 3; k++) node.m_xyz[k] = (byte)_random.Next(256);
            node.m_hiData = (byte)_random.Next(256);
            node.m_loData = (ushort)_random.Next(65536);
        }
        return tree;
    }

    private dynamic Graph()
    {
        var graph = New("hkaiDirectedGraphExplicitCost");
        for (var i = 0; i < 4; i++)
        {
            graph.m_positions.Add(Point());
            var node = Add(graph.m_nodes);
            node.m_startEdgeIndex = i * 2;
            node.m_numEdges = 1 + i % 2;
        }
        for (var i = 0; i < 8; i++)
        {
            var edge = Add(graph.m_edges);
            edge.m_cost = Real();
            edge.m_flags = Enum.ToObject(edge.m_flags.GetType(), i);
            edge.m_target = (uint)_random.Next(4);
        }
        graph.m_edgeData.Add(5u);
        graph.m_edgeDataStriding = 1;
        return graph;
    }

    private HavokUserEdgeSetup Setup() => new(Transform(), Point(), Transform(), Point(), (uint)_random.Next(), 3, Real(), Real(), Point(), Point(),
        (HavokUserEdgeDirection)_random.Next(4), _random.Next(2) == 0, _random.Next(2) == 0);

    /// <summary>
    /// A navmesh file, what is read from it, and the file after the edits that the Rust test makes too: keep both in step.
    /// </summary>
    private void WriteNavigation(string name)
    {
        var mesh = NavMesh();
        var variants = new List<object> { mesh, Graph() };
        if (_profile.Sdk == HavokSdk.Hk2014) variants.Add(Tree());
        if (_profile.Sdk is HavokSdk.Hk2018)
        {
            var mediator = New("hkaiStaticTreeNavMeshQueryMediator");
            mediator.m_navMesh = mesh;
            mediator.m_tree = Tree();
            variants.Add(mediator);
        }
        if (_profile.Sdk == HavokSdk.Hk2019)
        {
            var iterator = New("hkaiNavMeshStaticTreeFaceIterator");
            iterator.m_tree = Tree();
            mesh.m_cachedFaceIterator = iterator;
        }

        IHavokRootContainerEdit made = Root(variants.ToArray());
        var setups = made.AddUserEdgeSetups("setups", "hkaiUserEdgeSetupArray");
        for (var i = 0; i < 4; i++) setups.Add(Setup());

        var data = Write(made);
        if (_profile.Sdk == HavokSdk.Hk2014) FillPadding(data, mesh);
        _fixtures.Bytes($"nav/{name}.hkx", data);

        var document = HavokFile.Read(data, _profile);
        var root = (IHavokRootContainerEdit)document.Root;
        var edit = document.ObjectsOf<IHavokNavMeshEdit>().Single();
        var graph = document.ObjectsOf<IHavokDirectedGraph>().Single();
        var trees = root.LooseFaceTrees.Concat(document.ObjectsOf<IHavokNavMeshQueryMediator>().Select(m => m.FaceTree)).Append(edit.CachedFaceTree)
            .Where(t => t != null).ToList();
        var used = document.ObjectsOf<IHavokNavUserEdgeSetups>().Single();
        _fixtures.Json($"nav/{name}.json", new
        {
            Variants = root.NamedVariants.Select(v => new { v.Name, v.ClassName, Object = v.Variant == null ? -1 : IndexOf(document, v.Variant) }),
            Faces = edit.m_faces.Select(f => new[] { f.m_startEdgeIndex, f.m_startUserEdgeIndex, f.m_numEdges, f.m_numUserEdges, f.m_clusterIndex, f.m_padding }),
            Edges = edit.m_edges.Select(e => new[] { e.m_a, e.m_b, e.m_oppositeEdge, e.m_oppositeFace, (long)e.m_flags, BitConverter.SingleToInt32Bits(e.m_userEdgeCost) }),
            edit.HasClearanceSeeding,
            Caches = edit.ClearanceCaches.Select(c => IndexOf(document, c)),
            Mcp = edit.ClearanceCaches.Select(c => c.m_mcpData.Select(m => new[] { (int)m.m_interpolant, m.m_clearance })),
            Trees = trees.Select(t => t.GetNodes().Select(n => new[] { (int)n.X, n.Y, n.Z, n.HiData, n.LoData })),
            Directions = used.Setups.Select(s => s.Direction),
            WorldSpace = used.Setups.Select(s => s.WorldSpace),
            Triangles = Bits(CollisionGeometry.NavMeshTriangles(edit)),
            Segments = Bits(CollisionGeometry.GraphSegments(graph)),
        });

        // Unchanged, as the baseline of the edits
        _fixtures.Bytes($"nav/{name}_same.hkx", HavokFile.Write(document));

        edit.m_faces.RemoveAt(1);
        edit.m_edges.RemoveRange(4, 3);
        var newFace = edit.m_faces.New();
        (newFace.m_startEdgeIndex, newFace.m_startUserEdgeIndex, newFace.m_numEdges, newFace.m_clusterIndex) = (21, -1, 3, 9);
        edit.m_faces.Add(newFace);
        for (var i = 0; i < 3; i++)
        {
            var newEdge = edit.m_edges.New();
            (newEdge.m_a, newEdge.m_b, newEdge.m_oppositeEdge, newEdge.m_oppositeFace) = (i, i + 1, uint.MaxValue, 7);
            (newEdge.m_flags, newEdge.m_userEdgeCost) = (HavokNavEdgeFlags.EDGE_ORIGINAL | HavokNavEdgeFlags.EDGE_USER, 1.5f + i);
            edit.m_edges.Insert(2 * i, newEdge);
        }
        edit.m_edges[10].m_flags &= ~HavokNavEdgeFlags.EDGE_ORIGINAL;
        edit.m_vertices = edit.m_vertices.Select(v => v + Vector4.One).Append(new Vector4(1, 2, 3, 4)).ToList();
        edit.m_faceData.RemoveAt(1);
        edit.m_faceData.Add(-5);
        edit.m_edgeData = [1, 2, 3];
        edit.m_edgeDataStriding = 2;
        edit.m_flags = 3;
        edit.m_erosionRadius = 0.7f;
        edit.m_userData = ulong.MaxValue;
        edit.m_aabb.m_min = new Vector4(-1, -2, -3, 0);
        edit.ClearStreamingSets();
        foreach (var cache in edit.ClearanceCaches.Take(1))
        {
            cache.m_faceOffsets.Add(12);
            cache.m_mcpData.RemoveAt(0);
            cache.m_mcpData.Add(cache.m_mcpData.New());
            cache.m_vertexClearances = [9, 8];
            cache.m_uncalculatedFacesLowerBound = 1;
        }
        foreach (var tree in trees)
        {
            var nodes = tree.GetNodes().Reverse().Skip(2).Append(new HavokNavTreeNode(1, 2, 3, 4, 500)).ToList();
            tree.SetNodes(new Vector4(0, 1, 2, 3), new Vector4(4, 5, 6, 7), nodes);
        }
        used.RemoveAt(1);
        used.Add(used.Setups[0] with { CostAtoB = 4, WorldSpace = true });
        used.Add(used.Setups[1] with { UserDataB = 9, WorldSpace = false, Direction = HavokUserEdgeDirection.Bidirectional });
        used.TranslateWorldSpace(new Vector3(10, 20.5f, -3));
        if (graph is IHavokDirectedGraphEdit graphEdit)
        {
            var positions = graphEdit.m_positions.Append(new Vector4(9, 9, 9, 1)).ToList();
            graphEdit.Replace(positions, [[(1, 2.5f), (2, 0.1f)], [], [(0, 7)], [(4, 1), (1, 1), (0, 1)], []]);
            graphEdit.SetEdgeCost(2, 8.25f);
        }
        root.AddUserEdgeSetups("more", "hkaiUserEdgeSetupArray");
        // One string for both, as the map editor adds them; the tagfiles of 2016 and 2018 store it once
        var both = new string("hkaiUserEdgeSetupArray");
        root.AddUserEdgeSetups(both, both);
        _fixtures.Bytes($"nav/{name}_edited.hkx", HavokFile.Write(document));

        edit.DropClearanceSeeding();
        root.KeepOnly(o => o is IHavokNavMeshEdit or null);
        _fixtures.Bytes($"nav/{name}_kept.hkx", HavokFile.Write(document));
    }

    /// <summary>Packfiles hold whatever was in memory in the edges' unused byte.</summary>
    private static void FillPadding(byte[] data, dynamic mesh)
    {
        IHavokNavEdge edge = mesh.m_edges[0];
        var first = new byte[16];
        BinaryPrimitives.WriteInt32LittleEndian(first, edge.m_a);
        BinaryPrimitives.WriteInt32LittleEndian(first.AsSpan(4), edge.m_b);
        BinaryPrimitives.WriteUInt32LittleEndian(first.AsSpan(8), edge.m_oppositeEdge);
        BinaryPrimitives.WriteUInt32LittleEndian(first.AsSpan(12), edge.m_oppositeFace);
        var at = data.AsSpan().IndexOf(first);
        for (var i = 0; i < mesh.m_edges.Count; i += 2) data[at + 20 * i + 17] = (byte)(i + 1);
    }

    private static List<int> Bits(IEnumerable<Vector3> points) => points
        .SelectMany(p => new[] { p.X, p.Y, p.Z }).Select(BitConverter.SingleToInt32Bits).ToList();

    #endregion
}
