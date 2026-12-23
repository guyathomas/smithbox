using System.Numerics;
using Havok;
using Havok.Files;
using Havok.Formats.Tagfile;
using StudioCore.Editors.MapEditor;

namespace Smithbox.Parity;

/// <summary>
/// The fall protection walls of the Collision Editor along random and regular meshes, and the files with their bodies.
/// crates/sb-collision/tests/fall_walls.rs reads the files.
/// </summary>
public sealed class CollisionFallWalls : IFixtureGenerator
{
    public string Crate => "sb-collision";

    private readonly Random _random = new(20261223);
    private readonly MemoryStream _stream = new();
    private BinaryWriter _writer;
    private int _cases;

    public void Generate(Fixtures fixtures)
    {
        _writer = new BinaryWriter(_stream);
        for (var i = 0; i < 45; i++) WriteCase(i);
        WriteLimits();
        fixtures.Bytes("fall_walls/walls.bin", _stream.ToArray());

        WriteFiles(fixtures, "er", HavokProfile.ER);
        WriteFiles(fixtures, "ac6", HavokProfile.AC6);
    }

    private float Real(float range) => (float)(_random.NextDouble() * 2 - 1) * range;

    private void Write(Vector3 v)
    {
        _writer.Write(v.X);
        _writer.Write(v.Y);
        _writer.Write(v.Z);
    }

    private void Write(List<Vector3> points)
    {
        _writer.Write(points.Count);
        points.ForEach(Write);
    }

    #region Walls

    /// <summary>A floor of quads with holes, its corners a little apart as those of different sections are.</summary>
    private List<Vector3> Floor(int size, float hills, float holes)
    {
        var heights = new float[size + 1, size + 1];
        for (var x = 0; x <= size; x++)
            for (var z = 0; z <= size; z++) heights[x, z] = Real(hills);

        Vector3 At(int x, int z) => new(x * 1.5f + Real(2e-4f), heights[x, z], z * 1.5f + Real(2e-4f));

        var corners = new List<Vector3>();
        for (var x = 0; x < size; x++)
        {
            for (var z = 0; z < size; z++)
            {
                if (_random.NextDouble() < holes) continue;
                corners.AddRange([At(x, z), At(x, z + 1), At(x + 1, z + 1)]);
                if (_random.NextDouble() < holes) continue;
                corners.AddRange([At(x, z), At(x + 1, z + 1), At(x + 1, z)]);
            }
        }
        return corners;
    }

    private List<Vector3> Box(Vector3 at, Vector3 size)
    {
        Vector3 Corner(int i) => at + size * new Vector3(i & 1, i >> 1 & 1, i >> 2);

        int[] faces = [0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4, 6, 1, 3, 5, 3, 7, 5];
        return faces.Select(Corner).ToList();
    }

    /// <summary>Triangles between a few points, so that edges have none, one or many neighbours; some have no area.</summary>
    private List<Vector3> Soup(int count)
    {
        var points = Enumerable.Range(0, 14).Select(_ => new Vector3(Real(6), Real(3), Real(6))).ToArray();
        return Enumerable.Range(0, 3 * count).Select(_ => points[_random.Next(points.Length)]).ToList();
    }

    private void WriteCase(int i)
    {
        var meshes = (i % 9) switch
        {
            0 => new List<List<Vector3>> { Floor(5, 0, 0.1f) },
            1 => new List<List<Vector3>> { Floor(7, 1, 0.15f) },
            2 => new List<List<Vector3>> { Box(new Vector3(Real(5), Real(5), Real(5)), new Vector3(3, 2, 4)), Floor(3, 0, 0) },
            3 => new List<List<Vector3>> { Soup(12) },
            4 => new List<List<Vector3>> { Floor(4, 0.2f, 0), Floor(4, 0.2f, 0.3f).Select(v => v + new Vector3(6, 0, 0)).ToList() },
            5 => new List<List<Vector3>> { Soup(6), Soup(5) },
            6 => new List<List<Vector3>> { Box(default, new Vector3(5, 1, 5)).Take(30).ToList() },
            // One long run, cut into several bodies
            7 => new List<List<Vector3>> { Floor(i < 10 ? 20 : 2, 0.1f, 0) },
            _ => new List<List<Vector3>> { new(), Floor(1, 0, 0), Soup(1) }
        };
        if (i % 9 == 8) meshes[1].Add(Vector3.One); // Left over

        var world = i % 5 == 0 ? Matrix4x4.Identity : Matrix4x4.CreateFromQuaternion(Quaternion.Normalize(new Quaternion(
            i % 5 == 4 ? Real(1) : 0, Real(1), 0, Real(1)))) * Matrix4x4.CreateTranslation(Real(50), Real(50), Real(50));
        if (i % 5 == 3) world = Matrix4x4.CreateScale(2, 0.5f, 1.5f) * world;
        if (i == 40) world = default;

        var direction = (FallProtectionDirection)(i % 7 % 5);
        var height = i % 3 == 0 ? CollisionEditorFallShapes.GameWallHeight : CollisionEditorFallShapesAc6.GameWallHeight;

        if (i % 2 == 0)
        {
            WriteCase(meshes, world, direction, height);
            return;
        }
        // The mesh itself, and another one about as high
        var other = Floor(4, 0.5f, 0.2f).Select(v => v - new Vector3(3, 0.2f, 3)).ToList();
        var points = Enumerable.Range(0, 20).Select(_ => Vector3.Transform(new Vector3(Real(8), Real(4), Real(8)), world)).ToList();
        var minNormalY = i % 3 != 1 ? CollisionEditorFallShapes.WalkableNormalY : i % 6 == 1 ? -0.4f : 0.9f;
        WriteCase(meshes, world, direction, height, other, i % 4 == 1 ? 0.3f : 2f, minNormalY, points);
    }

    /// <summary>Cases just on the limits that walls are decided by, or on either side of them.</summary>
    private void WriteLimits()
    {
        List<Vector3> Square(float x, float y, float z, float size) =>
            [new(x, y, z), new(x, y, z + size), new(x + size, y, z + size), new(x, y, z), new(x + size, y, z + size), new(x + size, y, z)];

        void Case(List<Vector3> mesh, FallProtectionDirection direction = FallProtectionDirection.All, List<Vector3> other = null, float minDrop = 0, List<Vector3> points = null) =>
            WriteCase([mesh], Matrix4x4.Identity, direction, 1.8f, other, minDrop, CollisionEditorFallShapes.WalkableNormalY, points ?? []);

        // The ground is just the drop below the floor, just less, and just as high above it as a kerb may be
        var floor = Square(0, 1, 0, 4);
        Case(floor, other: Square(-4, 0, -4, 12), minDrop: 1, points: [new(1, 0, 1), new(-1, 0, 1), new(1, 1, 1)]);
        Case(floor, other: Square(-4, 0, -4, 12), minDrop: 0.999f);
        Case(floor, other: Square(-4, 1.5f, -4, 12), minDrop: 1);

        // Edges that face right between two directions
        Vector3[] tips = [new(0, 0, 2), new(2, 0, 0), new(0, 0, -2), new(-2, 0, 0)];
        var diamond = Enumerable.Range(0, 4).SelectMany(i => new[] { default, tips[i], tips[(i + 1) % 4] }).ToList();
        foreach (var direction in Enum.GetValues<FallProtectionDirection>()) Case(diamond, direction);

        // Nearly vertical edges, and a nearly upright triangle, which faces the other way than its normal
        Case([default, new(5e-4f, 1, 0), new(0, 0, 1), new(5, 0, 0), new(5.00005f, 1, 0), new(5, 0, 1)]);
        Case([new(0, 0, 9), new(2, 0, 9), new(1, 1, 9.0005f)], FallProtectionDirection.South);

        // Corners half the welding distance apart
        Case([.. Square(-4, 0, 0, 4), .. Square(5e-4f, 0, 0, 4)]);

        // Ground nearly too steep and too steep, tiny ground, and points just beside a square
        List<Vector3> ground = [new(5, 0, 0), new(5, 0, 1), new(6, 9.47f, 0), new(7, 0, 0), new(7, 0, 1), new(8, 10.48f, 0),
            default, new(0, 0, 1e-3f), new(4e-4f, 1.96e-3f, 0), .. Square(10, 0, 10, 4)];
        Case(floor, other: ground, points: [new(5.1f, 9, 0.1f), new(7.1f, 9, 0.1f), new(1e-4f, 0.5f, 2e-4f), new(10 - 2e-5f, 1, 12), new(10 - 8e-5f, 1, 12), new(11, 1, 14 + 2e-5f)]);
    }

    private void WriteCase(List<List<Vector3>> meshes, Matrix4x4 world, FallProtectionDirection direction, float height,
        List<Vector3> other = null, float minDrop = 0, float minNormalY = 0, List<Vector3> points = null)
    {
        _writer.Write(meshes.Count);
        meshes.ForEach(Write);
        foreach (var v in new[] { world.M11, world.M12, world.M13, world.M14, world.M21, world.M22, world.M23, world.M24,
            world.M31, world.M32, world.M33, world.M34, world.M41, world.M42, world.M43, world.M44 }) _writer.Write(v);
        _writer.Write((int)direction);
        _writer.Write(height);

        CollisionEditorFallShapes.DropFilter drop = null;
        _writer.Write(other != null);
        if (other != null)
        {
            var ground = new FallGround();
            ground.Add(meshes, world);
            ground.Add([other], world);
            drop = new CollisionEditorFallShapes.DropFilter(ground, minDrop) { MinNormalY = minNormalY };

            Write(other);
            _writer.Write(minDrop);
            _writer.Write(minNormalY);
            _writer.Write(ground.TriangleCount);
            _writer.Write(points.Count);
            foreach (var point in points)
            {
                Write(point);
                _writer.Write(ground.HighestBelow(point) ?? float.NaN);
            }
        }

        var walls = CollisionEditorFallShapes.BuildWalls(meshes, world, direction, height, drop);
        _writer.Write(walls.OuterEdges);
        _writer.Write(walls.FacingEdges);
        _writer.Write(walls.KeptEdges);
        _writer.Write(walls.TriangleCount);
        _writer.Write(walls.Bodies.Count);
        foreach (var body in walls.Bodies)
        {
            Write(body.Vertices);
            _writer.Write(body.Indices.Count);
            body.Indices.ForEach(_writer.Write);
        }
        Console.WriteLine($"case {_cases++}: {walls.OuterEdges} outer, {walls.FacingEdges} facing, {walls.KeptEdges} kept, {walls.Bodies.Count} bodies");
    }

    #endregion

    #region Files

    /// <summary>
    /// A scene with one system, the walls that go in it, and the file with them. Among the walls are ones of other sizes
    /// than the editor makes, for the shape of the trees.
    /// </summary>
    private void WriteFiles(Fixtures fixtures, string name, HavokProfile profile)
    {
        var set = HavokFile.ClassSetFor(profile);
        byte[] Save(object root) => new HavokTagfileSerializer(set, HavokFile.DialectFor(profile.Sdk)).Write(root);

        var root = Scene(profile);
        var host = Save(root);
        fixtures.Bytes($"fall_walls/{name}.hkx", host);

        var stream = new MemoryStream();
        _writer = new BinaryWriter(stream);
        var sets = new[] { new[] { 1, 2, 5, 8, 9, 32 }, new[] { 0, 33, 70 }, Array.Empty<int>() }.Select(set => set.Select(Wall).ToList()).ToList();
        sets.Add([Around()]);
        for (var i = 0; i < sets.Count; i++)
        {
            var walls = sets[i];
            _writer.Write(walls.Count);
            foreach (var wall in walls)
            {
                Write(wall.Vertices);
                _writer.Write(wall.Indices.Count);
                wall.Indices.ForEach(_writer.Write);
            }

            var document = HavokFile.Read(host, profile);
            if (profile.Sdk == HavokSdk.Hk2019)
            {
                if (!CollisionEditorFallShapesAc6.IsTemplate(document) || CollisionEditorFallShapes.IsTemplate(document)) throw new Exception("Not a template");
                var system = CollisionEditorFallShapesAc6.GetSystem(document);
                system.m_bodyCinfos.Clear();
                system.m_bodyCinfos.Add(CollisionEditorFallShapesAc6.MakeBody(walls, (uint)i));
            }
            else
            {
                if (!CollisionEditorFallShapes.IsTemplate(document) || CollisionEditorFallShapesAc6.IsTemplate(document)) throw new Exception("Not a template");
                var system = CollisionEditorFallShapes.GetSystem(document);
                system.m_bodyCinfos.Clear();
                foreach (var wall in walls) system.m_bodyCinfos.Add(CollisionEditorFallShapes.MakeBody(wall, (uint)i, i == 1 ? (ushort)0 : CollisionEditorFallShapes.NoMotionProperties));
            }
            fixtures.Bytes($"fall_walls/{name}_{i}.hkx", HavokFile.Write(document));
        }
        fixtures.Bytes($"fall_walls/{name}.bin", stream.ToArray());
    }

    private object Scene(HavokProfile profile)
    {
        if (profile.Sdk == HavokSdk.Hk2019)
        {
            var system = new Havok.hk2019.hknpPhysicsSystemData();
            system.m_bodyCinfos.Add(new Havok.hk2019.hknpPhysicsSystemData.bodyCinfoWithAttachment { m_name = "old" });
            var scene = new Havok.hk2019.hknpPhysicsSceneData();
            scene.m_systemDatas.Add(system);
            var root = new Havok.hk2019.hkRootLevelContainer();
            root.m_namedVariants.Add(new() { m_name = "Physics", m_className = "hknpPhysicsSceneData", m_variant = scene });
            return root;
        }
        else
        {
            var system = new Havok.hk2018.hknpPhysicsSystemData();
            system.m_bodyCinfos.Add(new Havok.hk2018.hknpPhysicsSystemData.bodyCinfoWithAttachment { m_name = "old" });
            var scene = new Havok.hk2018.hknpPhysicsSceneData();
            scene.m_systemDatas.Add(system);
            var root = new Havok.hk2018.hkRootLevelContainer();
            root.m_namedVariants.Add(new() { m_name = "Physics", m_className = "hknpPhysicsSceneData", m_variant = scene });
            return root;
        }
    }

    private CollisionEditorFallShapes.WallBody Wall(int quads)
    {
        var vertices = new List<Vector3>();
        var at = new Vector3(Real(30), Real(10), Real(30));
        for (var i = 0; i <= quads; i++)
        {
            vertices.Add(at);
            vertices.Add(at + new Vector3(0, 1.8f, 0));
            // Steps of the same length now and then, so that centres are equal along an axis
            at += _random.Next(3) == 0 ? new Vector3(0, 0, 2) : new Vector3(Real(3), Real(1), Real(3));
        }
        return Wall(vertices);
    }

    /// <summary>The walls around a square, which is as long as it is wide.</summary>
    private static CollisionEditorFallShapes.WallBody Around()
    {
        Vector3[] sides = [Vector3.UnitX, Vector3.UnitZ, -Vector3.UnitX, -Vector3.UnitZ];
        var (vertices, at) = (new List<Vector3>(), Vector3.Zero);
        for (var i = 0; i <= 12; i++)
        {
            vertices.Add(at);
            vertices.Add(at + new Vector3(0, 1.8f, 0));
            at += sides[i / 3 % 4] * 2;
        }
        return Wall(vertices);
    }

    private static CollisionEditorFallShapes.WallBody Wall(List<Vector3> vertices)
    {
        var indices = new List<int>();
        for (var i = 0; i < vertices.Count / 2 - 1; i++) indices.AddRange([i * 2 + 2, i * 2, i * 2 + 1, i * 2 + 1, i * 2 + 3, i * 2 + 2]);
        return new(vertices, indices);
    }

    #endregion
}
