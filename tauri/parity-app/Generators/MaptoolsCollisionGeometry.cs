using System.Numerics;
using BindingFlags = System.Reflection.BindingFlags;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.MapEditor;
using StudioCore.Editors.ModelEditor;
using LayoutSemantic = SoulsFormats.FLVER.LayoutSemantic;
using LayoutType = SoulsFormats.FLVER.LayoutType;

namespace Smithbox.Parity;

/// <summary>
/// What the collision editor's mesh tools make of a set of meshes: boxes cut out of them and their detail reduced; the
/// planes the Smooth brush fits; the names of collision files; and the triangles read from models.
/// crates/sb-collision/tests/collision_geometry.rs reads the files.
/// </summary>
public sealed class MaptoolsCollisionGeometry : IFixtureGenerator
{
    public string Crate => "sb-collision";

    private readonly Random _random = new(20261223);
    private Fixtures _fixtures;

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        MakeMeshes();
        WriteMeshes();
        WriteSubtractions();
        WriteSimplifications();
        WritePlanes();
        WriteNames();
        WriteModels();
        WriteWelds();
    }

    private void Write(string name, Action<BinaryWriter> write)
    {
        using var stream = new MemoryStream();
        using var writer = new BinaryWriter(stream);
        write(writer);
        writer.Flush();
        _fixtures.Bytes($"collision_geometry/{name}", stream.ToArray());
    }

    private static void Write(BinaryWriter writer, Vector3 v)
    {
        writer.Write(v.X);
        writer.Write(v.Y);
        writer.Write(v.Z);
    }

    private float Range(float min, float max) => min + _random.NextSingle() * (max - min);

    private Vector3 InBox(float size) => new(Range(-size, size), Range(-size, size), Range(-size, size));

    private T Pick<T>(params T[] values) => values[_random.Next(values.Length)];

    #region Meshes

    /// <summary>A mesh; one made by a rule (Lattice) isn't stored, as it is large.</summary>
    private sealed record Mesh(string Name, List<Vector3> Vertices, List<int> Indices, List<uint> Materials, (int, int)? Lattice = null)
    {
        public List<uint> Keys => Enumerable.Range(0, Indices.Count / 3).Select(t => 1000 + (uint)t).ToList();
    }

    private readonly List<Mesh> _meshes = new();

    private void Add(string name, List<Vector3> vertices, List<int> indices, Func<int, uint> material = null, (int, int)? lattice = null)
    {
        var materials = Enumerable.Range(0, indices.Count / 3).Select(t => material?.Invoke(t) ?? 0).ToList();
        _meshes.Add(new Mesh(name, vertices, indices, materials, lattice));
    }

    private static List<int> GridIndices(int columns, int rows)
    {
        var indices = new List<int>();
        for (var z = 0; z < rows; z++)
        {
            for (var x = 0; x < columns; x++)
            {
                var a = z * (columns + 1) + x;
                var b = a + columns + 1;
                indices.AddRange([a, b, a + 1, a + 1, b, b + 1]);
            }
        }
        return indices;
    }

    private static List<Vector3> GridVertices(int columns, int rows, Func<int, int, Vector3> place)
    {
        var vertices = new List<Vector3>();
        for (var z = 0; z <= rows; z++)
        {
            for (var x = 0; x <= columns; x++)
                vertices.Add(place(x, z));
        }
        return vertices;
    }

    private void AddGrid(string name, int columns, int rows, Func<int, int, Vector3> place, Func<int, uint> material = null, (int, int)? lattice = null) =>
        Add(name, GridVertices(columns, rows, place), GridIndices(columns, rows), material, lattice);

    /// <summary>A mesh of quads and triangles given by their corners' positions, which are welded.</summary>
    private void AddWelded(string name, IEnumerable<Vector3[]> faces, Func<int, uint> material = null)
    {
        var vertices = new List<Vector3>();
        var indices = new List<int>();
        var weld = new Dictionary<Vector3, int>();
        int Weld(Vector3 v)
        {
            if (!weld.TryGetValue(v, out var i))
            {
                weld[v] = i = vertices.Count;
                vertices.Add(v);
            }
            return i;
        }
        foreach (var face in faces)
        {
            for (var i = 1; i + 1 < face.Length; i++)
                indices.AddRange([Weld(face[0]), Weld(face[i]), Weld(face[i + 1])]);
        }
        Add(name, vertices, indices, material);
    }

    private static IEnumerable<Vector3[]> BoxFaces(int steps, float size)
    {
        Vector3 At(int axis, float sign, int i, int j)
        {
            var (u, v) = ((float)i / steps - 0.5f, (float)j / steps - 0.5f);
            return size * axis switch { 0 => new Vector3(sign / 2, u, v), 1 => new Vector3(v, sign / 2, u), _ => new Vector3(u, v, sign / 2) };
        }
        for (var face = 0; face < 6; face++)
        {
            var (axis, sign) = (face / 2, face % 2 == 0 ? 1f : -1f);
            for (var i = 0; i < steps; i++)
            {
                for (var j = 0; j < steps; j++)
                {
                    Vector3[] quad = [At(axis, sign, i, j), At(axis, sign, i + 1, j), At(axis, sign, i + 1, j + 1), At(axis, sign, i, j + 1)];
                    yield return sign > 0 ? quad : quad.Reverse().ToArray();
                }
            }
        }
    }

    private void MakeMeshes()
    {
        Add("empty", [], []);
        Add("no triangles", [Vector3.Zero, Vector3.One], []);
        Add("triangle", [new(-3, 0, -3), new(-3, 0, 5), new(4, 0.1f, -3)], [0, 1, 2], _ => 5);
        Add("unused and degenerate", [Vector3.One, new(0, 0, 0), new(0, 0, 2), new(2, 0, 0), new(2, 0, 2), new(9, 9, 9)],
            [1, 2, 3, 3, 2, 4, 1, 1, 2, 4, 3, 4], t => (uint)t);
        Add("two large", [new(-5, 0, -5), new(-5, 0, 5), new(5, 0, -5), new(5, 0, 5)], [0, 1, 2, 2, 1, 3], t => (uint)t);

        // Flat ones, where every collapse costs the same and the order of the queue decides
        AddGrid("flat 6", 6, 6, (x, z) => new(x * 0.25f - 0.75f, 0, z * 0.25f - 0.75f));
        AddGrid("flat 16", 16, 16, (x, z) => new(x * 0.5f - 4, 0, z * 0.5f - 4));
        AddGrid("flat materials", 12, 12, (x, z) => new(x * 0.25f - 1.5f, 0.125f, z * 0.25f - 1.5f), t => (uint)(t / 2 % 12 / 5));
        AddGrid("tilted", 10, 10, (x, z) => new(x * 0.3f - 1.5f, x * 0.1f + z * 0.07f - 1, z * 0.3f - 1.5f));
        AddGrid("stairs", 14, 6, (x, z) => new((x + 1) / 2 * 0.25f - 0.75f, x / 2 * 0.25f - 0.75f, z * 0.25f - 0.75f), t => (uint)(t % 28 / 14));
        AddGrid("terrain", 30, 30, (x, z) => new(x - 15, MathF.Sin(x * 0.4f) * MathF.Cos(z * 0.3f) * 2 + Range(-0.05f, 0.05f), z - 15), t => (uint)(t / 600));
        AddGrid("terrain far away", 16, 16, (x, z) => new(x * 2 + 1500, Range(-1, 1) + 230, z * 2 - 2700));
        AddGrid("rough", 14, 14, (x, z) => new(x * 0.2f - 1.4f, Range(-0.4f, 0.4f), z * 0.2f - 1.4f), t => (uint)_random.Next(2));
        AddGrid("lattice", 120, 120, LatticePoint, t => (uint)(t / 7200), (120, 120));
        // Hardly bent, so that the best place for a vertex can be far away
        AddGrid("shallow", 12, 12, (x, z) => new(x * 0.5f - 3, Range(-0.004f, 0.004f), z * 0.5f - 3));
        AddGrid("shallow ridge", 12, 12, (x, z) => new(x * 0.5f - 3, MathF.Abs(x - 6) * 0.2f + Range(-0.001f, 0.001f), z * 0.5f - 3));
        // Triangles whose corners are on a line
        for (var i = 0; i < 3; i++)
        {
            var bump = i * 0.05f;
            AddGrid($"slivers {i}", 8, 8, (x, z) =>
                new((_random.Next(4) == 0 ? x / 2 * 2 : x) * 0.25f - 1, Range(-bump, bump), (_random.Next(4) == 0 ? z / 2 * 2 : z) * 0.25f - 1));
        }

        AddWelded("box 1", BoxFaces(1, 1));
        AddWelded("box 6", BoxFaces(6, 1.5f), t => (uint)(t / 72));
        AddWelded("box 9", BoxFaces(9, 3));
        AddWelded("sphere", BoxFaces(9, 1).Select(face => face.Select(v => Vector3.Normalize(v) * 2).ToArray()));
        AddWelded("sphere in sphere", new[] { 1f, 1.5f }.SelectMany(r => BoxFaces(4, 1).Select(face => face.Select(v => Vector3.Normalize(v) * r).ToArray())));

        // Rows of quads, twice as many in each as in the last: the edges between them don't match
        AddWelded("t-junctions", Enumerable.Range(0, 5).SelectMany(row => Enumerable.Range(0, 2 << row).Select(i =>
        {
            var width = 4f / (2 << row);
            var (x, z) = (i * width - 2, row * 0.5f - 1);
            return new Vector3[] { new(x, 0, z), new(x, 0, z + 0.5f), new(x + width, 0, z + 0.5f), new(x + width, 0, z) };
        })), t => (uint)(t % 3));

        // Fans: a vertex with many triangles
        for (var closed = 0; closed < 2; closed++)
        {
            var rim = Enumerable.Range(0, 70).Select(i => new Vector3(MathF.Cos(i * MathF.Tau / 70), 0, MathF.Sin(i * MathF.Tau / 70)));
            Add($"fan {closed}", [new(0, 0.5f * closed, 0), .. rim], Enumerable.Range(0, 69 + closed).SelectMany(i => new[] { 0, (i + 1) % 70 + 1, i + 1 }).ToList());
        }

        // Triangles twice, the other way round, and three or more on an edge
        for (var i = 0; i < 4; i++)
        {
            var (columns, rows) = (5 + i, 6);
            var indices = GridIndices(columns, rows);
            var vertices = GridVertices(columns, rows, (x, z) => new(x * 0.25f - 0.6f, i % 2 * Range(-0.1f, 0.1f), z * 0.25f - 0.6f));
            for (var n = 0; n < 12; n++)
            {
                var t = _random.Next(columns * rows * 2) * 3;
                indices.AddRange(n % 2 == 0 ? [indices[t], indices[t + 1], indices[t + 2]] : [indices[t + 2], indices[t + 1], indices[t]]);
            }
            for (var n = 0; n < 8; n++)
            {
                var t = _random.Next(columns * rows * 2) * 3;
                vertices.Add(InBox(1));
                indices.AddRange([indices[t], indices[t + 1], vertices.Count - 1]);
            }
            Add($"doubled {i}", vertices, indices, t => (uint)(t / 40));
        }

        // Grids with holes, whose vertices are close to the faces of a box, or on them
        float[] offsets = [0, 0, 1e-7f, -1e-7f, 1e-4f, -1e-4f, 9e-4f, -9e-4f, 1.1e-3f, -1.1e-3f, 0.3f, -0.3f];
        float Near(float at) => at + Pick(offsets);
        for (var i = 0; i < 24; i++)
        {
            var size = i % 3 + 3;
            var vertices = GridVertices(size, size, (x, z) =>
            {
                var (u, v, w) = (Near(x * 3f / size - 1.5f), Near(Pick(0, 0.5f, -0.5f)), Near(z * 3f / size - 1.5f));
                return (i % 3) switch { 0 => new Vector3(u, v, w), 1 => new Vector3(w, u, v), _ => new Vector3(v, w, u) };
            });
            var indices = GridIndices(size, size).Chunk(3).Where(_ => _random.Next(9) != 0).SelectMany(t => t).ToList();
            Add($"near faces {i}", vertices, indices, t => (uint)(t % 5 / 4));
        }

        // Triangles between points of a lattice, or anywhere, some of them lines
        for (var i = 0; i < 60; i++)
        {
            var count = _random.Next(4, 24);
            var vertices = Enumerable.Range(0, count).Select(_ => i % 2 == 0
                ? new Vector3(_random.Next(-4, 5), _random.Next(-4, 5), _random.Next(-4, 5)) * 0.25f
                : InBox(1.2f)).ToList();
            var indices = Enumerable.Range(0, _random.Next(1, 40) * 3).Select(_ => _random.Next(count)).ToList();
            Add($"{(i % 2 == 0 ? "lattice soup" : "soup")} {i}", vertices, indices, _ => (uint)_random.Next(3));
        }

        // Numbers no mesh should have
        float[] odd = [float.NaN, float.PositiveInfinity, float.NegativeInfinity, 1e30f, -1e20f, 1e-42f, -0f, 0, 0.5f, -0.5f, 1, -1];
        for (var i = 0; i < 12; i++)
        {
            var vertices = Enumerable.Range(0, 30).Select(_ => _random.Next(4) == 0 ? new Vector3(Pick(odd), Pick(odd), Pick(odd)) : InBox(1)).ToList();
            if (i % 3 == 2)
                vertices = GridVertices(5, 4, (x, z) => _random.Next(12) == 0 ? new(Pick(odd), Pick(odd), Pick(odd)) : new(x * 0.25f - 0.6f, 0, z * 0.25f - 0.5f));
            Add($"odd numbers {i}", vertices, i % 3 == 2 ? GridIndices(5, 4) : Enumerable.Range(0, 90).Select(_ => _random.Next(30)).ToList());
        }

        // Triangles with vertices that don't exist; the simplifier doesn't look at the last one's. The indices are high, as the
        // subtractor takes one just past the end for a vertex it has added
        Add("bad index", [Vector3.Zero, Vector3.UnitX, Vector3.UnitZ], [0, 1, 2, 0, 1, 999]);
        Add("negative index", [Vector3.Zero, Vector3.UnitX, Vector3.UnitZ], [0, 1, 2, -1, 1, 2]);
        Add("bad index on a line", [Vector3.Zero, Vector3.UnitX, Vector3.UnitZ], [0, 1, 2, 777, 777, 2]);
    }

    /// <summary>Plateaus with steps between them. The Rust test makes the same mesh.</summary>
    private static Vector3 LatticePoint(int x, int z) => new(x * 0.5f - 30, (x / 9 * 3 + z / 7) % 4 * 0.25f, z * 0.5f - 30);

    private void WriteMeshes() => Write("meshes.bin", writer =>
    {
        writer.Write(_meshes.Count);
        foreach (var mesh in _meshes)
        {
            writer.Write(mesh.Name);
            writer.Write(mesh.Lattice?.Item1 ?? 0);
            writer.Write(mesh.Lattice?.Item2 ?? 0);
            if (mesh.Lattice == null)
            {
                writer.Write(mesh.Vertices.Count);
                mesh.Vertices.ForEach(v => Write(writer, v));
                writer.Write(mesh.Indices.Count / 3);
                mesh.Indices.ForEach(i => writer.Write((short)i));
                mesh.Materials.ForEach(m => writer.Write((byte)m));
            }
        }
    });

    #endregion

    #region Results

    /// <summary>The numbers of vertices and triangles of a mesh, and the FNV-1a hash of all of it.</summary>
    private static void WriteSummary(BinaryWriter writer, List<Vector3> vertices, List<int> indices, params List<uint>[] triangleValues)
    {
        var hash = 0xCBF29CE484222325;
        void Add(uint value)
        {
            for (var i = 0; i < 4; i++)
                hash = (hash ^ (value >> i * 8 & 0xFF)) * 0x100000001B3;
        }
        // The sign and payload of NaN aren't the same on every processor
        void AddFloat(float value) => Add(float.IsNaN(value) ? 0x7FC00000 : BitConverter.SingleToUInt32Bits(value));

        foreach (var v in vertices)
        {
            AddFloat(v.X);
            AddFloat(v.Y);
            AddFloat(v.Z);
        }
        indices.ForEach(i => Add((uint)i));
        foreach (var values in triangleValues)
            values.ForEach(Add);

        writer.Write(vertices.Count);
        writer.Write(indices.Count / 3);
        writer.Write(hash);
    }

    private Matrix4x4 ToBox(Vector3 center, Vector3 size, Quaternion rotation) =>
        Matrix4x4.Invert(Matrix4x4.CreateScale(size) * Matrix4x4.CreateFromQuaternion(rotation) * Matrix4x4.CreateTranslation(center), out var inverse)
            ? inverse : throw new InvalidOperationException();

    private IEnumerable<Matrix4x4> Boxes(Mesh mesh)
    {
        // Somewhere on the mesh
        Vector3 On()
        {
            if (mesh.Indices.Count == 0)
                return Vector3.Zero;
            var t = _random.Next(mesh.Indices.Count / 3) * 3;
            var points = Enumerable.Range(t, 3).Select(i => mesh.Vertices.ElementAtOrDefault(mesh.Indices[i])).ToArray();
            var center = _random.Next(3) == 0 ? points[0] : (points[0] + points[1] + points[2]) / 3;
            return float.IsFinite(center.LengthSquared()) && center.Length() < 1e4f ? center : Vector3.Zero;
        }
        Vector3 Snap(Vector3 v) => new(MathF.Round(v.X * 4) / 4, MathF.Round(v.Y * 4) / 4, MathF.Round(v.Z * 4) / 4);
        Vector3 Size(float scale) => new(Range(0.2f, 1) * scale, Range(0.2f, 1) * scale, Range(0.2f, 1) * scale);
        var rotation = Quaternion.Normalize(new Quaternion(InBox(1), Range(-1, 1)));

        yield return Matrix4x4.Identity;
        // Faces on the vertices of a grid, so that some triangles only touch the box
        yield return ToBox(Snap(On()), new Vector3(Pick(0.5f, 1), Pick(0.5f, 1), Pick(0.5f, 1.5f)), Quaternion.Identity);
        yield return ToBox(On(), Size(2), rotation);
        yield return ToBox(On(), Size(0.3f), rotation);
        yield return ToBox(On(), Size(8), Quaternion.Normalize(new Quaternion(InBox(1), Range(-1, 1))));
        yield return ToBox(On(), new Vector3(Range(1, 4), 0.004f, Range(1, 4)), rotation);
        yield return ToBox(On(), new Vector3(0.02f, Range(1, 4), Range(0.1f, 4)), Quaternion.Identity);
    }

    private void WriteSubtractions() => Write("subtractions.bin", writer =>
    {
        int removedTotal = 0, cutTotal = 0;
        void Case(int index, Matrix4x4 box)
        {
            var mesh = _meshes[index];
            writer.Write(index);
            for (var i = 0; i < 16; i++)
                writer.Write(box[i / 4, i % 4]);

            CollisionBoxSubtractor.Result result;
            (int Removed, int Cut) counted;
            try
            {
                counted = CollisionBoxSubtractor.Count(mesh.Vertices, mesh.Indices, box);
                result = CollisionBoxSubtractor.Subtract(mesh.Vertices, mesh.Indices, mesh.Materials, mesh.Keys, box);
            }
            catch (ArgumentOutOfRangeException)
            {
                writer.Write(-1);
                return;
            }
            writer.Write(counted.Removed);
            writer.Write(counted.Cut);
            writer.Write(result.Removed);
            writer.Write(result.Cut);
            WriteSummary(writer, result.Vertices, result.Indices, result.Materials, result.Keys);
            removedTotal += result.Removed;
            cutTotal += result.Cut;
        }

        for (var i = 0; i < _meshes.Count; i++)
        {
            foreach (var box in Boxes(_meshes[i]))
                Case(i, box);
            if (_meshes[i].Name is "flat 6" or "soup 1" or "rough")
            {
                Case(i, default);
                Case(i, Matrix4x4.CreateScale(1, 0, 1));
                Case(i, Matrix4x4.CreateScale(1, float.NaN, 1));
                Case(i, Matrix4x4.CreateScale(float.PositiveInfinity, 1, 1));
                Case(i, Matrix4x4.CreateScale(-1, 1, 1));
                Case(i, Matrix4x4.CreateScale(1e30f));
            }
        }
        writer.Write(-1);
        Console.WriteLine($"Subtractions: {removedTotal} triangles removed, {cutTotal} cut");
    });

    private void WriteSimplifications() => Write("simplifications.bin", writer =>
    {
        var reduced = 0;
        void Case(int index, float ratio, float error, bool lockBorders)
        {
            var mesh = _meshes[index];
            writer.Write(index);
            writer.Write(ratio);
            writer.Write(error);
            writer.Write(lockBorders);
            try
            {
                var (vertices, indices, materials) = CollisionMeshSimplifier.Simplify(mesh.Vertices, mesh.Indices, mesh.Materials,
                    new CollisionMeshSimplifier.Settings { TargetRatio = ratio, MaxError = error, LockBorders = lockBorders });
                WriteSummary(writer, vertices, indices, materials);
                reduced += indices.Count < mesh.Indices.Count ? 1 : 0;
            }
            catch (IndexOutOfRangeException)
            {
                writer.Write(-1);
            }
        }

        for (var i = 0; i < _meshes.Count; i++)
        {
            var mesh = _meshes[i];
            Case(i, 0.25f, 0.25f, true);
            Case(i, 0.25f, 0.25f, false);
            Case(i, 0, 0.02f, false);
            Case(i, 0, 1e9f, true);
            Case(i, 0, 1e9f, false);
            Case(i, 0.1f, 1e9f, false);
            Case(i, Range(0.3f, 0.9f), Range(0, 0.5f), i % 2 == 0);
            if (mesh.Name is "flat 6" or "soup 1" or "rough")
            {
                Case(i, 0.1f, 0, false);
                Case(i, 1, 1, false);
                Case(i, 7, 1, false);
                Case(i, -1, -0.25f, false);
                Case(i, float.NaN, 0.25f, false);
                Case(i, 0.5f, float.NaN, false);
                Case(i, 0.5f, float.PositiveInfinity, true);
            }
        }
        writer.Write(-1);
        Console.WriteLine($"Simplifications: {reduced} reduced");
    });

    /// <summary>The meshes of a model joined into one, as the Model Editor's Create tab does it.</summary>
    private void WriteWelds() => Write("welds.bin", writer =>
    {
        const BindingFlags hidden = BindingFlags.NonPublic | BindingFlags.Instance;
        CFG.Current = new CFG();
        CFG.Current.MapEditor.MapEditor_CollisionEditor_Flver_Simplify = false;
        var tool = System.Runtime.CompilerServices.RuntimeHelpers.GetUninitializedObject(typeof(ModelCollisionTool));
        void Set(string field, object value) => typeof(ModelCollisionTool).GetField(field, hidden).SetValue(tool, value);
        var build = typeof(ModelCollisionTool).GetMethod("TryBuildFlverGeometry", hidden);

        void Case(params List<Vector3>[] meshes)
        {
            var model = new CollisionFlverModel();
            foreach (var corners in meshes)
            {
                var mesh = new CollisionFlverMesh { Material = Pick("hkm_Grass", "hkm_Wood_Safe1", "M_Wall") };
                mesh.Corners.AddRange(corners);
                model.Meshes.Add(mesh);
            }
            Set("CreateModel", model);
            Set("CreateMeshes", meshes.Select(_ => true).ToArray());
            Set("CreateMaterialId", 7);
            writer.Write(meshes.Length);
            foreach (var mesh in model.Meshes)
            {
                writer.Write(mesh.Material);
                writer.Write(mesh.Corners.Count);
                mesh.Corners.ForEach(corner => Write(writer, corner));
            }
            object[] result = [null, null, null];
            build.Invoke(tool, result);
            WriteSummary(writer, (List<Vector3>)result[0], (List<int>)result[1], (List<uint>)result[2]);
        }

        for (var i = 0; i < 40; i++)
        {
            // Corners around the points of a grid, whose steps go from less than the weld's to more
            var (step, noise, offset) = (Pick(0.0005f, 0.001f, 0.0015f, 0.25f), Pick(0, 0.0002f, 0.0006f), InBox(i % 3 * 40));
            Case(Enumerable.Range(0, _random.Next(1, 4)).Select(_ => Enumerable.Range(0, _random.Next(1, 40))
                .Select(_ => offset + new Vector3(_random.Next(4), _random.Next(3), _random.Next(4)) * step + InBox(noise)).ToList()).ToArray());
        }
        var (nan, inf) = (float.NaN, float.PositiveInfinity);
        Case(new List<Vector3> { new(nan, 0, 0), new(1, 0, 0), new(0, 1, 0), new(0, 0, 0), new(1, 0, 0), new(0, 1, 0) },
            new List<Vector3> { new(inf, 0, 0), new(3e9f, 0, 0), new(0, -inf, 0), new(-3e9f, 0, 0), new(0, -4e6f, 0), new(-0f, 0, -0f) });
        writer.Write(-1);
    });

    private void WritePlanes() => Write("planes.bin", writer =>
    {
        var fitPlane = typeof(CollisionEditorTool).GetMethod("FitPlane", BindingFlags.NonPublic | BindingFlags.Static);
        void Case(IEnumerable<(Vector3 Position, float Weight)> values)
        {
            var points = values.ToList();
            writer.Write(points.Count);
            foreach (var (position, weight) in points)
            {
                Write(writer, position);
                writer.Write(weight);
            }
            object[] arguments = [points, null, null];
            var fits = (bool)fitPlane.Invoke(null, arguments);
            writer.Write(fits);
            if (fits)
            {
                Write(writer, (Vector3)arguments[1]);
                Write(writer, (Vector3)arguments[2]);
            }
        }

        for (var i = 0; i < 90; i++)
        {
            var (offset, u, v) = (InBox(i % 2 * 500), InBox(1), InBox(1));
            var noise = Pick(0, 0, 0.01f, 1);
            Case(Enumerable.Range(0, _random.Next(1, 9)).Select(_ =>
                (offset + u * Range(-3, 3) + v * Range(-3, 3) + InBox(noise), i % 5 == 0 ? 1 : _random.NextSingle())));
        }
        // Along each axis, on a line, at one point, and with odd weights and positions
        for (var axis = 0; axis < 3; axis++)
        {
            Vector3 Turn(float x, float y, float z) => axis switch { 0 => new(x, y, z), 1 => new(z, x, y), _ => new(y, z, x) };
            Case([(Turn(0, 5, 0), 1), (Turn(1, 5, 0), 1), (Turn(0, 5, 1), 1), (Turn(1, 5, 1), 1)]);
            Case([(Turn(0, 0, 0), 1), (Turn(1, 0, 1), 1), (Turn(1, 1, 1), 1), (Turn(0, 1, 0), 1)]);
            Case([(Turn(0, 1, 2), 1), (Turn(1, 1, 2), 1), (Turn(3, 1, 2), 0.5f)]);
            Case([(Turn(0, 0, 0), 1), (Turn(1, 0, 0), 1), (Turn(0, 1, float.NaN), 1)]);
            Case([(Turn(0, 0, 0), 1), (Turn(1, 0, 0), 1), (Turn(0, 1e30f, float.PositiveInfinity), 1)]);
            Case([(Turn(0, 0, 0), 1), (Turn(1e30f, 0, 0), 1), (Turn(0, 1e30f, 0), 1)]);
        }
        Case([]);
        Case(Enumerable.Repeat((new Vector3(3, 4, 5), 1f), 4));
        Case([(new(0, 0, 0), 0), (new(1, 0, 0), 0), (new(0, 1, 0), 0)]);
        Case([(new(0, 0, 0), 2), (new(1, 0, 0), -1), (new(0, 1, 0), 1)]);
        Case([(new(0, 0, 0), 1e-8f), (new(1, 0, 0), 1e-8f), (new(0, 1, 0), 1e-8f)]);
        Case([(new(0, 0, 0), 1), (new(1e-7f, 0, 0), 1), (new(0, 1e-7f, 0), 1)]);
        Case([(new(0, 0, 0), float.NaN), (new(1, 0, 0), 1), (new(0, 1, 0), 1)]);
        writer.Write(-1);
    });

    #endregion

    #region Names

    private void WriteNames()
    {
        static string Try(Func<string> get)
        {
            try
            {
                return get() ?? "(null)";
            }
            catch (Exception e) when (e is ArgumentOutOfRangeException or FormatException)
            {
                return "(error)";
            }
        }

        string[] ids =
        [
            "", "001234", "999999", "00123", "0012345", "001234\n", "001234\n\n", "x01234", "1234B1", "1234b1", "1234C1", "12345B1", "1234B12", "9999b9", "01_0200",
            "1_0200", "01-0200", "01_02000", "٠٠١٢٣٤", "１２３４５６", "1234B１"
        ];
        string[] files =
        [
            "", "h10_00_00_00_001234.hkx.dcx", "l10_00_00_00_001234.HKX", @"m10\h10_00_00_00_001234.hkx", "h10_123456_00_001234.hkx", "h10_00_00_00_0012345.hkx", "001234.hkx",
            "h_123456_654321.hkx", "h0000b0.hkx", "H0000B0.hkx.dcx", "f1000B1A10.hkx", "l1000b1a10.HKX.dcx", "h1000B1A1.hkx", "h1000B1A100.hkx", "x1000B1A10.hkx", "h1000B1A10hkx",
            "h01_0200.hkx.dcx", "L01_0200.hKx", "h01_0200A10.hkx", "h01_020.hkx", "ah01_0200.hkx", "h01_0200.h\u212Ax", "h_１２３４５６.hkx"
        ];
        string[] models = ["", "h", "h001234", "H001234", "001234", "x001234", "h1234b1", "H1234B1", "h01_0200", "h01_0200\n", "h00_0000x", "\u210E001234"];
        string[][] used =
        [
            [], ["000000"], ["001234", "001235", "100000", "junk", "", "001234"], ["899999", "900000", "950000"], ["900000"], ["999999", "000001"], ["001234\n", "000007"],
            ["１２３４５６"], ["0000B0"], ["0000b0", "0001B0", "0005B1", "0006b1", "0006B1", "9999B0"], ["0000B1", "0000B2"], ["8999B3", "0000B3", "0001B3"], ["9500B4"], ["8000B4", "9000B4"], ["01_8000", "01_9000"], ["１234B0", "0001B0"],
            ["01_0200", "01_0201", "02_0000", "10_9000"], ["10_8999", "10_0000", "00_0000"], ["01_0200", "00_0300"], ["10_9999"],
            Enumerable.Range(0, 9000).Select(n => $"{n:D4}B7").ToArray(),
            Enumerable.Range(0, 10000).Select(n => $"05_{n:D4}").ToArray(),
            Enumerable.Range(0, 10000).Select(n => $"{n:D4}B7").ToArray()
        ];
        string[] names = ["h001234", "H001234_0000", "h001234_0001", "h001234_0003", "h1000B1", "h1000B2_0000"];

        _fixtures.Json("collision_geometry/names.json", new
        {
            Ids = ids, Files = files, Models = models,
            // The last ones are too long to list
            Used = used.SkipLast(3).Select(ids => string.Join(',', ids)),
            Names = names,
            // What .NET's regular expressions take for a digit and for each letter
            Digits = Accepted(c => CollisionEditorNaming.For("ER").IsValid($"12345{c}")),
            B = Accepted(c => CollisionEditorNaming.For("DES").IsValid($"1234{c}0")),
            H = Accepted(c => CollisionEditorNaming.For("DES").IdFromFile($"{c}1234B0.hkx") != null),
            A = Accepted(c => CollisionEditorNaming.For("DES").IdFromFile($"h1234B0{c}10.hkx") != null),
            K = Accepted(c => CollisionEditorNaming.For("DES").IdFromFile($"h1234B0.h{c}x") != null),
            X = Accepted(c => CollisionEditorNaming.For("DES").IdFromFile($"h1234B0.hk{c}") != null),
            Games = new[] { "DES", "DS1", "DS1R", "DS2", "DS2S", "DS3", "BB", "SDT", "ER", "AC6", "NR", "DB_NT" }.Select(game =>
            {
                var naming = CollisionEditorNaming.For(game);
                return new
                {
                    Game = game, naming.Example, naming.MaxLength, naming.NoEntityId,
                    Ids = ids.Where(id => id.All(char.IsAscii)).Select(id => string.Join(' ', naming.IsValid(id), naming.Normalize(id), naming.ModelName(id), naming.BodyName("l", id),
                        Try(() => naming.FileName("h", "m10_01_00_00", id)), Try(() => naming.FileName("f", "m", id)), Try(() => naming.FileName("f", "", id)))),
                    Files = files.Select(file => Try(() => naming.IdFromFile(file))),
                    Models = models.Select(model => Try(() => naming.IdFromModel(model))),
                    Suggested = used.Select(ids => Try(() => naming.Suggest(ids))),
                    PartNames = new[] { "h001234", "h1000B1", "h1000B2", "" }.Select(model =>
                        naming.PartName(model, new HashSet<string>(names, StringComparer.OrdinalIgnoreCase), out var instance) + " " + instance)
                };
            })
        });
    }

    private static string Accepted(Func<char, bool> accepts) =>
        string.Concat(Enumerable.Range(0, 0x10000).Where(c => c is < 0xD800 or > 0xDFFF).Select(c => (char)c).Where(accepts));

    #endregion

    #region Models

    private readonly List<object> _models = new();
    private readonly HashSet<string> _modelFiles = new();

    /// <summary>What a model read from the files gives. The files are stored under the names they are read by.</summary>
    private void Model(string container, string asset, bool colorNormalIsNode, bool isRotated, Dictionary<string, byte[]> files)
    {
        object result;
        try
        {
            result = CollisionFlverReader.Read(path => files.GetValueOrDefault(path), container, asset, colorNormalIsNode)?.Meshes.Select(mesh => new
            {
                mesh.Material,
                Corners = Convert.ToHexString(mesh.Corners.SelectMany(v => new[] { v.X, v.Y, v.Z }).SelectMany(BitConverter.GetBytes).ToArray())
            }).ToArray();
        }
        catch (Exception e)
        {
            result = e.GetType().Name;
        }
        foreach (var (name, data) in files)
        {
            if (_modelFiles.Add(name))
                _fixtures.Bytes($"collision_geometry/models/{name}", data);
        }
        _models.Add(new { Container = container, Asset = asset, ColorNormalIsNode = colorNormalIsNode, IsRotated = isRotated, Result = result });
    }

    private void WriteModels()
    {
        // Every version that has something of its own, and both byte orders
        foreach (var version in new[] { 0x2000B, 0x2000C, 0x20013, 0x20014, 0x2001A })
        {
            foreach (var bigEndian in new[] { false, true })
            {
                var name = $"flver2_{version:X}_{(bigEndian ? "be" : "le")}.flver";
                var isRotated = bigEndian && version == 0x20014;
                var files = new Dictionary<string, byte[]> { [name] = Flver2(version, bigEndian, isRotated).Write() };
                Model(name, "", true, isRotated, files);
                Model(name, "", false, isRotated, files);
            }
        }
        foreach (var version in new[] { 0x10, 0x12, 0x14, 0x15 })
        {
            var isRotated = version == 0x14;
            var name = $"flver0_{version:X}.flv";
            Model(name, null, false, isRotated, new() { [name] = Flver0(version, version != 0x12, isRotated).Write() });
        }

        // Which model of a container is read: each has one mesh, whose material is the model's name
        BinderFile Entry(string name, bool compress = false) =>
            new(Binder.FileFlags.Flag1, 1, name, compress ? Named(name).Write(DCX.Type.DCX_DFLT_10000_24_9) : Named(name).Write());
        void Assets(string container, Dictionary<string, byte[]> files, params string[] assets)
        {
            foreach (var asset in assets)
                Model(container, asset, true, false, files);
        }

        BinderFile[] many = [new(Binder.FileFlags.Flag1, 0, "o0100.tpf", new byte[] { 1 }), Entry(@"N:\FRPG\o0100.flver", true), Entry("m24_01_00_00_000100.FLVER"), Entry(@"x/M2000B1A10.flv.dcx", true), Entry("o0100_1.flver")];
        string[] assets = ["O0100", "o0100_1", "m24_01_00_00_000100", "m000100", "2000B1", "m2000b1a10", "o01", "m", "", "h9", null];
        Assets("many.objbnd", new() { ["many.objbnd"] = new BND3 { Version = "07D7R6", Files = [.. many] }.Write() }, assets);
        Assets("many.mapbnd.dcx", new() { ["many.mapbnd.dcx"] = new BND4 { Version = "07D7R6", Files = [.. many] }.Write(DCX.Type.DCX_DFLT_10000_44_9) }, assets);
        Assets("one.bnd", new() { ["one.bnd"] = new BND4 { Version = "07D7R6", Files = [many[0], many[4]] }.Write() }, "o0100_1", "x", "");
        Assets("none.bnd", new() { ["none.bnd"] = new BND4 { Version = "07D7R6", Files = [many[0]] }.Write() }, "o0100");
        Assets("damaged.bnd", new() { ["damaged.bnd"] = new BND4 { Version = "07D7R6", Files = [new(Binder.FileFlags.Flag1, 0, "a.flver", Named("a").Write()[..150]), new(Binder.FileFlags.Flag1, 0, "b.flver", new byte[] { 1, 2, 3 })] }.Write() }, "a", "b");

        new BXF3 { Version = "07D7R6", Files = [.. many] }.Write(out var bhd, out byte[] bdt);
        Assets("ds1.mapbhd", new() { ["ds1.mapbhd"] = bhd, ["ds1.mapbdt"] = bdt }, assets);
        Assets("alone.mapbhd", new() { ["alone.mapbhd"] = bhd }, "o0100");
        new BXF4 { Version = "07D7R6", Files = [.. many] }.Write(out bhd, out bdt);
        Assets("ds2.MAPBHD", new() { ["ds2.MAPBHD"] = bhd, ["ds2.MAPbdt"] = bdt }, assets);

        // Not in a binder, or not a model
        Assets("loose.flver.dcx", new() { ["loose.flver.dcx"] = Named("loose").Write(DCX.Type.DCP_DFLT) }, "");
        Assets("short.flver", new() { ["short.flver"] = "FLVER\0L\0"u8.ToArray() }, "");
        Assets("text.flver", new() { ["text.flver"] = "Not a model"u8.ToArray() }, "");
        Assets("missing.flver", new(), "");
        Assets("", new(), "");
        var outside = Named("outside");
        outside.Meshes[0].FaceSets[0].Indices[2] = 9;
        Assets("outside.flver", new() { ["outside.flver"] = outside.Write() }, "");

        _fixtures.Json("collision_geometry/models.json", _models);
    }

    private FLVER.Node Node(string name, short parent, bool isRotated) => new()
    {
        // The sines and cosines of angles as small as these are the same everywhere: the angle itself, and 1
        Name = name, ParentIndex = parent, Translation = InBox(4), Rotation = InBox(isRotated ? 3 : 2e-4f),
        Scale = _random.Next(3) == 0 ? Vector3.One : new Vector3(Range(0.5f, 2), Range(0.5f, 2), Range(-2, 2))
    };

    private FLVER.Vertex Vertex()
    {
        var vertex = new FLVER.Vertex { Position = InBox(10), Normal = Vector3.UnitY, NormalW = _random.Next(8) };
        for (var i = 0; i < 4; i++)
            vertex.BoneIndices[i] = _random.Next(5);
        return vertex;
    }

    private static FLVER.LayoutMember Member(LayoutType type, LayoutSemantic semantic, int stream = 0) => new(type, semantic, 0, stream);

    /// <summary>A model with nodes in a chain, a loop, and with a parent that doesn't exist; and a mesh for each way to place vertices.</summary>
    private FLVER2 Flver2(int version, bool bigEndian, bool isRotated)
    {
        var model = new FLVER2
        {
            Header = new() { BigEndian = bigEndian, Version = version, Unicode = version > 0x2000C },
            Nodes =
            [
                Node("root", -1, isRotated), Node("child", 0, isRotated), Node("grandchild", 1, isRotated), Node("loop", 4, isRotated), Node("loop back", 3, isRotated),
                Node("orphan", 77, isRotated)
            ],
            Materials = [new() { Name = "hkm_Stone_Wet", MTD = "a.mtd" }, new() { Name = "", MTD = "b.mtd" }, new() { Name = "壁", MTD = "c.mtd" }]
        };
        if (version >= 0x2001A)
            model.Skeletons = new();

        LayoutType[] normals =
        [
            LayoutType.UByte4, LayoutType.Byte4E, LayoutType.Color, LayoutType.Byte4, LayoutType.UByte4Norm, LayoutType.Short4Norm, LayoutType.Float4
        ];
        foreach (var normal in normals)
        {
            foreach (var hasBones in new[] { false, true })
            {
                FLVER2.BufferLayout layout = [Member(LayoutType.Float3, LayoutSemantic.Position), Member(normal, LayoutSemantic.Normal)];
                if (hasBones)
                    layout.Add(Member(LayoutType.UByte4, LayoutSemantic.BoneIndices));
                model.BufferLayouts.Add(layout);
            }
        }
        // The bones in a buffer of their own
        model.BufferLayouts.Add([Member(LayoutType.UByte4, LayoutSemantic.BoneIndices, 1)]);

        for (var i = 0; i < model.BufferLayouts.Count + 7; i++)
        {
            var layout = i < model.BufferLayouts.Count - 1 ? i : _random.Next(model.BufferLayouts.Count - 1);
            var isSplit = i == model.BufferLayouts.Count;
            // A strip that restarts, or triangles, one with a corner twice
            var strip = i % 3 == 0;
            List<int> indices = strip ? [0, 1, 2, 3, 0xFFFF, 4, 5, 0, 0, 1, 2] : [0, 1, 2, 2, 1, 3, 4, 4, 5];
            model.Meshes.Add(new()
            {
                UseBoneWeights = i % 7 == 6, MaterialIndex = i % 4 - (i % 8 == 0 ? 1 : 0), NodeIndex = i % 8 - 1,
                BoneIndices = (i % 5) switch { 0 => [2], 1 => [], 2 => [5, 9, -1, 0], _ => [1, 2, 0] },
                FaceSets = i == 1 ? [] : i == 2
                    ? [new(FLVER2.FaceSet.FSFlags.LodLevel1, false, true, 0, [0, 1, 2]), new(FLVER2.FaceSet.FSFlags.None, strip, true, 0, indices)]
                    : [new(i == 3 ? FLVER2.FaceSet.FSFlags.LodLevel2 : FLVER2.FaceSet.FSFlags.None, strip, true, 0, indices)],
                VertexBuffers = isSplit ? [new(6), new(model.BufferLayouts.Count - 1)] : [new(layout)],
                Vertices = Enumerable.Range(0, 6).Select(_ => Vertex()).ToList()
            });
        }
        return model;
    }

    private FLVER0 Flver0(int version, bool bigEndian, bool isRotated)
    {
        FLVER0.BufferLayout bones = [Member(LayoutType.Float3, LayoutSemantic.Position), Member(LayoutType.UByte4, LayoutSemantic.BoneIndices), Member(LayoutType.Byte4, LayoutSemantic.Normal)];
        FLVER0.BufferLayout rigid = [Member(LayoutType.Float3, LayoutSemantic.Position), Member(LayoutType.UByte4, LayoutSemantic.Normal)];
        var model = new FLVER0
        {
            Header = new() { BigEndian = bigEndian, Version = version, Unicode = true, VertexIndexSize = 16 },
            Nodes = [Node("root", -1, isRotated), Node("child", 0, isRotated), Node("grandchild", 1, isRotated), Node("loop", 3, isRotated)],
            Materials = [new() { Name = "hkm_Stone_Wet", MTD = "a.mtd", Layouts = [bones] }, new() { Name = "", MTD = "b.mtd", Layouts = [rigid] }]
        };
        for (var i = 0; i < 9; i++)
        {
            var mesh = new FLVER0.Mesh
            {
                Dynamic = (byte)(i < 6 ? 0 : i - 6), MaterialIndex = (byte)(i % 2), TriangleStrip = i % 3 == 0, NodeIndex = (short)(i - 1),
                Indices = i == 7 ? [] : [0, 1, 2, 3, 0xFFFF, 4, 5, 0, 1, 1, 2, 9, 3, 4, 5], Vertices = Enumerable.Range(0, 6).Select(_ => Vertex()).ToList()
            };
            short[] table = i % 4 == 0 ? [2, 0, 1, 3] : i % 4 == 2 ? [1, 9, -1, 2] : [];
            table.CopyTo(mesh.BoneIndices, 0);
            model.Meshes.Add(mesh);
        }
        return model;
    }

    private static FLVER2 Named(string name) => new()
    {
        Header = new() { Version = 0x20014 },
        Materials = [new() { Name = Path.GetFileName(name.Replace('\\', '/')), MTD = "" }],
        BufferLayouts = [[Member(LayoutType.Float3, LayoutSemantic.Position)]],
        Meshes =
        [
            new()
            {
                FaceSets = [new(FLVER2.FaceSet.FSFlags.None, false, true, 0, [0, 1, 2])], VertexBuffers = [new(0)], BoneIndices = [],
                Vertices = [new() { Position = Vector3.UnitX }, new() { Position = Vector3.UnitY }, new() { Position = Vector3.UnitZ }]
            }
        ]
    };

    #endregion
}
