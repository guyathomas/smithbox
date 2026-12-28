using System.Numerics;
using System.Reflection;
using System.Runtime.InteropServices;
using Smithbox.Parity;
using StudioCore.Editors.MapEditor;

namespace Smithbox.ParityApp.MaptoolsCollisionWorld;

/// <summary>
/// What the first person mode finds and how it walks in made worlds, and the triangles it takes out of collision files.
/// crates/ed-maptools/tests/collision_world.rs reads the files. Floats are written as their bytes, results as hashes of them.
/// </summary>
public sealed class MaptoolsCollisionWorld : IFixtureGenerator
{
    public string Crate => "ed-maptools";

    private Random _random;

    public void Generate(Fixtures fixtures)
    {
        for (var i = 0; i < 6; i++)
        {
            _random = new Random(20261228 + i);
            fixtures.Json($"collision_world/world_{i}.json", World(i));
        }
        fixtures.Json("collision_world/files.json", Files());
    }

    ///------------------------------------------------------------
    /// Hashes
    ///------------------------------------------------------------
    private sealed class Hash
    {
        private uint _value = 2166136261;

        public Hash Add(uint value)
        {
            for (var i = 0; i < 4; i++)
                _value = (_value ^ (value >> i * 8 & 0xFF)) * 16777619;
            return this;
        }

        public Hash Add(int value) => Add((uint)value);
        public Hash Add(bool value) => Add(value ? 1u : 0u);
        // Both zeros are the same place
        public Hash Add(float value) => Add(BitConverter.SingleToUInt32Bits(value == 0 ? 0 : value));
        public Hash Add(Vector3 value) => Add(value.X).Add(value.Y).Add(value.Z);
        public override string ToString() => _value.ToString("x8");
    }

    private static string Bytes(IEnumerable<float> values) => Convert.ToBase64String(MemoryMarshal.AsBytes<float>(values.ToArray()));
    private static string Bytes(IEnumerable<Vector3> values) => Bytes(values.SelectMany(v => new[] { v.X, v.Y, v.Z }));

    ///------------------------------------------------------------
    /// Worlds
    ///------------------------------------------------------------
    private float Next(float low, float high) => low + (float)_random.NextDouble() * (high - low);
    private Vector3 Point(Vector3 low, Vector3 high) => new(Next(low.X, high.X), Next(low.Y, high.Y), Next(low.Z, high.Z));

    private static readonly uint[] Materials = [0, 100, 401, 512, 1450, 2500, uint.MaxValue];

    private FirstPersonTriangles Mesh(Vector3[] corners, int[] faces, bool withMaterials)
    {
        var mesh = new FirstPersonTriangles();
        for (var i = 0; i < faces.Length; i += 3)
        {
            var (a, b, c) = (corners[faces[i]], corners[faces[i + 1]], corners[faces[i + 2]]);
            if (_random.Next(2) == 0)
                (b, c) = (c, b);
            mesh.Add(a, b, c, withMaterials ? Materials[_random.Next(Materials.Length)] : FirstPersonTriangles.NoMaterial);
        }
        return mesh;
    }

    private static readonly int[] BoxFaces = [0, 1, 2, 2, 1, 3, 4, 6, 5, 5, 6, 7, 0, 4, 1, 1, 4, 5, 2, 3, 6, 6, 3, 7, 0, 2, 4, 4, 2, 6, 1, 5, 3, 3, 5, 7];

    private FirstPersonTriangles Box(Vector3 center, Vector3 half, Quaternion turn, bool withMaterials)
    {
        var corners = Enumerable.Range(0, 8)
            .Select(i => center + Vector3.Transform(half * new Vector3((i & 1) == 0 ? -1 : 1, (i & 2) == 0 ? -1 : 1, (i & 4) == 0 ? -1 : 1), turn));
        return Mesh(corners.ToArray(), BoxFaces, withMaterials);
    }

    private FirstPersonTriangles Ground(float size, int cells, float height, bool withMaterials)
    {
        var corners = new List<Vector3>();
        for (var z = 0; z <= cells; z++)
        for (var x = 0; x <= cells; x++)
            corners.Add(new Vector3((x / (float)cells - 0.5f) * size, Next(0, height), (z / (float)cells - 0.5f) * size));
        var faces = new List<int>();
        for (var z = 0; z < cells; z++)
        for (var x = 0; x < cells; x++)
        {
            var i = z * (cells + 1) + x;
            faces.AddRange([i, i + 1, i + cells + 1, i + 1, i + cells + 2, i + cells + 1]);
        }
        return Mesh(corners.ToArray(), faces.ToArray(), withMaterials);
    }

    private List<FirstPersonTriangles> Meshes(int kind)
    {
        // Two worlds without materials, where every slope that isn't too steep holds
        var withMaterials = kind % 3 != 0;
        var meshes = new List<FirstPersonTriangles> { Ground(40, kind < 2 ? 1 : 16, kind < 2 ? 0 : 0.5f * kind, withMaterials) };
        // Stairs, of steps that can be climbed and some that can't
        for (var stairs = 0; stairs < 4; stairs++)
        {
            var (at, yaw) = (Point(new(-14, 0, -14), new(14, 0.2f, 14)), Quaternion.CreateFromYawPitchRoll(Next(0, 6.3f), 0, 0));
            var rise = Next(0.15f, 0.55f);
            for (var step = 1; step <= 8; step++)
            {
                var half = new Vector3(1.2f, rise * step / 2, 0.2f);
                meshes.Add(Box(at + Vector3.Transform(new Vector3(0, half.Y, step * 0.4f), yaw), half, yaw, withMaterials));
            }
        }
        // Boxes that lie anywhere: walls, ramps and ceilings
        for (var i = 0; i < 25; i++)
        {
            var turn = Quaternion.CreateFromYawPitchRoll(Next(0, 6.3f), i % 2 == 0 ? 0 : Next(-1.2f, 1.2f), 0);
            meshes.Add(Box(Point(new(-18, 0, -18), new(18, 3, 18)), Point(new(0.1f, 0.05f, 0.1f), new(3, 2, 3)), turn, withMaterials));
        }
        // Many triangles without an order, some of which aren't any
        var soup = new FirstPersonTriangles();
        for (var i = 0; i < 200; i++)
        {
            var a = Point(new(-15, 0, -15), new(15, 6, 15));
            var b = i % 20 == 0 ? a : a + Point(new(-1), new(1));
            var c = i % 50 == 1 ? new Vector3(float.NaN) : i % 9 == 0 ? a + (b - a) * 2 : a + Point(new(-1), new(1));
            soup.Add(a, b, c, Materials[_random.Next(Materials.Length)]);
        }
        meshes.Add(soup);
        // All centres in one place
        var fan = new FirstPersonTriangles();
        for (var i = 0; i < 20; i++)
        {
            var (a, b) = (Point(new(-1), new(1)), Point(new(-1), new(1)));
            fan.Add(new Vector3(5, 2, 5) + a, new Vector3(5, 2, 5) + b, new Vector3(5, 2, 5) - a - b, 100);
        }
        meshes.Add(fan);
        return meshes;
    }

    private object World(int kind)
    {
        var set = new FirstPersonCollisionSet();
        var meshes = Meshes(kind);
        foreach (var mesh in meshes)
            set.Add(new FirstPersonMesh { Tree = new FirstPersonTriangleTree(mesh) });
        var settings = new FirstPersonMoveSettings[]
        {
            FirstPersonMoveSettings.Default,
            FirstPersonMoveSettings.Default with { SlideNotStandable = false, MaxSlopeCos = MathF.Cos(1.2f), StepHeight = 0.6f },
            FirstPersonMoveSettings.Default with { RunSpeed = 20, Gravity = 9.8f, JumpHeight = 3, MaxFallSpeed = 12, AirAcceleration = 40 },
        };
        return new
        {
            Meshes = meshes.Select(mesh => new { Points = Bytes(mesh), Materials = string.Join(' ', mesh.Materials.Select(material => (int)material)) }),
            Trees = set.Meshes.Select(mesh => Tree(mesh.Tree)),
            Rays = Rays(set),
            Contacts = Contacts(set),
            Spots = Spots(set, settings),
            Walks = Enumerable.Range(0, 9).Select(i => Walk(set, settings[i % 3], i)).ToList()
        };
    }

    private static string Tree(FirstPersonTriangleTree tree)
    {
        var hash = new Hash().Add(tree.TriangleCount).Add(tree.NodeCountUsed).Add(tree.Min).Add(tree.Max);
        foreach (var corner in tree.Corners)
            hash.Add(corner);
        for (var i = 0; i < tree.TriangleCount; i++)
            hash.Add(tree.Material(i)).Add(tree.Normal(i));
        return hash.ToString();
    }

    private static Hash Add(Hash hash, FirstPersonCollisionSet set, FirstPersonHit hit)
        => hash.Add(set.Meshes.IndexOf(hit.Mesh)).Add(hit.Triangle).Add(hit.Distance).Add(hit.Point).Add(hit.Normal).Add(hit.Material);

    private object Rays(FirstPersonCollisionSet set)
    {
        var rays = new List<Vector3>();
        var results = new List<string>();
        for (var i = 0; i < 250; i++)
        {
            var origin = Point(new(-20, 0, -20), new(20, 6, 20));
            // Many straight down, and some along an axis on the side of a box
            var direction = i % 3 == 0 ? new Vector3(0, -1, 0) : i % 10 == 1 ? new Vector3(0, 0, 2) : Point(new(-1), new(1));
            if (i % 10 == 1)
                origin.X = set.Meshes[_random.Next(set.Meshes.Count)].Tree.Min.X;
            var reach = Next(1, 60);
            rays.AddRange([origin, direction, new Vector3(reach, 0, 0)]);
            var found = set.RayCast(origin, direction, reach, out var hit);
            results.Add(found ? Add(new Hash(), set, hit).ToString() : "");
        }
        return new { Input = Bytes(rays), Results = string.Join(' ', results) };
    }

    private object Contacts(FirstPersonCollisionSet set)
    {
        var input = new List<float>();
        var results = new List<string>();
        for (var i = 0; i < 200; i++)
        {
            var (radius, height) = (Next(0.005f, 0.8f), Next(0.5f, 2.5f));
            var feet = Point(new(-18, -1, -18), new(18, 5, 18));
            var slope = Next(0.2f, 0.95f);
            input.AddRange([radius, height, feet.X, feet.Y, feet.Z, slope]);
            var capsule = new FirstPersonCapsule(radius, height);
            var hash = new Hash().Add(capsule.Overlaps(set, feet, 0.02f, out _));
            var pushed = feet;
            hash.Add(capsule.Depenetrate(set, ref pushed, 0.02f, 1 + i % 8)).Add(pushed);
            foreach (var (cosine, noSlide) in new[] { (-2f, false), (slope, false), (slope, true) })
            {
                var found = capsule.Deepest(set, feet, 0.02f, out var depth, out var normal, out var face, out var point, out var material, cosine, noSlide);
                hash.Add(found);
                if (found)
                    hash.Add(depth).Add(normal).Add(face).Add(point).Add(material);
            }
            results.Add(hash.ToString());
        }
        return new { Input = Bytes(input), Results = string.Join(' ', results) };
    }

    private object Spots(FirstPersonCollisionSet set, FirstPersonMoveSettings[] settings)
    {
        var input = new List<Vector3>();
        var results = new List<string>();
        var capsule = new FirstPersonCapsule(0.35f, 1.7f);
        for (var i = 0; i < 100; i++)
        {
            var (eye, direction) = (Point(new(-20, 2, -20), new(20, 12, 20)), Point(new(-1, -1, -1), new(1, 0.1f, 1)));
            input.AddRange([eye, direction]);
            var found = FirstPersonController.FindStandingSpot(set, capsule, settings[i % 3], eye, direction, 100, out var feet, out var target);
            var hash = new Hash().Add(target.Mesh != null);
            if (target.Mesh != null)
                Add(hash, set, target).Add(found);
            if (found)
                hash.Add(feet);
            results.Add(hash.ToString());
        }
        return new { Input = Bytes(input), Results = string.Join(' ', results) };
    }

    ///------------------------------------------------------------
    /// Walks
    ///------------------------------------------------------------
    private object Walk(FirstPersonCollisionSet set, FirstPersonMoveSettings settings, int index)
    {
        var controller = new FirstPersonController(new FirstPersonCapsule(index == 4 ? 0.15f : 0.35f, 1.7f), settings) { KillHeight = -30 };
        var start = Point(new(-15, 3, -15), new(15, 6, 15));
        controller.Reset(start);
        var input = new List<float> { start.X, start.Y, start.Z };
        var results = new List<string>();
        var (grounded, stepUps, flown) = (0, 0, 0);
        var angle = 0f;
        for (var part = 0; part < 40; part++)
        {
            // Every other one goes on for longer and doesn't jump, so it climbs more
            var isCalm = index % 2 == 1;
            angle = isCalm && part % 4 != 0 ? angle : Next(0, 6.3f);
            var length = part % 5 == 0 ? 0 : Next(0.5f, 1.5f);
            var move = new Vector3(MathF.Cos(angle) * length, 0, MathF.Sin(angle) * length);
            var fly = Point(new(-1), new(1));
            var flags = _random.Next(8) & (isCalm ? 5 : 7) | (index % 4 == 3 && part % 8 == 5 ? 8 : 0);
            // Whole steps, a slow and a fast picture, and one that takes too long
            var frame = index % 3 == 0 ? 0f : new[] { 1 / 30f, 1 / 144f, 0.02f, 0.3f }[_random.Next(4)];
            input.AddRange([move.X, move.Z, fly.X, fly.Y, fly.Z, flags, frame]);
            var hash = new Hash();
            if ((flags & 8) != 0)
                hash.Add(controller.SetNoclip(set, !controller.Noclip));
            for (var step = 0; step < 20; step++)
            {
                var asked = new FirstPersonInput
                {
                    Move = move, Fly = fly, Run = (flags & 1) != 0, Jump = (flags & 2) != 0 && step % 7 == 0, Rise = (flags & 4) != 0
                };
                if (frame == 0)
                    controller.Step(set, asked);
                else
                    controller.Update(set, asked, frame);
                hash.Add(controller.Feet).Add(controller.Velocity).Add(controller.Grounded).Add(controller.InterpolatedFeet);
                if (controller.Grounded)
                    hash.Add(controller.GroundNormal).Add(controller.GroundMaterial);
                grounded += controller.Grounded ? 1 : 0;
            }
            hash.Add(controller.StepUps).Add(controller.FellOut).Add(controller.Noclip);
            stepUps = controller.StepUps;
            flown += controller.Noclip ? 1 : 0;
            results.Add(hash.ToString());
            if (controller.FellOut)
                controller.Teleport(start);
        }
        Console.WriteLine($"  walk {index}: {grounded} of 800 on the ground, {stepUps} steps up, {flown} parts flown, at {controller.Feet}");
        return new { Input = Bytes(input), Results = string.Join(' ', results) };
    }

    ///------------------------------------------------------------
    /// Files
    ///------------------------------------------------------------
    private static object Files()
    {
        var root = typeof(MaptoolsCollisionWorld).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var folder = Path.Join(root, "..", "crates", "sb-collision", "tests", "fixtures", "shapes");
        var files = new SortedDictionary<string, object>(StringComparer.Ordinal);
        foreach (var path in Directory.GetFiles(folder, "*.hkx").Order(StringComparer.Ordinal))
        {
            var name = Path.GetFileNameWithoutExtension(path);
            var errors = new List<string>();
            var triangles = (FirstPersonTriangles)FirstPersonCollisionReader.ReadCollisionFile(_ => File.ReadAllBytes(path), name.Split('_')[0].ToUpperInvariant(),
                "a.hkx", [], errors.Add);
            var hash = new Hash();
            foreach (var point in triangles)
                hash.Add(point);
            foreach (var material in triangles.Materials)
                hash.Add(material);
            files[name] = $"{triangles.Materials.Count} {triangles.Materials.Distinct().Count()} {errors.Count} {hash}";
        }
        var games = new[] { "DES", "DS1", "DS1R", "DS2", "DS2S", "BB", "DS3", "SDT", "ER", "AC6", "NR", "DB_NT" };
        var sources = games.Select(game =>
        {
            var (container, entry) = FirstPersonCollisionReader.MapCollisionSource(game, "m31_05_00_01", "h001234", "l");
            return $"{game} {container} {entry}".TrimEnd();
        });
        var names = new[] { "", "a", "map/l10.hkx.dcx", "C:\\X\\L10_A.HKX", ".hkx", "a.hkx.hkx", "a.dcx.b", "x/.dcx.hkx" };
        return new
        {
            Files = files,
            Sources = sources,
            Names = names.ToDictionary(name => name, FirstPersonCollisionReader.NormalizeName),
            Slides = Materials.Where(FirstPersonCollisionReader.IsSlide)
        };
    }
}
