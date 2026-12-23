using System.Numerics;
using Havok;
using Havok.Builders;
using Havok.Files;
using StudioCore.Editors.HavokEditor;

namespace Smithbox.Parity;

/// <summary>
/// Compressed meshes as HavokCompressedMeshBuilder makes them, in the shape objects of every SDK; the simple shapes of
/// HavokShapeGenerator; and the collision materials. crates/sb-hkgeom/tests/compressed_mesh_build.rs repeats the builds:
/// meshes are described by a recipe that both sides make the triangles of, and most results are only kept as hashes.
/// </summary>
public sealed class HavokCompressedMeshBuild : IFixtureGenerator
{
    public string Crate => "sb-hkgeom";

    private const string Folder = "compressed_mesh_build";

    private static readonly HavokProfile[] Profiles =
        [HavokProfile.DS2S, HavokProfile.DS3, HavokProfile.BB, HavokProfile.SDT, HavokProfile.ER, HavokProfile.NR, HavokProfile.DB_NT, HavokProfile.AC6];

    private readonly Dictionary<string, byte[]> _hosts = [];
    private readonly List<object> _cases = [];
    private Fixtures _fixtures;

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        foreach (var profile in Profiles)
        {
            _hosts[profile.Game] = Host(profile);
            fixtures.Bytes($"{Folder}/host_{profile.Game.ToLowerInvariant()}.hkx", _hosts[profile.Game]);
        }
        WriteMeshes();
        WritePrimitives();
        WriteMaterials();
    }

    #region Meshes

    /// <summary>What both sides make a mesh from. The kinds are the methods below.</summary>
    private sealed record Recipe
    {
        public string Name;
        public string Kind;
        public int Width, Height;
        /// <summary>The first triangles only, or 0 for all.</summary>
        public int Limit;
        /// <summary>Every so many triangles, one that ends in its second corner, or 0 for none.</summary>
        public int Collapse;
        public float Spacing, Relief;
        public uint Seed;
        /// <summary>The bits of the coordinates, for a mesh that is listed.</summary>
        public uint[] Vertices = [];
        public int[] Indices = [];
        /// <summary>The number of triangles with a material, and of different materials. The rest get the default.</summary>
        public int Materials, MaterialKinds = 1;
        public uint DefaultMaterial;
        public float Radius = 0.015f;
        /// <summary>Whether files are made too: not for NaN, whose sign depends on the processor, nor for huge ones.</summary>
        public bool Files = true;
        /// <summary>The games whose files are kept whole, to see what differs when a hash does.</summary>
        public string[] Whole = [];
    }

    private uint _state;

    /// <summary>24 random bits.</summary>
    private uint Next()
    {
        _state = unchecked(_state * 1664525 + 1013904223);
        return _state >> 8;
    }

    private float Unit() => Next() / 16777216f;

    private void WriteMeshes()
    {
        float nan = float.NaN, inf = float.PositiveInfinity;

        // Lists: small and degenerate
        Add(new Recipe { Name = "triangle", Whole = ["DS3", "BB", "SDT", "ER", "AC6"] }, [1, 2, 3, 4, 2, 3, 1, 2.5f, 7], [0, 1, 2]);
        Add(new Recipe { Name = "square", DefaultMaterial = 429 }, [-1, 0, -1, 1, 0, -1, 1, 0, 1, -1, 0, 1], [0, 1, 2, 0, 2, 3]);
        Add(new Recipe { Name = "same_corner_twice" }, [1, 2, 3, 4, 2, 3, 1, 2.5f, 7], [0, 1, 1, 2, 2, 1, 1, 0, 1]);
        Add(new Recipe { Name = "one_point", Radius = 0 }, [1, 2, 3], [0, 0, 0]);
        Add(new Recipe { Name = "one_point_twice" }, [1, 2, 3, 1, 2, 3], [0, 0, 0, 1, 0, 1]);
        Add(new Recipe { Name = "line", Radius = 0 }, [0, 0, 0, 5, 0, 0, 9, 0, 0], [0, 1, 2, 2, 1, 0]);
        Add(new Recipe { Name = "negative_zero", Radius = 0 }, [-0f, 0, -0f, 0, -0f, 1, 1, -0f, 0, -0f, -0f, -0f], [0, 1, 2, 3, 2, 1, 3, 0, 1]);
        // A wall as high as it is long: the extents of Y and Z are equal, and it is sorted by Y first
        Add(new Recipe { Name = "square_wall" }, [0, 0, 0, 0, 1, 0, 0, 2, 0, 0, 0, 1, 0, 1, 1, 0, 2, 1, 0, 0, 2, 0, 1, 2, 0, 2, 2], [0, 1, 3, 1, 4, 3, 1, 2, 4, 2, 5, 4, 3, 4, 6, 4, 7, 6, 4, 5, 7, 5, 8, 7]);
        Add(new Recipe { Name = "unused_vertices" }, [900, 900, 900, 0, 0, 0, 1, 0, 0, 0, 1, 0, -900, nan, 0], [1, 2, 3]);
        Add(new Recipe { Name = "not_a_number", Files = false }, [0, 0, 0, 1, 0, 0, 0, nan, 1, 1, 1, 1, 2, 3, 4], [0, 1, 2, 1, 2, 3, 0, 1, 3, 3, 0, 4, 1, 3, 4, 2, 2, 4]);
        // Of a kind that decides the order: Z is the axis that is sorted by when an extent isn't a number
        Add(new Recipe { Name = "not_a_number_in_z", Files = false }, [0, 0, 5, 1, 0, 4, 0, 1, 3, 1, 1, 2, 2, 3, nan, 7, 0, 1], [0, 1, 2, 1, 2, 4, 0, 1, 3, 3, 4, 5, 1, 3, 5, 2, 3, 5]);
        Add(new Recipe { Name = "infinite", Files = false }, [0, 0, 0, inf, 0, 0, 0, -inf, 1, 1, 1, 1, 2, 3, 4], [0, 1, 2, 1, 2, 3, 0, 1, 3, 3, 0, 4, 1, 3, 4, 2, 2, 4]);
        Add(new Recipe { Name = "largest", Files = false }, [0, 0, 0, float.MaxValue, 0, 0, 0, float.MinValue, 1, 1, 1, 1], [0, 1, 2, 1, 2, 3]);

        // Around the largest step that packed vertices may have
        Add(new Recipe { Name = "just_packed" }, [0, 0, 0, 40.94f, 0, 0, 0, 40.9f, 20.46f], [0, 1, 2]);
        Add(new Recipe { Name = "just_shared" }, [0, 0, 0, 40.95f, 0, 0, 0, 40.9f, 20.46f], [0, 1, 2]);

        // What C# refuses
        Add(new Recipe { Name = "no_triangles" }, [1, 2, 3], []);
        Add(new Recipe { Name = "two_indices" }, [1, 2, 3], [0, 0]);
        Add(new Recipe { Name = "index_past_end" }, [1, 2, 3, 4, 5, 6], [0, 1, 2]);
        Add(new Recipe { Name = "negative_index" }, [1, 2, 3, 4, 5, 6], [0, 1, -1]);

        // Grids: their triangles share vertices
        var grid = new Recipe { Kind = "Grid", Width = 8, Height = 8, Spacing = 1, Relief = 2, Seed = 1 };
        Add(grid with { Name = "section_full", Limit = 127 });
        Add(grid with { Name = "section_split", Limit = 128, Whole = ["DS3", "SDT", "ER"], Materials = 128, MaterialKinds = 3 });
        Add(grid with { Name = "flat", Relief = 0 });
        Add(grid with { Name = "flat_no_radius", Relief = 0, Radius = 0 });
        Add(grid with { Name = "wide_radius", Radius = 5 });
        Add(grid with { Name = "negative_radius", Radius = -0.25f });
        Add(grid with { Name = "tiny", Spacing = 1e-6f, Relief = 1e-7f, Radius = 0 });
        Add(grid with { Name = "materials_for_some", Materials = 50, MaterialKinds = 7, DefaultMaterial = 3 });
        Add(grid with { Name = "material_each", Width = 20, Materials = 320, MaterialKinds = 100000, DefaultMaterial = uint.MaxValue });
        Add(grid with { Name = "sections", Width = 40, Height = 40, Spacing = 0.7f, Relief = 9, Seed = 2, Materials = 3200, MaterialKinds = 32 });
        Add(grid with { Name = "strip", Width = 700, Height = 1, Spacing = 0.31f, Relief = 1, Seed = 3 });
        // Too large to pack: every vertex is shared. A little smaller, some sections are and some aren't
        Add(grid with { Name = "large", Width = 24, Height = 24, Spacing = 50, Relief = 30, Seed = 4, Collapse = 10 });
        Add(grid with { Name = "half_packed", Width = 30, Height = 30, Spacing = 2.5f, Relief = 24, Seed = 5 });
        // One more vertex than a compressed mesh can share
        Add(grid with { Name = "shared_full", Width = 255, Height = 255, Spacing = 90, Relief = 30, Seed = 6, Files = false });
        Add(grid with { Name = "shared_too_many", Width = 256, Height = 255, Spacing = 90, Relief = 30, Seed = 6, Files = false });

        // Loose triangles: sections run out of vertices before they do of primitives
        var loose = new Recipe { Kind = "Loose", Spacing = 15, Relief = 2, Seed = 7 };
        Add(loose with { Name = "vertices_full", Width = 85 });
        Add(loose with { Name = "vertices_split", Width = 86 });
        Add(loose with { Name = "loose", Width = 1500, Spacing = 50, Relief = 3, Materials = 700, MaterialKinds = 5 });
        Add(loose with { Name = "far", Width = 600, Spacing = 2e6f, Relief = 300 });
        // The same few triangles again and again, so the order of equal ones decides
        Add(new Recipe { Name = "duplicates", Kind = "Repeated", Width = 7, Height = 60, Spacing = 5, Relief = 3, Seed = 8 });
        Add(new Recipe { Name = "one_triangle_repeated", Kind = "Repeated", Width = 1, Height = 300, Spacing = 5, Relief = 3, Seed = 9 });

        _fixtures.Json($"{Folder}/meshes.json", _cases);
    }

    private void Add(Recipe recipe, float[] vertices = null, int[] indices = null)
    {
        if (vertices != null) recipe = recipe with { Kind = "Listed", Vertices = vertices.Select(BitConverter.SingleToUInt32Bits).ToArray(), Indices = indices };
        _state = recipe.Seed;
        var points = new List<Vector3>();
        var corners = new List<int>();
        switch (recipe.Kind)
        {
            case "Listed":
                for (var i = 0; i < vertices.Length; i += 3) points.Add(new Vector3(vertices[i], vertices[i + 1], vertices[i + 2]));
                corners.AddRange(indices);
                break;
            case "Grid":
                var row = recipe.Width + 1;
                for (var z = 0; z <= recipe.Height; z++)
                    for (var x = 0; x < row; x++)
                        points.Add(new Vector3(x * recipe.Spacing, Unit() * recipe.Relief, z * recipe.Spacing));
                for (var z = 0; z < recipe.Height; z++)
                    for (var x = 0; x < recipe.Width; x++)
                    {
                        var a = z * row + x;
                        corners.AddRange([a, a + 1, a + row, a + 1, a + row + 1, a + row]);
                    }
                break;
            case "Loose":
                for (var t = 0; t < recipe.Width; t++) LooseTriangle(recipe, points);
                corners.AddRange(Enumerable.Range(0, points.Count));
                break;
            case "Repeated":
                for (var t = 0; t < recipe.Width; t++) LooseTriangle(recipe, points);
                for (var i = 0; i < recipe.Height; i++) corners.AddRange(Enumerable.Range(0, points.Count));
                break;
        }
        for (var t = recipe.Collapse - 1; t >= 0 && t < corners.Count / 3; t += recipe.Collapse) corners[t * 3 + 2] = corners[t * 3 + 1];
        if (recipe.Limit > 0) corners.RemoveRange(recipe.Limit * 3, corners.Count - recipe.Limit * 3);

        List<uint> materials = null;
        if (recipe.Materials > 0) materials = Enumerable.Range(0, recipe.Materials).Select(_ => Next() % (uint)recipe.MaterialKinds).ToList();

        object result;
        try
        {
            var build = HavokCompressedMeshBuilder.Build(points, corners, materials, recipe.DefaultMaterial, recipe.Radius);
            var digest = new Digest();
            digest.Add(build);
            result = new
            {
                Sections = build.Sections.Count,
                Primitives = build.Primitives.Count,
                PackedVertices = build.PackedVertices.Count,
                SharedVertices = build.SharedVertices.Count,
                SharedIndices = build.SharedVerticesIndex.Count,
                SimdNodes = build.SimdNodes.Count,
                Materials = build.MaterialGroups.Count,
                build.BitsPerKey,
                build.MaxKeyValue,
                Digest = digest.ToString(),
                Files = recipe.Files ? Profiles.ToDictionary(p => p.Game, p => WriteFile(recipe, p, build)) : null
            };
        }
        catch (Exception e) when (e is ArgumentException or InvalidOperationException)
        {
            result = new { Error = e.GetType().Name };
        }
        Console.WriteLine($"{recipe.Name}: {points.Count} vertices, {corners.Count / 3} triangles");
        _cases.Add(new { Recipe = recipe, Result = result });
    }

    private void LooseTriangle(Recipe recipe, List<Vector3> points)
    {
        Vector3 Point(float range) => new((Unit() - 0.5f) * range, (Unit() - 0.5f) * range, (Unit() - 0.5f) * range);
        var centre = Point(recipe.Spacing);
        for (var i = 0; i < 3; i++) points.Add(centre + Point(recipe.Relief));
    }

    #endregion

    #region Files

    /// <summary>A file of a physics scene with one body, which has no shape yet.</summary>
    private static byte[] Host(HavokProfile profile)
    {
        var set = HavokFile.ClassSetFor(profile);
        dynamic New(string identity) => set.Instantiate(set.Registry.GetType(identity)).Object;
        dynamic Add(dynamic list)
        {
            dynamic item = Activator.CreateInstance(((object)list).GetType().GetGenericArguments()[0]);
            list.Add(item);
            return item;
        }

        var system = New("hknpPhysicsSystemData");
        var body = Add(system.m_bodyCinfos);
        body.m_name = "body";
        body.m_position = new Vector4(1, 2, 3, 0);
        body.m_orientation = Quaternion.Identity;
        var scene = New("hknpPhysicsSceneData");
        scene.m_systemDatas.Add(system);
        var root = New("hkRootLevelContainer");
        var variant = Add(root.m_namedVariants);
        variant.m_name = "Physics Scene Data";
        variant.m_className = "hknpPhysicsSceneData";
        variant.m_variant = scene;
        return profile.DefaultContainer == HavokContainer.Tagfile
            ? new Havok.Formats.Tagfile.HavokTagfileSerializer(set, HavokFile.DialectFor(profile.Sdk)).Write((object)root)
            : new Havok.Formats.Packfile.HavokPackfileSerializer(set).Write((object)root);
    }

    /// <summary>The shape object, by class set as CollisionEditorShapes.BuildShape does.</summary>
    private static object Shape(HavokProfile profile, HavokCompressedMeshBuilder.Result build) => profile.Sdk switch
    {
        HavokSdk.Hk2014 => HavokCompressedMeshGenerator_hk2014.ToShape(build,
            (profile == HavokProfile.BB ? HavokCompressedMeshGenerator_hk2014.Variant.BB : HavokCompressedMeshGenerator_hk2014.Variant.DS3).Flags),
        HavokSdk.Hk2016 => Havok.hk2016.Builders.CollisionShapeBuilder.ToShape(build),
        HavokSdk.Hk2018 => Havok.hk2018.Builders.CollisionShapeBuilder.ToShape(build),
        _ => Havok.hk2019.Builders.CollisionShapeBuilder.ToShape(build)
    };

    /// <summary>The host with the mesh as its body's shape. Gives the hash of the file.</summary>
    private string WriteFile(Recipe recipe, HavokProfile profile, HavokCompressedMeshBuilder.Result build)
    {
        var document = HavokFile.Read(_hosts[profile.Game], profile);
        dynamic root = document.Root;
        root.m_namedVariants[0].m_variant.m_systemDatas[0].m_bodyCinfos[0].m_shape = (dynamic)Shape(profile, build);
        var data = HavokFile.Write(document);
        if (recipe.Whole.Contains(profile.Game)) _fixtures.Bytes($"{Folder}/{recipe.Name}_{profile.Game.ToLowerInvariant()}.hkx", data);
        var digest = new Digest();
        digest.Add(data);
        return digest.ToString();
    }

    /// <summary>FNV-1a of 64 bits, over little-endian values. Every NaN counts as the same one.</summary>
    private sealed class Digest
    {
        private ulong _hash = 14695981039346656037;

        public override string ToString() => _hash.ToString("x16");

        public void Add(ReadOnlySpan<byte> bytes)
        {
            foreach (var b in bytes) _hash = unchecked((_hash ^ b) * 1099511628211);
        }

        private void Add(ulong value) => Add(BitConverter.GetBytes(value));

        private void Add(float value) => Add(float.IsNaN(value) ? 0x7FC00000u : BitConverter.SingleToUInt32Bits(value));

        private void Add(Vector3 v)
        {
            Add(v.X);
            Add(v.Y);
            Add(v.Z);
        }

        private void AddAll<T>(IReadOnlyCollection<T> items, Action<T> add)
        {
            Add((ulong)items.Count);
            foreach (var item in items) add(item);
        }

        public void Add(HavokCompressedMeshBuilder.Result build)
        {
            Add(build.ConvexRadius);
            Add(build.DomainMin);
            Add(build.DomainMax);
            AddAll(build.Sections, s =>
            {
                foreach (var parameter in s.CodecParms) Add(parameter);
                foreach (var value in new[] { s.FirstPackedVertexIndex, s.FirstSharedVertexIndex, s.FirstPrimitiveIndex, s.FirstDataRunIndex, s.NumPackedVertices, s.NumPrimitives, s.LeafIndex }) Add(value);
                Add(s.DomainMin);
                Add(s.DomainMax);
                AddAll(s.Nodes, n => Add([n.X, n.Y, n.Z, n.Data]));
            });
            AddAll(build.Primitives, p => Add(p));
            AddAll(build.PackedVertices, v => Add(v));
            AddAll(build.SharedVertices, v => Add(v));
            AddAll(build.SharedVerticesIndex, v => Add(v));
            AddAll(build.TreeNodes, n => Add([n.X, n.Y, n.Z, n.HiData, n.LoData]));
            AddAll(build.SimdNodes, n =>
            {
                Add(n.IsLeaf ? 1ul : 0);
                foreach (var v in n.Min) Add(v);
                foreach (var v in n.Max) Add(v);
                foreach (var d in n.Data) Add(d);
            });
            Add((ulong)build.NumPrimitiveKeys);
            Add((ulong)build.BitsPerKey);
            Add(build.MaxKeyValue);
            AddAll(build.TriangleKeys, k => Add(k));
            AddAll(Enumerable.Range(0, build.TriangleKeys.Length).ToList(), t => Add(build.StoredKey(t)));
            AddAll(build.MaterialGroups, g =>
            {
                Add(g.MaterialId);
                Add((ulong)g.VertexCount);
            });
            AddAll(build.TriangleParams, t =>
            {
                foreach (var value in new[] { t.MaterialGroupIndex, t.TriangleIndex, t.VertexA, t.VertexB, t.VertexC }) Add(value);
            });
        }
    }

    #endregion

    #region Simple shapes and materials

    private void WritePrimitives()
    {
        var results = new List<object>();
        void Add(string shape, float size, float length, int segments, Func<(List<Vector3>, List<int>)> make)
        {
            uint[] vertices = null;
            List<int> indices = null, flipped = null;
            try
            {
                var (points, corners) = make();
                vertices = points.SelectMany(p => new[] { p.X, p.Y, p.Z }).Select(BitConverter.SingleToUInt32Bits).ToArray();
                indices = [.. corners];
                HavokShapeGenerator.FlipTriangleWinding(corners);
                flipped = corners;
            }
            catch (ArgumentOutOfRangeException) { }
            results.Add(new { Shape = shape, Size = size, Length = length, Segments = segments, Vertices = vertices, Indices = indices, Flipped = flipped });
        }

        foreach (var (width, length) in new[] { (1f, 1f), (3.3f, 0.1f), (1e6f, 7), (0, 1), (1, 0), (-2, 1), (1, -0.5f) })
            Add("Square", width, length, 0, () => HavokShapeGenerator.GenerateSquare(width, length));
        foreach (var size in new[] { 1, 0.37f, 512, 0, -1 })
            Add("Triangle", size, 0, 0, () => HavokShapeGenerator.GenerateTriangle(size));
        foreach (var (radius, segments) in new[] { (1f, 24), (2.7f, 3), (55, 7), (1, 2), (1, 0), (0, 24), (-1, 24) })
            Add("Circle", radius, 0, segments, () => HavokShapeGenerator.GenerateCircle(radius, segments));
        foreach (var (radius, segments) in new[] { (1f, 24), (2.7f, 1), (55, 7), (1, 0), (0, 24), (-1, 24) })
            Add("SemiCircle", radius, 0, segments, () => HavokShapeGenerator.GenerateSemiCircle(radius, segments));
        _fixtures.Json($"{Folder}/primitives.json", results);
    }

    private void WriteMaterials()
    {
        // The names are ASCII, and no other character equals one of theirs when case is ignored
        for (var c = 128; c < 65536; c++)
        {
            for (var a = 0; a < 128; a++)
            {
                if (string.Equals(((char)c).ToString(), ((char)a).ToString(), StringComparison.OrdinalIgnoreCase))
                    throw new InvalidDataException($"U+{c:X4} equals {(char)a} when case is ignored.");
            }
        }

        string[] names =
        [
            null, "", "hkm_", "hkm_Stone", "HKM_stone", "hkm_Stone_", "hkm_Stone_Safe1", "hkm_STONE_sLIDE2", "hkm_Stone_Safe4", "hkm_Stone_Safe1_Slide1",
            "hkm_Without_Slide1", "hkm_Dummy", "hkm__Safe1", "hkm_Stone ", " hkm_Stone", "hkm-Stone", "hkmStone", "Stone", "hkm_GodGraveNet_Safe3", "hk", "é", "hkmé_Stone", "hkm_Stoné", "hkm_Stone_é"
        ];
        _fixtures.Json($"{Folder}/materials.json", new
        {
            HavokCollisionMaterials.Names,
            HavokCollisionMaterials.Properties,
            Parsed = names.Select(name => new { Name = name, Id = HavokCollisionMaterials.TryParse(name, out var id) ? (uint?)id : null })
        });
    }

    #endregion
}
