using System.Numerics;
using Havok;
using Havok.Builders;
using Havok.Files;
using Havok.Formats;
using Havok.Formats.Packfile;
using Havok.Formats.Tagfile;
using Hull = Havok.Builders.ConvexHullBuilder.Hull;
using Build2014 = Havok.hk2014.Builders.ConvexShapeBuilder2014;
using Build2016 = Havok.hk2016.Builders.ConvexShapeBuilder;
using Build2018 = Havok.hk2018.Builders.ConvexShapeBuilder;
using Build2019 = Havok.hk2019.Builders.ConvexShapeBuilder2019;

namespace Smithbox.Parity;

/// <summary>
/// Convex hulls of many point sets, and the shapes made of them for every SDK: put into a small host file, of which most
/// are only kept as a hash. crates/sb-hkgeom/tests/convex_build.rs makes the same.
/// </summary>
public sealed class HavokConvexBuild : IFixtureGenerator
{
    public string Crate => "sb-hkgeom";

    private static readonly (string Name, HavokProfile Profile)[] Games =
    [
        ("ds3", HavokProfile.DS3), ("bb", HavokProfile.BB), ("sdt", HavokProfile.SDT), ("er", HavokProfile.ER), ("nr", HavokProfile.NR),
        ("db_nt", HavokProfile.DB_NT), ("ac6", HavokProfile.AC6)
    ];

    /// <summary>Flags that a plain polytope doesn't have, and the one that is always left out.</summary>
    private const int OtherFlags = 0x8000 | 0x100 | 0x80 | 0x3;

    /// <summary>The case whose files are kept whole, for some games. Its hull has 9 corners, so there is padding.</summary>
    private const string KeptCase = "cloud of 9";

    private readonly Random _random = new(5);
    private readonly MemoryStream _input = new();
    private BinaryWriter _writer;

    /// <summary>Points to make a hull of, or a hull that no points give.</summary>
    private sealed record Case(string Name, float Mass, List<Vector3> Points, Hull Hull = null);

    public void Generate(Fixtures fixtures)
    {
        _writer = new BinaryWriter(_input);
        var hosts = new Dictionary<HavokSdk, byte[]>();
        foreach (var (_, profile) in Games)
        {
            var host = MakeHost(profile);
            if (hosts.TryAdd(profile.Sdk, host)) fixtures.Bytes($"convex_build/host_{profile.Sdk.ToString()[2..]}.hkx", host);
            else if (!hosts[profile.Sdk].SequenceEqual(host)) throw new InvalidOperationException("The hosts of an SDK differ.");
        }

        var results = new List<object>();
        foreach (var test in Cases().ToList())
        {
            WriteInput(test);
            var hull = test.Hull;
            object failure = null;
            try
            {
                hull ??= ConvexHullBuilder.Build(test.Points);
            }
            catch (Exception e)
            {
                failure = e.GetType().Name;
            }
            if (hull == null)
            {
                results.Add(new { test.Name, Hull = failure });
                continue;
            }

            var box = "none";
            (Vector3 Centre, Vector3[] Axes, float[] Half) bounds = default;
            var fitted = Outcome(() =>
            {
                if (ConvexHullBuilder.TryBox(hull, out bounds.Centre, out bounds.Axes, out bounds.Half)) box = "exact";
                else if (ConvexHullBuilder.FitBox(hull, out bounds.Centre, out bounds.Axes, out bounds.Half)) box = "fitted";
            });
            if (fitted != "made") box = fitted;

            var files = new List<string>();
            var convex = new HashSet<string>();
            foreach (var (game, profile) in Games)
            {
                var document = HavokFile.Read(hosts[profile.Sdk], profile);
                dynamic variants = ((dynamic)document.Root).m_namedVariants;
                convex.Add(Outcome(() => variants[0].m_variant = (dynamic)Convex(profile, hull, test.Mass, false)));
                convex.Add(Outcome(() => variants[1].m_variant = (dynamic)Convex(profile, hull, test.Mass, true)));
                if (box is "exact" or "fitted")
                {
                    var outcome = Outcome(() => variants[2].m_variant = (dynamic)Box(profile, bounds.Centre, bounds.Axes, bounds.Half, test.Mass));
                    if (outcome != "made") convex.Add($"box: {outcome}");
                }
                var data = HavokFile.Write(document);
                files.Add(Hash(w => w.Write(data)));
                if (test.Name == KeptCase && game is not ("nr" or "db_nt")) fixtures.Bytes($"convex_build/{game}_built.hkx", data);
            }

            results.Add(new
            {
                test.Name,
                Hull = $"{hull.Vertices.Count} vertices, {hull.Faces.Count} faces, {(ConvexHullBuilder.IsClosed(hull) ? "closed" : "open")}",
                HullHash = Hash(w => Write(w, hull)),
                HalfAngles = Hash(w => hull.Faces.ForEach(f => w.Write(ConvexHullBuilder.MinHalfAngle(hull, f.Normal, f.Face)))),
                Box = box,
                BoxHash = box is "exact" or "fitted" ? Hash(w => Write(w, [bounds.Centre, .. bounds.Axes, new Vector3(bounds.Half)])) : null,
                Shapes = string.Join(", ", convex.Order()),
                Files = string.Join(" ", files)
            });
        }

        Console.WriteLine($"{results.Count} cases, {_input.Length} bytes of input");
        fixtures.Bytes("convex_build/cases.bin", _input.ToArray());
        fixtures.Json("convex_build/cases.json", results);
        fixtures.Bytes("convex_build/values.bin", Values());
        foreach (var (game, profile) in Games.Where(g => g.Name is "sdt" or "er")) WriteMassProperties(fixtures, game, profile);
    }

    private static string Outcome(Action action)
    {
        try
        {
            action();
            return "made";
        }
        catch (Exception e)
        {
            return e.GetType().Name;
        }
    }

    #region Shapes

    private static object Convex(HavokProfile profile, Hull hull, float mass, bool otherFlags) => profile.Sdk switch
    {
        // Only 2016 and 2018 have a caller that gives flags
        HavokSdk.Hk2014 => Build2014.BuildPolytope(hull, mass),
        HavokSdk.Hk2016 => Build2016.BuildPolytope(hull, mass, otherFlags ? (Havok.hk2016.hknpShape.FlagsEnum)OtherFlags : null),
        HavokSdk.Hk2018 => Build2018.BuildPolytope(hull, mass, otherFlags ? (Havok.hk2018.hknpShape.FlagsEnum)OtherFlags : null),
        _ => Build2019.BuildConvex(hull, mass)
    };

    private static object Box(HavokProfile profile, Vector3 centre, Vector3[] axes, float[] half, float mass) => profile.Sdk switch
    {
        HavokSdk.Hk2014 => Build2014.BuildBox(centre, axes, half, mass),
        HavokSdk.Hk2016 => Build2016.BuildBox(centre, axes, half, mass),
        HavokSdk.Hk2018 => Build2018.BuildBox(centre, axes, half, mass),
        _ => Build2019.BuildBox(centre, axes, half, mass)
    };

    /// <summary>A file with three empty places for shapes.</summary>
    private static byte[] MakeHost(HavokProfile profile)
    {
        var set = HavokFile.ClassSetFor(profile);
        dynamic root = New(set, "hkRootLevelContainer");
        foreach (var name in new[] { "convex", "other flags", "box" })
        {
            var entry = Add(root.m_namedVariants);
            entry.m_name = name;
            entry.m_className = "hknpShape";
        }
        return Write(profile, set, root);
    }

    private static byte[] Write(HavokProfile profile, IHavokClassSet set, object root) => profile.DefaultContainer == HavokContainer.Tagfile
        ? new HavokTagfileSerializer(set, HavokFile.DialectFor(profile.Sdk)).Write(root)
        : new HavokPackfileSerializer(set).Write(root);

    private static dynamic New(IHavokClassSet set, string identity) => set.Instantiate(set.Registry.GetType(identity)).Object;

    private static dynamic Add(dynamic list)
    {
        dynamic item = Activator.CreateInstance(((object)list).GetType().GetGenericArguments()[0]);
        list.Add(item);
        return item;
    }

    /// <summary>Shapes before and after SetMassProperties: which also takes spheres, and replaces what a shape has.</summary>
    private void WriteMassProperties(Fixtures fixtures, string game, HavokProfile profile)
    {
        var set = HavokFile.ClassSetFor(profile);
        dynamic root = New(set, "hkRootLevelContainer");
        void Place(string name, dynamic shape)
        {
            var entry = Add(root.m_namedVariants);
            entry.m_name = name;
            entry.m_className = "hknpShape";
            entry.m_variant = shape;
        }

        dynamic Sphere(float radius, params Vector4[] vertices)
        {
            var sphere = New(set, "hknpSphereShape");
            sphere.m_convexRadius = radius;
            foreach (var vertex in vertices) sphere.m_vertices.Add(vertex);
            return sphere;
        }

        Place("sphere", Sphere(0.75f, new Vector4(1, -2, 3, 0.5f), Vector4.One));
        Place("sphere without a radius", Sphere(0, Vector4.One));
        Place("sphere with a negative radius", Sphere(-1, Vector4.One));
        Place("sphere of NaN", Sphere(float.NaN, Vector4.One));
        Place("sphere without a centre", Sphere(1));
        Place("no convex shape", New(set, "hknpExternMeshShape"));
        var hull = ConvexHullBuilder.Build([Vector3.Zero, Vector3.UnitX, new Vector3(0, 3, 0), new Vector3(0, 1, 2)]);
        Place("polytope with other mass properties", Convex(profile, hull, 5, false));
        Place("box", Box(profile, new Vector3(1, 2, 3), [Vector3.UnitX, Vector3.UnitY, Vector3.UnitZ], [1, 2, 0.5f], 1));
        dynamic flat = Convex(profile, hull, 5, false);
        flat.m_faces.RemoveRange(1, flat.m_faces.Count - 1);
        Place("polytope without volume", flat);
        dynamic plain = Convex(profile, hull, 5, false);
        plain.m_properties = null;
        plain.m_planes.RemoveRange(2, plain.m_planes.Count - 2);
        Place("polytope with too few planes", plain);
        dynamic pastIndices = Convex(profile, hull, 5, false);
        pastIndices.m_faces[2].m_firstIndex = (ushort)(pastIndices.m_indices.Count - 1);
        Place("polytope with a face past the indices", pastIndices);
        dynamic pastVertices = Convex(profile, hull, 5, false);
        pastVertices.m_indices[4] = (byte)77;
        Place("polytope with an index past the vertices", pastVertices);

        var data = Write(profile, set, root);
        fixtures.Bytes($"convex_build/{game}_shapes.hkx", data);
        var document = HavokFile.Read(data, profile);
        var failures = new List<string>();
        foreach (var entry in ((dynamic)document.Root).m_namedVariants)
        {
            var outcome = Outcome(() =>
            {
                if (profile.Sdk == HavokSdk.Hk2016) Build2016.SetMassProperties(entry.m_variant, 2.5f);
                else Build2018.SetMassProperties(entry.m_variant, 2.5f);
            });
            if (outcome != "made") failures.Add($"{entry.m_name}: {outcome}");
        }
        Console.WriteLine($"{game}: {string.Join("; ", failures)}");
        if (failures.Count != 2) throw new InvalidOperationException("The Rust test expects the last two shapes to fail.");
        fixtures.Bytes($"convex_build/{game}_masses.hkx", HavokFile.Write(document));
    }

    #endregion

    #region Points

    private float Real(double range = 1) => (float)((_random.NextDouble() * 2 - 1) * range);

    private Vector3 Vector(double range = 1) => new(Real(range), Real(range), Real(range));

    private List<Vector3> Cloud(int count, double range = 2) => Enumerable.Range(0, count).Select(_ => Vector(range)).ToList();

    private static List<Vector3> BoxPoints(float x, float y, float z) => Enumerable.Range(0, 8)
        .Select(i => new Vector3((i & 1) == 0 ? x : -x, (i & 2) == 0 ? y : -y, (i & 4) == 0 ? z : -z)).ToList();

    /// <summary>
    /// A regular prism. Not of 5, 6, 10 or 15 sides: the angles between those are whole steps of a stored half angle, so
    /// the C runtime's arc cosine decides which one it is.
    /// </summary>
    private static List<Vector3> Prism(int sides, float radius = 1, float height = 1) => Enumerable.Range(0, sides * 2)
        .Select(i => (Angle: Math.PI * (i / 2) * 2 / sides, Y: i % 2 * height))
        .Select(p => new Vector3((float)Math.Cos(p.Angle) * radius, p.Y, (float)Math.Sin(p.Angle) * radius)).ToList();

    private static List<Vector3> Placed(List<Vector3> points, Vector3 offset, Quaternion rotation) =>
        points.Select(p => Vector3.Transform(p, Quaternion.Normalize(rotation)) + offset).ToList();

    private static List<Vector3> Scaled(List<Vector3> points, float scale) => points.Select(p => p * scale).ToList();

    private IEnumerable<Case> Cases()
    {
        var turn = new Quaternion(0.3f, -0.5f, 0.2f, 0.8f);
        for (var i = 0; i < 4; i++) yield return new($"{i} points", 1, Cloud(i));
        yield return new("the same point", 1, Enumerable.Repeat(new Vector3(1, 2, 3), 6).ToList());
        yield return new("on a line", 1, Enumerable.Range(0, 7).Select(i => new Vector3(i, 2 * i, -i)).ToList());
        yield return new("in a plane", 1, Cloud(20).Select(p => p with { Y = 0.5f }).ToList());
        yield return new("in a tilted plane", 1, Placed(Cloud(20).Select(p => p with { Y = 0 }).ToList(), new Vector3(5, 6, 7), turn));
        yield return new("four corners of a square", 1, [Vector3.Zero, Vector3.UnitX, Vector3.UnitZ, new Vector3(1, 0, 1)]);
        // Points nearer than 1/10,000 of the size count as one, and the rest is flat below 1/100,000 of it
        yield return new("box just thick enough", 1, BoxPoints(1, 1.1e-4f, 1));
        yield return new("box just too thin", 1, BoxPoints(1, 0.9e-4f, 1));
        yield return new("pyramid just high enough", 1, [new(1, 0, 1), new(1, 0, -1), new(-1, 0, -1), new(-1, 0, 1), new(0, 2.1e-5f, 0)]);
        yield return new("pyramid just too low", 1, [new(1, 0, 1), new(1, 0, -1), new(-1, 0, -1), new(-1, 0, 1), new(0, 1.9e-5f, 0)]);
        yield return new("not finite", 1, [.. BoxPoints(1, 2, 3), new Vector3(float.NaN, 0, 0), new Vector3(0, float.PositiveInfinity, 0)]);
        yield return new("three finite", 1, [.. Cloud(3), new Vector3(float.NaN), new Vector3(float.NegativeInfinity)]);

        yield return new("tetrahedron", 3, [Vector3.Zero, Vector3.UnitX, Vector3.UnitY, Vector3.UnitZ]);
        yield return new("octahedron", 0.5f, [Vector3.UnitX, Vector3.UnitY, Vector3.UnitZ, -Vector3.UnitX, -Vector3.UnitY, -Vector3.UnitZ]);
        yield return new("pyramid", 12, [new(1, 0, 1), new(1, 0, -1), new(-1, 0, -1), new(-1, 0, 1), new(0, 2, 0)]);
        yield return new("cube", 1, BoxPoints(1, 1, 1));
        yield return new("box", 80, BoxPoints(1, 2, 3));
        yield return new("placed box", 80, Placed(BoxPoints(0.25f, 2, 3), new Vector3(10, -20, 30), turn));
        yield return new("far box", 80, Placed(BoxPoints(0.25f, 2, 3), new Vector3(10000, -2000, 3000), turn));
        yield return new("box with repeated corners", 1, [.. BoxPoints(1, 2, 3), .. BoxPoints(1, 2, 3), .. BoxPoints(1, 2, 3.0001f)]);
        yield return new("nearly a box", 1, [.. BoxPoints(1, 2, 3).Skip(1), new Vector3(1.01f, 2, 3)]);
        yield return new("slanted box", 1, BoxPoints(1, 2, 3).Select(p => p with { X = p.X + p.Y * 0.2f }).ToList());
        yield return new("box with bulging faces", 1, [.. BoxPoints(1, 1, 1), new Vector3(1.0001f, 0, 0), new Vector3(0, 1.01f, 0), new Vector3(0, 0, 0.99f)]);
        yield return new("flat box", 1, Placed(BoxPoints(1, 0.0004f, 1), Vector3.One, turn));

        // Their volume or moments are too small or too large to be stored, in some way or other
        foreach (var scale in new[] { 1e-2f, 1e-3f, 1e-5f, 1e-12f, 1e-20f, 1e-25f, 1e-40f, 1e4f, 1e8f, 1e12f, 1e13f, 1e18f, 1e20f, 1e30f, 1.7e38f })
        {
            yield return new($"box of {scale}", 1, Scaled(BoxPoints(1, 0.5f, 1.5f), scale));
            yield return new($"cloud of {scale}", 1, Scaled(Cloud(14, 1.9), scale));
        }
        foreach (var mass in new[] { 0, -0f, -3, 1e-10f, 1e-20f, 1e-32f, 1e-36f, 1e20f, 1e35f, float.MaxValue, float.PositiveInfinity, float.NaN })
        {
            yield return new($"mass of {mass}", mass, Cloud(8));
        }

        foreach (var sides in new[] { 3, 4, 7, 8, 12, 32, 48, 60 })
        {
            yield return new($"prism of {sides} sides", 10, Placed(Prism(sides, 2, 0.75f), Vector3.Zero, sides % 3 == 0 ? turn : Quaternion.Identity));
        }
        foreach (var count in new[] { 4, 5, 6, 7, 8, 9, 12, 16, 24, 40, 64, 96, 97, 200, 300 }) yield return new($"cloud of {count}", 7, Cloud(count));
        foreach (var count in new[] { 30, 96, 150 }) yield return new($"{count} on a sphere", 7, Cloud(count).Select(p => Vector3.Normalize(p) * 0.3f).ToList());
        foreach (var size in new[] { 2, 3, 4, 5 })
        {
            var grid = Enumerable.Range(0, size * size * size).Select(i => new Vector3(i % size, i / size % size, i / size / size)).ToArray();
            _random.Shuffle(grid);
            yield return new($"grid of {size}", 7, Placed([.. grid], default, size % 2 == 0 ? turn : Quaternion.Identity));
        }
        foreach (var noise in new[] { 1e-6, 1e-5, 1e-4, 1e-3 })
        {
            // Nearly in the planes of a box, and nearly the same points
            var rough = Cloud(45).Select((p, i) => i % 3 == 0 ? p with { X = i % 2 * 2 } : i % 3 == 1 ? p with { Y = i % 2 * 2 } : p with { Z = i % 2 * 2 });
            yield return new($"rough box, {noise}", 7, rough.Select(p => p + Vector(noise)).ToList());
            var few = Cloud(6);
            yield return new($"near copies, {noise}", 7, Enumerable.Range(0, 24).Select(i => few[i % 6] + Vector(noise)).ToList());
        }

        // Found by trying 3000 of them: hulls that come out open. The first four stay open, the others are made of fewer points
        foreach (var seed in new[] { 785, 1164, 88, 428, 176, 964, 1202, 1115 }) yield return new($"open hull {seed}", 7, Rough(seed));

        // On both sides of what still counts as a box, one thinner than the least a fitted box has, and points at the
        // same distance, whose order decides where faces begin
        foreach (var slant in new[] { 0.0009f, 0.0011f }) yield return new($"box slanted by {slant}", 1, BoxPoints(1, 2, 3).Select(p => p with { X = p.X + p.Y * slant }).ToList());
        foreach (var tilt in new[] { 0.01f, 0.03f }) yield return new($"box with a face tilted by {tilt}", 1, BoxPoints(1, 2, 3).Select(p => p.Y > 0 ? p with { Y = p.Y + p.X * tilt } : p).ToList());
        yield return new("thin prism", 1, Prism(7, 1, 0.0005f));
        foreach (var sides in new[] { 22, 31, 40, 52 }) yield return new($"prism of {sides} sides about its centre", 1, Prism(sides, 2, 1).Select(p => p with { Y = p.Y - 0.5f }).ToList());

        yield return new("made: nothing", 1, null, new Hull());
        yield return new("made: vertices only", 1, null, new Hull { Vertices = Cloud(5) });
        yield return new("made: 150 sides", 1, null, MadePrism(150));
        yield return new("made: 300 sides", 1, null, MadePrism(300));
        var made = MadePrism(8);
        made.Faces.RemoveAt(3);
        made.Faces.Add((Vector3.UnitX, 1, [0, 1]));
        made.Faces.Add((Vector3.UnitX, 1, [5]));
        made.Faces.Add((Vector3.UnitZ, 1, []));
        yield return new("made: open, with faces of few corners", 1, null, made);
        made = MadePrism(8);
        made.Faces.Add(made.Faces[1]);
        made.Faces.Add((new Vector3(float.NaN), 1, [2, 1, 0]));
        yield return new("made: repeated faces", 1, null, made);
        made = MadePrism(8);
        foreach (var (_, _, corners) in made.Faces) corners.Reverse();
        yield return new("made: inside out", 1, null, made);
        made = MadePrism(8);
        made.Faces[4].Face[2] = 16;
        yield return new("made: past the vertices", 1, null, made);
    }

    private static Hull MadePrism(int sides)
    {
        var hull = new Hull { Vertices = Prism(sides) };
        for (var i = 0; i < sides; i++)
        {
            var next = (i + 1) % sides;
            var normal = Vector3.Normalize(hull.Vertices[i * 2] + hull.Vertices[next * 2]);
            hull.Faces.Add((normal, -Vector3.Dot(normal, hull.Vertices[i * 2]), [i * 2, i * 2 + 1, next * 2 + 1, next * 2]));
        }
        hull.Faces.Add((-Vector3.UnitY, 0, Enumerable.Range(0, sides).Select(i => i * 2).ToList()));
        hull.Faces.Add((Vector3.UnitY, -1, Enumerable.Range(0, sides).Select(i => (sides - 1 - i) * 2 + 1).ToList()));
        return hull;
    }

    /// <summary>Points nearly in the same planes, nearly the same, or on a grid, stretched and placed anywhere.</summary>
    private static List<Vector3> Rough(int seed)
    {
        var random = new Random(seed);
        float Real(double range = 1) => (float)((random.NextDouble() * 2 - 1) * range);
        double Log(double low, double high) => Math.Pow(10, low + random.NextDouble() * (high - low));

        var kind = random.Next(9);
        var count = random.Next(4) switch { 0 => random.Next(4, 12), 1 => random.Next(8, 40), 2 => random.Next(30, 100), _ => random.Next(90, 300) };
        var noise = Log(-9, -2);
        var grid = random.Next(2, 6);
        var points = new List<Vector3>();
        for (var i = 0; i < count; i++)
        {
            var angle = Math.PI * 2 * random.Next(grid * 7) / (grid * 7);
            Vector3 p = new(Real(), Real(), Real());
            switch (kind)
            {
                case 1: p = Vector3.Normalize(p); break;
                case 2: p = new Vector3(random.Next(grid), random.Next(grid), random.Next(grid)); break;
                case 3:
                    var side = random.Next(6);
                    var on = side % 2 * 2 - 1 + Real(noise);
                    if (side / 2 == 0) p.X = on; else if (side / 2 == 1) p.Y = on; else p.Z = on;
                    break;
                case 4: p.Y = Real(noise * 10); break;
                case 5: if (i > 6) p = points[random.Next(6)] + new Vector3(Real(noise), Real(noise), Real(noise)); break;
                case 6: p = new Vector3((float)Math.Cos(angle), random.Next(2) + Real(noise), (float)Math.Sin(angle)); break;
                case 7: p = new Vector3((float)Math.Cos(angle) + Real(noise), i == 0 ? 1 : Real(noise), (float)Math.Sin(angle) + Real(noise)); break;
                case 8: p = Vector3.Normalize(p) + new Vector3(Real(noise), Real(noise), Real(noise)); p.Y = MathF.Round(p.Y * grid) / grid; break;
            }
            points.Add(p);
        }
        var scale = random.Next(4) switch { 0 => (float)Log(-22, 19), 1 => 1, _ => (float)Log(-3, 3) };
        var stretch = random.Next(3) == 0 ? new Vector3((float)Log(-3, 0), (float)Log(-3, 0), 1) : Vector3.One;
        var rotation = random.Next(2) == 0 ? Quaternion.Identity : Quaternion.Normalize(new Quaternion(Real(), Real(), Real(), Real()));
        var offset = random.Next(2) == 0 ? Vector3.Zero : new Vector3(Real(), Real(), Real()) * (float)Log(-1, 4) * scale;
        return points.Select(p => Vector3.Transform(p * stretch * scale, rotation) + offset).ToList();
    }

    #endregion

    #region Values

    /// <summary>The smaller functions: each part is a count, and then inputs with what C# makes of them.</summary>
    private byte[] Values()
    {
        var stream = new MemoryStream();
        var writer = new BinaryWriter(stream);
        void Part(int count, Action<int> write)
        {
            writer.Write(count);
            for (var i = 0; i < count; i++) write(i);
        }
        void Shorts(short[] values) => Array.ForEach(values, writer.Write);
        void Fallible(Action<BinaryWriter> write)
        {
            var result = new MemoryStream();
            var made = Outcome(() => write(new BinaryWriter(result))) == "made";
            writer.Write(made);
            if (made) writer.Write(result.ToArray());
        }

        // Faces, indices and vertices, and the connectivity: some with indices past the end, and vertices in the same place
        Part(60, test =>
        {
            var vertices = Enumerable.Range(0, test == 0 ? 0 : _random.Next(1, 12)).Select(_ => new Vector3(_random.Next(2), _random.Next(2) == 0 ? 0f : -0f, _random.Next(2))).ToList();
            if (test % 7 == 3) vertices[0] = new Vector3(float.NaN, 0, 0);
            if (test == 59) vertices = Enumerable.Range(0, 262).Select(i => new Vector3(i % 250, 0, 0)).ToList();
            var indices = Enumerable.Range(0, test == 59 ? 600 : _random.Next(40)).Select(_ => (byte)_random.Next(test == 59 ? 256 : 13)).ToList();
            var faces = Enumerable.Range(0, _random.Next(8)).Select(_ => (First: (ushort)_random.Next(indices.Count + 1), Count: (byte)_random.Next(6))).ToList();
            if (test % 4 != 0) faces = faces.Where(f => f.First + f.Count <= indices.Count).ToList();
            if (test == 59) faces = [(0, 255), (255, 255), (510, 90), (3, 1), (9, 0)];
            writer.Write(vertices.Count);
            vertices.ForEach(v => Write(writer, [v]));
            writer.Write(indices.Count);
            writer.Write(indices.ToArray());
            writer.Write(faces.Count);
            faces.ForEach(f => { writer.Write(f.First); writer.Write(f.Count); });
            Fallible(w =>
            {
                var (vertexEdges, faceLinks) = PolytopeConnectivity.Build(faces, indices, vertices);
                foreach (var (face, edge) in vertexEdges.Concat(faceLinks)) { w.Write(face); w.Write(edge); }
            });
        });

        // Vectors, and what they are packed to over values that a zero one keeps
        float[] special = [0, -0f, 1, -1, 32767, 32768, 32767.5f, 65535, 1f / 3, float.MaxValue, float.NaN, float.PositiveInfinity, float.NegativeInfinity, 1e-28f, 1e-30f, 1e-38f, 1e-40f];
        Part(special.Length + 40, i =>
        {
            var v = i < special.Length ? new Vector3(special[i], i % 2 == 0 ? 0 : special[i] / -3, special[i] / 7) : Vector(Math.Pow(10, _random.Next(-25, 38)));
            if (i == 5) v = new Vector3(1, float.NaN, 2);
            short[] values = [1, -2, 3, (short)_random.Next(short.MinValue, short.MaxValue)];
            Write(writer, [v]);
            Shorts(values);
            MassPropertiesBuilder.PackVector3(values, v);
            Shorts(values);
        });

        // Points, how many to pick, and the ones picked
        Part(12, test =>
        {
            var points = Cloud(1 + test * 2);
            if (test % 3 == 1) points.AddRange(points.Take(3).ToList());
            if (test == 5) points[2] = new Vector3(float.NaN);
            if (test == 6) points[0] = new Vector3(float.NaN);
            if (test == 7) points[3] = new Vector3(float.PositiveInfinity, 0, 0);
            var count = test == 4 ? 0 : 1 + _random.Next(points.Count + 3);
            writer.Write(points.Count);
            Write(writer, points);
            writer.Write(count);
            var picked = ConvexHullBuilder.Spread(points, count);
            writer.Write(picked.Count);
            Write(writer, picked);
        });

        // Vertices, planes, a radius, and the penetration
        Part(40, test =>
        {
            var vertices = Cloud(test == 0 ? 0 : _random.Next(1, 12)).Select(v => new Vector4(v, 7)).ToList();
            var planes = Cloud(test % 9 == 1 ? 0 : _random.Next(4, 14)).Select(n => new Vector4(test % 5 == 2 ? n : Vector3.Normalize(n), -Math.Abs(Real(3)))).ToList();
            if (test % 6 == 3) planes.Add(Build2014.PaddingPlane);
            if (test % 6 == 4 && planes.Count > 0) planes[1] = new Vector4(-planes[0].X, -planes[0].Y, -planes[0].Z, planes[0].W);
            if (test == 20) planes[2] = new Vector4(float.NaN);
            if (test == 21) vertices[0] = new Vector4(float.NaN);
            if (test == 1) vertices[0] = new Vector4(float.NaN, 0, 0, 0);
            if (test == 22) vertices[0] = new Vector4(3e38f, -3e38f, 0, 0);
            var radius = test % 3 == 0 ? 0 : Real(0.1);
            writer.Write(vertices.Count);
            Write(writer, vertices.Select(v => new Vector3(v.X, v.Y, v.Z)));
            writer.Write(planes.Count);
            planes.ForEach(p => Write(writer, p));
            writer.Write(radius);
            writer.Write(ConvexHullBuilder.MaxAllowedPenetration(vertices, planes, radius));
        });

        // Planes, and with a unit normal
        Part(12, i =>
        {
            var plane = i < 3 ? new Vector4(0, 0, i * 1e-6f, 5) : new Vector4(Vector(i * i), Real(9));
            Write(writer, plane);
            Write(writer, ConvexHullBuilder.UnitPlane(plane));
        });

        // Symmetric tensors, their moments and axes
        Part(40, test =>
        {
            var size = Math.Pow(10, _random.Next(-12, 12));
            var t = new double[3, 3];
            for (var i = 0; i < 3; i++)
                for (var j = i; j < 3; j++)
                    t[i, j] = t[j, i] = test % 5 == 4 && i != j ? 0 : test % 7 == 6 ? _random.Next(-1, 2) : (_random.NextDouble() * 2 - 1) * size;
            if (test == 10) t[0, 1] = double.NaN;
            if (test == 11) t[1, 1] = t[2, 2] = double.PositiveInfinity;
            if (test == 12) t[1, 1] = double.PositiveInfinity;
            foreach (var value in t) writer.Write(value);
            Fallible(w =>
            {
                var (moments, axes) = ConvexHullBuilder.Principal(t);
                Write(w, [moments]);
                Write(w, new Vector4(axes.X, axes.Y, axes.Z, axes.W));
            });
        });
        return stream.ToArray();
    }

    private void WriteInput(Case test)
    {
        _writer.Write(test.Name);
        _writer.Write(test.Mass);
        _writer.Write(test.Hull == null);
        var points = test.Points ?? test.Hull.Vertices;
        _writer.Write(points.Count);
        Write(_writer, points);
        if (test.Hull == null) return;
        _writer.Write(test.Hull.Faces.Count);
        foreach (var (normal, d, corners) in test.Hull.Faces)
        {
            Write(_writer, new Vector4(normal, d));
            _writer.Write(corners.Count);
            corners.ForEach(corner => _writer.Write((ushort)corner));
        }
    }

    private static void Write(BinaryWriter writer, Hull hull)
    {
        Write(writer, hull.Vertices);
        foreach (var (normal, d, corners) in hull.Faces)
        {
            Write(writer, new Vector4(normal, d));
            corners.ForEach(corner => writer.Write((ushort)corner));
        }
    }

    private static void Write(BinaryWriter writer, IEnumerable<Vector3> points)
    {
        foreach (var point in points)
        {
            writer.Write(point.X);
            writer.Write(point.Y);
            writer.Write(point.Z);
        }
    }

    private static void Write(BinaryWriter writer, Vector4 value)
    {
        writer.Write(value.X);
        writer.Write(value.Y);
        writer.Write(value.Z);
        writer.Write(value.W);
    }

    /// <summary>FNV-1a of what is written.</summary>
    private static string Hash(Action<BinaryWriter> write)
    {
        var stream = new MemoryStream();
        write(new BinaryWriter(stream));
        return stream.ToArray().Aggregate(0xCBF29CE484222325UL, (hash, b) => (hash ^ b) * 0x100000001B3UL).ToString("x16");
    }

    #endregion
}
