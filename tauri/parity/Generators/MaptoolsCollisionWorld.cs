using System.Numerics;
using StudioCore.Editors.MapEditor;
using Reader = StudioCore.Editors.MapEditor.FirstPersonCollisionReader;

namespace Smithbox.Parity;

/// <summary>Reference collision readers, BVH, capsule contacts and fixed-step walks.</summary>
public sealed class MaptoolsCollisionWorld : IFixtureGenerator
{
    public string Crate => "sb-collision";

    public void Generate(Fixtures fixtures)
    {
        var meshes = new List<object>();
        foreach (var game in new[] { "DES", "DS1", "DS1R", "DS2", "DS2S", "DS3", "BB", "SDT", "ER", "AC6" })
        {
            var name = game.ToLowerInvariant();
            var folder = Reader.IsLegacy(game) || game.StartsWith("DS2") ? "../../../sb-hkgeom/tests/fixtures/mopp_build" : "shapes";
            var bytes = File.ReadAllBytes(Path.Join(fixtures.Directory, folder, name + ".hkx"));
            var mesh = (FirstPersonTriangles)Reader.TrianglesOf(bytes, Havok.HavokProfile.FromGame(game), null, name, Console.Error.WriteLine);
            var (container, entry) = Reader.MapCollisionSource(game, "m10_01_02_00", "h0042", "l");
            meshes.Add(new { game, container, entry, Count = mesh.Count / 3, Points = Points(mesh), Materials = Words(mesh.Materials) });
        }
        var world = new FirstPersonCollisionSet();
        var tree = new FirstPersonTriangleTree(Terrain());
        world.Add(new() { Kind = FirstPersonMeshKind.Map, PartName = "floor", Tree = tree });
        var offset = Matrix4x4.CreateTranslation(1, 0.25f, -2);
        world.Add(new() { Kind = FirstPersonMeshKind.Asset, PartName = "steps", Tree = new(Reader.Place(Steps(), offset)) });
        var capsule = new FirstPersonCapsule(0.3f, 1.7f);
        var queries = new List<object>();
        foreach (var origin in new Vector3[] { new(-4, 4, 2), new(1.5f, 2, -1), new(6, -1, 0), new(0, 3, 0), new(3, 2, 2), new(8, 3, -3) })
        {
            var direction = origin.Y > 0 ? new Vector3(0, -2, 0.25f) : Vector3.UnitY;
            if (!world.RayCast(origin, direction, 24f, out var hit)) throw new Exception("query missed");
            var found = FirstPersonController.FindStandingSpot(world, capsule, FirstPersonMoveSettings.Default,
                origin, direction, 24f, out var feet, out _);
            var probe = hit.Point - new Vector3(0, 0.125f, 0);
            var overlaps = capsule.Overlaps(world, probe, 0.02f, out var deepest);
            var resolved = capsule.Depenetrate(world, ref probe, 0.02f);
            var indices = new List<int>();
            tree.Overlap(hit.Point - Vector3.One, hit.Point + Vector3.One, indices);
            queries.Add(new { origin, direction, hit.Mesh.PartName, hit.Triangle, hit.Distance, hit.Normal, hit.Point, hit.Material,
                found, feet, overlaps, deepest, resolved, probe, indices });
        }
        var walks = new List<object>();
        for (int i = 0; i < 5; i++) walks.Add(Walk(world, capsule, i));
        fixtures.Json("world/collision.json", new { meshes, tree.TriangleCount, tree.NodeCountUsed, tree.MemoryBytes, Depth = tree.Depth(),
            Points = Points(tree.Corners), Materials = Words(tree.Materials), queries, walks });
    }

    private static object Walk(FirstPersonCollisionSet world, FirstPersonCapsule capsule, int i)
    {
        var controller = new FirstPersonController(capsule, FirstPersonMoveSettings.Default) { KillHeight = -4 };
        controller.Reset(new(-2, 0.1f, i - 1));
        var frames = new List<object>();
        var state = new List<uint>();
        void Vector(Vector3 v)
        {
            state.Add(BitConverter.SingleToUInt32Bits(v.X));
            state.Add(BitConverter.SingleToUInt32Bits(v.Y));
            state.Add(BitConverter.SingleToUInt32Bits(v.Z));
        }
        for (int frame = 0; frame < 300; frame++)
        {
            if (i == 3 && frame is 80 or 110) controller.SetNoclip(world, frame == 80);
            if (i == 4 && frame == 170) controller.Teleport(new(9, 2, 3));
            controller.Update(world, new()
            {
                Move = frame < 190 ? Vector3.UnitX : new(-1, 0, -0.3f),
                Run = i == 4 || frame is > 110 and < 160,
                Jump = i > 0 && frame is 55 or 93 or 182,
                Fly = Vector3.UnitX,
                Rise = frame < 92,
            }, frame == 100 ? 0.2f : i == 2 ? 1f / 72f : 1f / 60f);
            Vector(controller.Feet);
            Vector(controller.InterpolatedFeet);
            Vector(controller.Velocity);
            Vector(controller.GroundNormal);
            state.Add(controller.GroundMaterial);
            state.Add((uint)controller.StepCount);
            state.Add((uint)controller.StepUps);
            state.Add((controller.Grounded ? 1u : 0u) | (controller.Noclip ? 2u : 0u) | (controller.FellOut ? 4u : 0u));
            if (frame % 30 == 29)
            {
                frames.Add(new { frame, controller.Feet, controller.StepUps, Hash = Words(state) });
                state.Clear();
            }
        }
        return frames;
    }

    private static FirstPersonTriangles Terrain()
    {
        var mesh = new FirstPersonTriangles();
        for (int x = -6; x < 10; x++)
        for (int z = -5; z < 5; z++)
        {
            float Y(int n) => Math.Clamp(n - 4, 0, 2) * 0.5f;
            Quad(mesh, new(x, Y(x), z), new(x, Y(x), z + 1), new(x + 1, Y(x + 1), z + 1), new(x + 1, Y(x + 1), z),
                x is 4 or 5 && z >= 1 ? 452u : (uint)(20 + z));
        }
        Quad(mesh, new(7, 1, -5), new(7, 5, -5), new(7, 5, 2), new(7, 1, 2), 604);
        mesh.Add(default, default, default, 792);
        mesh.Add(new Vector3(float.NaN), Vector3.Zero, Vector3.One, 9);
        return mesh;
    }

    private static FirstPersonTriangles Steps()
    {
        var mesh = new FirstPersonTriangles();
        for (int i = 0; i < 3; i++)
        {
            var y = 0.25f * i;
            Quad(mesh, new(i, y, 0), new(i, y, 3), new(i + 1, y, 3), new(i + 1, y, 0), 283);
            Quad(mesh, new(i, y, 0), new(i, y - 0.25f, 0), new(i, y - 0.25f, 3), new(i, y, 3), 174);
        }
        return mesh;
    }

    private static void Quad(FirstPersonTriangles mesh, Vector3 a, Vector3 b, Vector3 c, Vector3 d, uint material)
    {
        mesh.Add(a, b, c, material);
        mesh.Add(a, c, d, material);
    }

    private static string Points(IEnumerable<Vector3> points)
        => Words(points.SelectMany(p => new[] { p.X, p.Y, p.Z }).Select(BitConverter.SingleToUInt32Bits));

    private static string Words(IEnumerable<uint> words)
    {
        ulong hash = 0xcbf29ce484222325;
        foreach (var word in words)
        for (int shift = 0; shift < 32; shift += 8)
            hash = unchecked((hash ^ (byte)(word >> shift)) * 0x100000001b3);
        return hash.ToString("x16");
    }
}
