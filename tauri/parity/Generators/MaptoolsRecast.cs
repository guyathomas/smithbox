using System.Buffers.Binary;
using System.Numerics;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;
using DotRecast.Core;
using DotRecast.Core.Numerics;
using DotRecast.Recast;
using DotRecast.Recast.Geom;

namespace Smithbox.Parity.Recast;

/// <summary>
/// The polygons DotRecast makes from triangles, called as NavigationGenerator.GeneratePolygons does, with the result of
/// every step on the way.
///
/// A fixture has one case per line, as JSON. A step has the number of its values and their hash, and the values
/// themselves if there are few. Where C# throws, the case ends with the name of that step.
/// </summary>
public sealed class MaptoolsRecast : IFixtureGenerator
{
    public string Crate => "sb-recast";

    public void Generate(Fixtures fixtures)
    {
        fixtures.Bytes("recast/shapes.jsonl", RecastRunner.Run(RecastShapes.All()));
        // The later seeds are the ones that remove border vertices and join holes.
        var random = Enumerable.Range(1, 45).Concat([51, 184, 280, 1102, 1127, 1265, 1270, 1277, 1282]);
        fixtures.Bytes("recast/random.jsonl", RecastRunner.Run(random.Select(seed => RecastRandom.Case(seed))));
        // The later seeds are the ones that fail in the contours, or join holes beside a border.
        var odd = Enumerable.Range(5, 29).Concat([36, 38, 39, 42, 78, 97, 226, 240, 254, 374]);
        fixtures.Bytes("recast/odd.jsonl", RecastRunner.Run(odd.Select(seed => RecastRandom.Odd(seed))));
        fixtures.Bytes("recast/meshes.jsonl", RecastMeshes.Run());
        fixtures.Bytes("recast/sort.jsonl", Sorts());
    }

    /// <summary>What Array.Sort does with equal items, as positions before the sort.</summary>
    private static byte[] Sorts()
    {
        var text = new StringBuilder();
        var random = new Random(9);
        foreach (int count in new[] { 0, 1, 2, 3, 4, 15, 16, 17, 18, 40, 100, 500 })
        foreach (int distinct in new[] { 1, 2, 5, 1000 })
        {
            var items = Enumerable.Range(0, count).Select(i => (Key: random.Next(distinct), Position: i)).ToArray();
            Line(items);
            // An order that partitions badly, so that the heap sort takes over
            Line(items.Select(i => (Key: i.Position % 2 == 0 ? i.Position : count - i.Position, i.Position)).ToArray());
        }
        return Encoding.UTF8.GetBytes(text.ToString());

        void Line((int Key, int Position)[] items)
        {
            var keys = items.Select(i => i.Key).ToArray();
            items = items.ToArray();
            Array.Sort(items, Comparer<(int Key, int Position)>.Create((a, b) => a.Key.CompareTo(b.Key)));
            text.Append(JsonSerializer.Serialize(new { Keys = keys, Order = items.Select(i => i.Position) })).Append('\n');
        }
    }
}

/// <summary>RcConfig's arguments that NavigationGenerator sets, and the size of the border, which it leaves at 0.</summary>
public sealed record RecastSettings
{
    public float CellSize { get; init; } = 0.2f;
    public float CellHeight { get; init; } = 0.1f;
    public float AgentMaxSlope { get; init; } = 60f;
    public float AgentHeight { get; init; } = 1.8f;
    public float AgentRadius { get; init; } = 0.1f;
    public float AgentMaxClimb { get; init; } = 0.8f;
    public int RegionMinSize { get; init; } = 7;
    public int RegionMergeSize { get; init; } = 22;
    public float EdgeMaxLen { get; init; } = 8f;
    public float EdgeMaxError { get; init; } = 1f;
    public int VertsPerPoly { get; init; } = 6;
    public int BorderSize { get; init; }

    /// <summary>NavGenParameters.DefaultO: large characters.</summary>
    public static RecastSettings Large => new()
    {
        CellSize = 0.3f, AgentHeight = 2.5f, AgentRadius = 0.3f, AgentMaxClimb = 1.2f, RegionMinSize = 8, RegionMergeSize = 15,
        EdgeMaxLen = 12f,
    };
}

/// <summary>An outline seen from above (X, Z) and its heights, with the area to set inside. Unwalkable unless said otherwise.</summary>
public sealed record RecastVolume(Vector2[] Outline, float MinY, float MaxY)
{
    public int Area { get; init; } = RcRecast.RC_NULL_AREA;
    public int Mask { get; init; } = RcAreaModification.RC_AREA_FLAGS_MASK;
}

public sealed record RecastCase(string Name, RecastSettings Settings, List<Vector3> Triangles)
{
    /// <summary>Triangles that nobody walks on, whatever their slope.</summary>
    public List<Vector3> Blockers { get; init; } = new();
    public List<RecastVolume> Volumes { get; init; } = new();
}

public static class RecastRunner
{
    /// <summary>Steps with no more values than this are written in full.</summary>
    private const int Full = 800;

    private static readonly JsonSerializerOptions Options = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        NumberHandling = JsonNumberHandling.AllowNamedFloatingPointLiterals,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
        IncludeFields = true,
    };

    public static byte[] Run(IEnumerable<RecastCase> cases)
    {
        var text = new StringBuilder();
        var console = Console.Out;
        Console.SetOut(TextWriter.Null);   // DotRecast's warnings
        try
        {
            foreach (var c in cases)
                text.Append(JsonSerializer.Serialize(Run(c), Options)).Append('\n');
        }
        finally
        {
            Console.SetOut(console);
        }
        return Encoding.UTF8.GetBytes(text.ToString());
    }

    private static object Run(RecastCase c)
    {
        var steps = new Dictionary<string, object>();
        string step = "config";
        void Done(string next, IEnumerable<int> values)
        {
            steps[step] = Values(values.ToArray());
            step = next;
        }

        var s = c.Settings;
        var points = c.Triangles.Concat(c.Blockers).ToArray();
        var vertices = points.SelectMany(p => new[] { p.X, p.Y, p.Z }).ToArray();
        var faces = Enumerable.Range(0, points.Length).ToArray();
        int count = points.Length / 3, walkable = c.Triangles.Count / 3;

        object bounds = null, mesh = null;
        string error = null;
        try
        {
            var geometry = new RcSampleInputGeomProvider(vertices[..(walkable * 9)], faces[..(walkable * 3)]);
            foreach (var v in c.Volumes)
            {
                geometry.AddConvexVolume(v.Outline.SelectMany(p => new[] { p.X, 0f, p.Y }).ToArray(), v.MinY, v.MaxY,
                    new RcAreaModification(v.Area, v.Mask));
            }

            var config = new RcConfig(false, 0, 0, s.BorderSize, RcPartition.WATERSHED, s.CellSize, s.CellHeight, s.AgentMaxSlope, s.AgentHeight,
                s.AgentRadius, s.AgentMaxClimb, (float)(s.RegionMinSize * s.RegionMinSize) * s.CellSize * s.CellSize,
                (float)(s.RegionMergeSize * s.RegionMergeSize) * s.CellSize * s.CellSize, s.EdgeMaxLen, s.EdgeMaxError, s.VertsPerPoly, 6f, 1f,
                true, true, true, new RcAreaModification(RcRecast.RC_WALKABLE_AREA), false);
            if (s.BorderSize == 0)
                CheckConfig(config, s);

            var bmin = geometry.GetMeshBoundsMin();
            var bmax = geometry.GetMeshBoundsMax();
            foreach (var b in c.Blockers)
            {
                if (b.X < bmin.X || b.X > bmax.X || b.Z < bmin.Z || b.Z > bmax.Z)
                    continue;
                bmin.Y = MathF.Min(bmin.Y, b.Y);
                bmax.Y = MathF.Max(bmax.Y, b.Y);
            }
            bounds = new[] { bmin.X, bmin.Y, bmin.Z, bmax.X, bmax.Y, bmax.Z };

            var context = new RcContext();
            var builder = new RcBuilderConfig(config, bmin, bmax);
            Done("areas", new[]
            {
                config.WalkableHeight, config.WalkableClimb, config.WalkableRadius, config.MaxEdgeLen, config.MinRegionArea, config.MergeRegionArea,
                builder.width, builder.height,
            });

            var areas = RcRecast.MarkWalkableTriangles(context, config.WalkableSlopeAngle, vertices, faces, count, config.WalkableAreaMod);
            for (int t = walkable; t < count; t++)
                areas[t] = RcRecast.RC_NULL_AREA;
            Done("rasterized", areas);

            RcHeightfield Solid()
            {
                var field = new RcHeightfield(builder.width, builder.height, builder.bmin, builder.bmax, config.Cs, config.Ch, config.BorderSize);
                RcRasterizations.RasterizeTriangles(context, vertices, faces, areas, count, field, config.WalkableClimb);
                return field;
            }

            // The steps of RcBuilder.Build
            var solid = Solid();
            Done("lowHanging", Spans(solid));
            RcFilters.FilterLowHangingWalkableObstacles(context, config.WalkableClimb, solid);
            Done("ledges", Spans(solid));
            RcFilters.FilterLedgeSpans(context, config.WalkableHeight, config.WalkableClimb, solid);
            Done("lowHeight", Spans(solid));
            RcFilters.FilterWalkableLowHeightSpans(context, config.WalkableHeight, solid);
            Done("compact", Spans(solid));
            var compact = RcCompacts.BuildCompactHeightfield(context, config.WalkableHeight, config.WalkableClimb, solid);
            Done("eroded", compact.cells.SelectMany(cell => new[] { cell.count == 0 ? 0 : cell.index, cell.count })
                .Concat(compact.spans.SelectMany((span, i) => new[] { span.y, span.h, span.con, compact.areas[i] })));
            RcAreas.ErodeWalkableArea(context, config.WalkableRadius, compact);
            Done("volumes", compact.areas);
            foreach (var v in geometry.ConvexVolumes())
                RcAreas.MarkConvexPolyArea(context, v.verts, v.hmin, v.hmax, v.areaMod, compact);
            Done("distance", compact.areas);
            RcRegions.BuildDistanceField(context, compact);
            Done("regions", compact.dist.Append(compact.maxDistance));
            RcRegions.BuildRegions(context, compact, config.MinRegionArea, config.MergeRegionArea);
            Done("contours", compact.spans.Select(span => span.reg).Append(compact.maxRegions));
            var contours = RcContours.BuildContours(context, compact, config.MaxSimplificationError, config.MaxEdgeLen, 1);
            Done("mesh", contours.conts.SelectMany(contour => (contour.verts ?? Array.Empty<int>()).Prepend(contour.nverts).Prepend(contour.area).Prepend(contour.reg)));
            var poly = RcMeshs.BuildPolyMesh(context, contours, config.MaxVertsPerPoly);
            Done("done", MeshValues(poly));
            mesh = new
            {
                Bounds = new[] { poly.bmin.X, poly.bmin.Y, poly.bmin.Z, poly.bmax.X, poly.bmax.Y, poly.bmax.Z },
                Vertices = poly.nverts,
                Polygons = poly.npolys,
            };

            var built = new RcBuilder().Build(context, 0, 0, geometry, config, Solid(), false).Mesh;
            if (!MeshValues(built).SequenceEqual(MeshValues(poly)))
                throw new InvalidOperationException("RcBuilder.Build has other steps than this.");
        }
        catch (Exception e) when (step != "done")
        {
            error = step;
            _ = e;
        }

        return new
        {
            c.Name, c.Settings, Vertices = vertices, Blocked = count - walkable,
            Volumes = c.Volumes.Select(v => new { Outline = v.Outline.SelectMany(p => new[] { p.X, p.Y }), v.MinY, v.MaxY, v.Area, v.Mask }),
            Bounds = bounds, Steps = steps, Mesh = mesh, Error = error,
        };
    }

    /// <summary>The constructor NavigationGenerator uses has no border, but must otherwise give the same settings.</summary>
    private static void CheckConfig(RcConfig config, RecastSettings s)
    {
        var used = new RcConfig(RcPartition.WATERSHED, s.CellSize, s.CellHeight, s.AgentMaxSlope, s.AgentHeight, s.AgentRadius, s.AgentMaxClimb,
            s.RegionMinSize, s.RegionMergeSize, s.EdgeMaxLen, s.EdgeMaxError, s.VertsPerPoly, 6f, 1f, true, true, true,
            new RcAreaModification(RcRecast.RC_WALKABLE_AREA), false);
        foreach (var field in typeof(RcConfig).GetFields())
        {
            if (!Equals(field.GetValue(config), field.GetValue(used)))
                throw new InvalidOperationException($"RcConfig's constructors differ in {field.Name}.");
        }
    }

    private static IEnumerable<int> Spans(RcHeightfield field)
    {
        foreach (var first in field.spans)
        {
            for (var span = first; span != null; span = span.next)
            {
                yield return span.smin;
                yield return span.smax;
                yield return span.area;
            }
            yield return -1;
        }
    }

    public static IEnumerable<int> MeshValues(RcPolyMesh mesh) =>
        mesh.verts.Take(mesh.nverts * 3).Concat(mesh.polys.Take(mesh.npolys * mesh.nvp * 2)).Concat(mesh.regs.Take(mesh.npolys)).Concat(mesh.areas.Take(mesh.npolys));

    public static object Values(int[] values)
    {
        // FNV-1a over the little-endian bytes
        ulong hash = 0xcbf29ce484222325;
        var bytes = new byte[4];
        foreach (int value in values)
        {
            BinaryPrimitives.WriteInt32LittleEndian(bytes, value);
            foreach (byte b in bytes)
                hash = (hash ^ b) * 0x100000001b3;
        }
        return new { Count = values.Length, Hash = hash.ToString("x16"), Values = values.Length <= Full ? values : null };
    }
}

/// <summary>Triangles for common shapes. All face up unless said otherwise.</summary>
public static class RecastShapes
{
    /// <summary>A flat rectangle.</summary>
    public static List<Vector3> Floor(float x0, float z0, float x1, float z1, float y = 0) => Ramp(x0, z0, x1, z1, y, y);

    /// <summary>A rectangle that rises from y0 at x0 to y1 at x1.</summary>
    public static List<Vector3> Ramp(float x0, float z0, float x1, float z1, float y0, float y1) =>
        Quad(new(x0, y0, z0), new(x0, y0, z1), new(x1, y1, z1), new(x1, y1, z0));

    public static List<Vector3> Quad(Vector3 a, Vector3 b, Vector3 c, Vector3 d) => new() { a, b, c, a, c, d };

    /// <summary>The six sides of a box, facing out.</summary>
    public static List<Vector3> Box(Vector3 min, Vector3 max)
    {
        var (a, b) = (min, max);
        var box = Floor(a.X, a.Z, b.X, b.Z, b.Y);
        box.AddRange(Quad(new(a.X, a.Y, a.Z), new(b.X, a.Y, a.Z), new(b.X, a.Y, b.Z), new(a.X, a.Y, b.Z)));
        box.AddRange(Quad(new(a.X, a.Y, a.Z), new(a.X, b.Y, a.Z), new(b.X, b.Y, a.Z), new(b.X, a.Y, a.Z)));
        box.AddRange(Quad(new(a.X, a.Y, b.Z), new(b.X, a.Y, b.Z), new(b.X, b.Y, b.Z), new(a.X, b.Y, b.Z)));
        box.AddRange(Quad(new(a.X, a.Y, a.Z), new(a.X, a.Y, b.Z), new(a.X, b.Y, b.Z), new(a.X, b.Y, a.Z)));
        box.AddRange(Quad(new(b.X, a.Y, a.Z), new(b.X, b.Y, a.Z), new(b.X, b.Y, b.Z), new(b.X, a.Y, b.Z)));
        return box;
    }

    /// <summary>A floor with rectangular holes at (x, z, size x, size z), from strips.</summary>
    public static List<Vector3> FloorWithHoles(float width, float depth, params (float X, float Z, float W, float D)[] holes)
    {
        var xs = holes.SelectMany(h => new[] { h.X, h.X + h.W }).Append(0).Append(width).Distinct().Order().ToArray();
        var zs = holes.SelectMany(h => new[] { h.Z, h.Z + h.D }).Append(0).Append(depth).Distinct().Order().ToArray();
        var floor = new List<Vector3>();
        for (int i = 0; i + 1 < xs.Length; i++)
        for (int k = 0; k + 1 < zs.Length; k++)
        {
            float x = (xs[i] + xs[i + 1]) / 2, z = (zs[k] + zs[k + 1]) / 2;
            if (!holes.Any(h => x > h.X && x < h.X + h.W && z > h.Z && z < h.Z + h.D))
                floor.AddRange(Floor(xs[i], zs[k], xs[i + 1], zs[k + 1]));
        }
        return floor;
    }

    private static List<Vector3> Join(params IEnumerable<Vector3>[] parts) => parts.SelectMany(p => p).ToList();

    private static RecastVolume Volume(float x0, float z0, float x1, float z1, float minY, float maxY) =>
        new(new Vector2[] { new(x0, z0), new(x0, z1), new(x1, z1), new(x1, z0) }, minY, maxY);

    public static IEnumerable<RecastCase> All()
    {
        var n = new RecastSettings();
        var small = n with { CellSize = 0.5f, CellHeight = 0.25f, AgentRadius = 0.5f, RegionMinSize = 2, RegionMergeSize = 6, EdgeMaxLen = 6f };

        yield return new("floor", small, Floor(0, 0, 8, 6));
        yield return new("floor, both sizes", n, Floor(-3.3f, 2.1f, 6.4f, 9.8f, 12.3f));
        yield return new("floor, large", RecastSettings.Large, Floor(-3.3f, 2.1f, 26.4f, 29.8f, -12.3f));
        yield return new("floor, triangles only", n with { VertsPerPoly = 3 }, Floor(0, 0, 9, 7));
        yield return new("floor facing down", small, Floor(8, 0, 0, 6));
        yield return new("floor with no limit on edges", n with { EdgeMaxLen = 0 }, Floor(0, 0, 9, 20));
        yield return new("floor with short edges", small with { EdgeMaxLen = 1.2f }, Floor(0, 0, 8, 6));

        foreach (int slope in new[] { 20, 44, 59, 61, 80 })
        {
            float rise = 5 * MathF.Tan(slope * MathF.PI / 180);
            yield return new($"ramp of {slope} degrees", n with { AgentMaxSlope = slope > 50 ? 60 : 45 },
                Join(Floor(-3, 0, 0, 4), Ramp(0, 0, 5, 4, 0, rise), Floor(5, 0, 8, 4, rise)));
        }

        foreach (float step in new[] { 0.2f, 0.5f, 0.8f, 0.9f, 1.5f })
        {
            var stairs = Floor(-3, 0, 0, 3);
            for (int i = 0; i < 6; i++)
                stairs.AddRange(Box(new(i * 0.8f, 0, 0), new(i * 0.8f + 0.8f, (i + 1) * step, 3)));
            yield return new($"stairs of {step}", n, stairs);
        }

        yield return new("islands", n, Join(Floor(0, 0, 5, 5), Floor(6, 0, 7, 1), Floor(6, 2, 7.6f, 3.6f), Floor(6, 4.4f, 9, 7), Floor(0, 6, 0.3f, 9)));
        yield return new("islands, all kept", n with { RegionMinSize = 0 }, Join(Floor(0, 0, 5, 5), Floor(6, 0, 7, 1), Floor(6, 2, 7.6f, 3.6f), Floor(0, 6, 0.3f, 9)));

        yield return new("one hole", small, FloorWithHoles(10, 10, (4, 4, 2, 2)));
        yield return new("one hole, one region", small with { RegionMergeSize = 100 }, FloorWithHoles(10, 10, (4, 4, 2, 2)));
        yield return new("holes in a row", small with { RegionMergeSize = 100 }, FloorWithHoles(16, 8, (2, 3, 2, 2), (6, 3, 2, 2), (10, 3, 2, 2)));
        var grid = Enumerable.Range(0, 25).Select(i => (2f + i % 5 * 4, 2f + i / 5 * 4, 2f, 2f)).ToArray();
        yield return new("25 holes", small with { RegionMergeSize = 1000 }, FloorWithHoles(22, 22, grid));
        yield return new("25 holes, regions apart", small with { RegionMergeSize = 0 }, FloorWithHoles(22, 22, grid));
        yield return new("25 holes, large errors", small with { RegionMergeSize = 1000, EdgeMaxError = 3f }, FloorWithHoles(22, 22, grid));
        yield return new("ring inside a ring", small with { RegionMergeSize = 100 },
            Join(FloorWithHoles(16, 16, (3, 3, 10, 10)), FloorWithHoles(6, 6, (2, 2, 2, 2)).Select(v => v + new Vector3(5, 0, 5))));

        // Holes as close as this leave everything as far from an edge as everything else, so it is one region
        foreach (var (cells, across) in new[] { (1, 3), (2, 3), (1, 5), (2, 5) })
        {
            float pitch = (cells + 2) * 0.5f, floorSize = across * pitch + 2;
            var holes = Enumerable.Range(0, across * across).Select(i => (X: 1.5f + i % across * pitch, Z: 1.5f + i / across * pitch))
                .Select(h => Volume(h.X, h.Z, h.X + cells * 0.5f, h.Z + cells * 0.5f, -1, 1)).ToList();
            yield return new($"{holes.Count} holes of {cells} in one region", small with { EdgeMaxError = 0.5f }, Floor(0, 0, floorSize, floorSize)) { Volumes = holes };
            yield return new($"{holes.Count} holes of {cells} in one region, triangles only", small with { EdgeMaxError = 0.5f, VertsPerPoly = 3 }, Floor(0, 0, floorSize, floorSize)) { Volumes = holes };
        }

        var crate = Box(new(3, 0, 3), new(5, 1, 5));
        yield return new("crate to climb", n with { AgentMaxClimb = 1.2f }, Join(Floor(0, 0, 9, 8), crate));
        yield return new("crate too high", n, Join(Floor(0, 0, 9, 8), crate));
        yield return new("blocker", n, Floor(0, 0, 9, 8)) { Blockers = crate, Volumes = { Volume(2.9f, 2.9f, 5.1f, 5.1f, -0.9f, 1.1f) } };
        yield return new("blocker that is low", n, Floor(0, 0, 9, 8))
            { Blockers = Box(new(3, -2, 3), new(5, 0.4f, 5)), Volumes = { Volume(2.7f, 2.7f, 5.3f, 5.3f, -2.9f, 0.5f) } };
        yield return new("blockers across the edge and outside", n, Floor(0, 0, 9, 8))
        {
            Blockers = Join(Box(new(-2, -1, 3), new(2, 3, 5)), Box(new(20, 0, 0), new(22, 9, 2))),
            Volumes = { Volume(-2.1f, 2.9f, 2.1f, 5.1f, -2, 4), Volume(19.9f, -0.1f, 22.1f, 2.1f, -1, 10) },
        };
        yield return new("volume in the shape of a diamond", small, Floor(0, 0, 12, 12))
            { Volumes = { new(new Vector2[] { new(6, 2.2f), new(9.7f, 6), new(6, 9.9f), new(2.1f, 6) }, -1, 1) } };
        yield return new("volume above the floor", small, Floor(0, 0, 8, 8)) { Volumes = { Volume(2, 2, 6, 6, 1, 3) } };

        yield return new("two floors", n, Join(Floor(0, 0, 6, 6), Floor(1, 1, 5, 7, 3)));
        yield return new("low ceiling", n, Join(Floor(0, 0, 8, 6), Box(new(2, 1.2f, 1), new(5, 1.4f, 5))));
        yield return new("ceiling of just the height", n, Join(Floor(0, 0, 8, 6), Box(new(2, 1.9f, 1), new(5, 2.4f, 5))));
        yield return new("corridors", n with { AgentRadius = 0.5f }, Join(Floor(0, 0, 4, 4), Floor(4, 1, 8, 1.8f), Floor(8, 0, 12, 4), Floor(4, 2, 8, 3.4f)));
        yield return new("spiral", n with { RegionMergeSize = 200 }, Spiral(3));
        yield return new("spiral, large", RecastSettings.Large, Spiral(4));

        // The border and what only it leads to: vertices that are taken out again, and edges marked for the next tile
        var bordered = small with { BorderSize = 3 };
        yield return new("border", bordered, Floor(0, 0, 14, 12));
        yield return new("border, triangles only", bordered with { VertsPerPoly = 3 }, Floor(0, 0, 14, 12));
        yield return new("border with regions meeting at it", bordered with { RegionMergeSize = 0 }, FloorWithHoles(22, 22, grid));
        yield return new("border with large polygons", bordered with { RegionMergeSize = 0, VertsPerPoly = 12 }, FloorWithHoles(22, 22, grid));
        yield return new("border with pillars near it", bordered with { RegionMergeSize = 0 },
            FloorWithHoles(24, 14, (6, 5, 2, 2), (12, 5, 2, 2), (17, 5, 2, 2)));
        yield return new("border with pillars near it, triangles only", bordered with { RegionMergeSize = 0, VertsPerPoly = 3 },
            FloorWithHoles(24, 14, (6, 5, 2, 2), (12, 5, 2, 2), (17, 5, 2, 2)));
        yield return new("border with pillars near it, large polygons", bordered with { RegionMergeSize = 0, VertsPerPoly = 12 },
            FloorWithHoles(24, 14, (6, 5, 2, 2), (12, 5, 2, 2), (17, 5, 2, 2)));
        yield return new("border with a volume", bordered, Floor(0, 0, 14, 12)) { Volumes = { Volume(5, -1, 9, 7, -1, 1) } };
        yield return new("border and nothing else", bordered, Floor(0, 0, 3, 3));

        yield return new("nothing walkable", n, Ramp(0, 0, 2, 5, 0, 20));
        yield return new("too narrow for a cell", n, Floor(0, 0, 0.05f, 5));
        yield return new("too short for a cell", n, Floor(0, 0, 5, 0.05f));
        yield return new("no area", n, new() { new(0, 0, 0), new(5, 0, 5), new(5, 0, 5), new(1, 1, 1), new(1, 1, 1), new(1, 1, 1) });
        yield return new("far too high", n, Join(Floor(0, 0, 3, 3), Floor(0, 0, 3, 3, 200_000)));
        yield return new("not numbers", n, Join(Floor(0, 0, 5, 5), new[] { new Vector3(1, float.NaN, 1), new(3, 1, 4), new(4, 1, 1), new(float.NaN, 0, 3), new(3, 1, 4), new(4, 1, 1) }));
        yield return new("more layers than fit", small, Enumerable.Range(0, 70).SelectMany(i => Floor(0, 0, 4, 4, i * 3)).Concat(Ramp(4, 0, 100, 4, 0, 70 * 3)).ToList());
        yield return new("70 layers", small, Enumerable.Range(0, 70).SelectMany(i => Floor(0, 0, 0.5f, 0.5f, i * 3)).Concat(Floor(0.5f, 0, 1, 0.5f, 207)).ToList());

        // Cut by the bounds, which only follow a blocker's corners that are above the map
        yield return new("wall across the whole map", small, Floor(0, 0, 10, 8))
            { Blockers = Box(new(3, -4, -3), new(5, 6, 12)), Volumes = { Volume(2.9f, -3, 5.1f, 12, -5, 7) } };
        yield return new("wall across a map with steps", small, Join(Floor(0, 0, 6, 8), Floor(6, 0, 10, 8, 0.5f), Floor(1, 1, 4, 4, 3)))
            { Blockers = Box(new(-3, -4, 5), new(12, 6, 6)) };
        yield return new("other areas", small, Floor(0, 0, 14, 12))
        {
            Volumes =
            {
                Volume(1, 1, 5, 5, -1, 1) with { Area = 5 }, Volume(3, 3, 9, 7, -1, 1) with { Area = 0x47, Mask = 0x0A },
                Volume(8, 6, 12, 10, -1, 1) with { Area = 0x3C, Mask = 0x07 }, Volume(4, 6, 7, 10, -1, 1), Volume(5, 7, 10, 11, -1, 1) with { Area = 9 },
            },
        };
        yield return new("volume from the height of the floor", small, Join(Floor(0, 0, 8, 8), Floor(0, 0, 1, 1, 2)))
            { Volumes = { Volume(2, 2, 6, 6, 0.25f, 1) with { Area = 5 }, Volume(4, 4, 7, 7, -1, 0) with { Area = 7 } } };
        yield return new("volume over the first column and row", small, Floor(0, 0, 8, 8))
            { Volumes = { Volume(-1, -1, 0.4f, 9, -1, 1), Volume(-1, -1, 9, 0.4f, -1, 1), Volume(7.6f, -1, 9, 9, -1, 1) } };
        yield return new("volume with a corner that isn't a number", small, Floor(0, 0, 8, 8))
            { Volumes = { new(new Vector2[] { new(1, 1), new(1, 6), new(float.NaN, 6), new(6, 1) }, -1, 1), new(new Vector2[] { new(3, float.NaN), new(2, 7), new(7, 7) }, -1, 1) } };
        for (int corner = 0; corner < 3; corner++)
        for (int axis = 0; axis < 3; axis++)
        {
            var broken = new Vector3[] { new(1, 1, 1), new(2, 1, 4), new(4, 1.5f, 1) };
            broken[corner][axis] = float.NaN;
            yield return new($"corner {corner} not a number on axis {axis}", small, Join(broken, Floor(0, 0, 5, 5)));
        }
        foreach (int layers in new[] { 63, 64 })
            yield return new($"{layers} layers", small with { RegionMinSize = 0 }, Enumerable.Range(0, layers).SelectMany(i => Floor(0, 0, 1, 0.5f, i * 3)).ToList());
        yield return new("no cells, inside out", small with { CellSize = -0.2f }, Join(Floor(0, 0, 5, 5), new Vector3[] { new(1, 1, 1), new(2, 1, 2), new(3, float.NaN, 1) }));
        yield return new("border below zero", small with { BorderSize = -1 }, Floor(0, 0, 8, 6));
        yield return new("border of everything", small with { BorderSize = 1 << 30 }, Floor(0, 0, 8, 6));
        yield return new("polygons with room for too many corners", small with { VertsPerPoly = int.MaxValue }, Floor(0, 0, 8, 6));

        // Sizes that lose or gain a cell to rounding
        foreach (float cellSize in new[] { 0.2f, 0.3f, 0.45f })
        foreach (int size in new[] { 1501, 1733, 2111, 2503, 2899, 4097, 6001 })
            yield return new($"regions of {size} cells of {cellSize}", small with { CellSize = cellSize, RegionMinSize = size, RegionMergeSize = size + 7 }, Floor(0, 0, 1, 1));

        // A floor cut into strips leaves single cells: enough of them that region numbers have the border's bit
        static IEnumerable<RecastVolume> Strips(int count, float length, bool across) => Enumerable.Range(0, count).Select(i => i * 1f + 0.5f)
            .Select(at => across ? Volume(-1, at, length + 1, at + 0.5f, -1, 1) : Volume(at, -1, at + 0.5f, length + 1, -1, 1));
        yield return new("more regions than the border's bit", small with { AgentRadius = 0, RegionMinSize = 0, RegionMergeSize = 0 }, Join(Floor(0, 0, 260, 136), Floor(0, 0, 20, 20, 4)))
            { Volumes = Strips(260, 136, false).Concat(Strips(130, 260, true)).ToList() };

        // A corridor of one cell with more sides than are followed
        yield return new("endless corridor", small with { AgentRadius = 0, RegionMinSize = 0, RegionMergeSize = 100_000, EdgeMaxLen = 0 }, Join(Floor(0, 0, 120, 120), Floor(-6, -6, 0, 1)))
        {
            Volumes = Enumerable.Range(0, 119).Select(i => i % 2 == 0
                ? Volume(0.5f, i + 0.5f, 121, i + 1, -1, 1) : Volume(-1, i + 0.5f, 119.5f, i + 1, -1, 1)).ToList(),
        };
    }

    /// <summary>A spiral ramp around the Y axis, so that a region can come to lie above itself.</summary>
    private static List<Vector3> Spiral(int turns)
    {
        var spiral = new List<Vector3>();
        Vector3 Point(int i, float radius) => new(radius * MathF.Cos(i * MathF.PI / 8), i * 0.2f, radius * MathF.Sin(i * MathF.PI / 8));
        for (int i = 0; i < turns * 16; i++)
            spiral.AddRange(Quad(Point(i, 2), Point(i + 1, 2), Point(i + 1, 5), Point(i, 5)));
        return spiral;
    }
}

/// <summary>A terrain, platforms, boxes and loose triangles, with settings around the usual ones.</summary>
public static class RecastRandom
{
    public static RecastCase Case(int seed)
    {
        var random = new Random(seed);
        float Between(float min, float max) => min + (max - min) * random.NextSingle();
        bool Sometimes(double chance) => random.NextDouble() < chance;

        // On a grid, many distances and heights are equal, which shows in what order they are taken
        float grid = Sometimes(0.5) ? 0.5f : 0;
        float Snap(float value) => grid > 0 ? MathF.Round(value / grid) * grid : value;
        float Coordinate(float max) => Snap(Between(0, max));

        float size = Between(4, 16);
        var triangles = new List<Vector3>();
        if (Sometimes(0.6))
        {
            int cells = random.Next(2, 9);
            float roughness = Between(0, 3);
            var heights = new Vector3[(cells + 1) * (cells + 1)];
            for (int i = 0; i < heights.Length; i++)
                heights[i] = new(i % (cells + 1) * size / cells, Snap(Between(0, roughness)), i / (cells + 1) * size / cells);
            for (int z = 0; z < cells; z++)
            for (int x = 0; x < cells; x++)
            {
                int at = z * (cells + 1) + x;
                if (!Sometimes(0.1))
                    triangles.AddRange(RecastShapes.Quad(heights[at], heights[at + cells + 1], heights[at + cells + 2], heights[at + 1]));
            }
        }
        for (int i = random.Next(6); i >= 0; i--)
        {
            float x = Coordinate(size), z = Coordinate(size), y = Snap(Between(-1, 5));
            triangles.AddRange(RecastShapes.Ramp(x, z, x + Snap(Between(0.5f, size)), z + Snap(Between(0.5f, size)), y, Sometimes(0.5) ? y : y + Snap(Between(-3, 3))));
        }
        for (int i = random.Next(12); i > 0; i--)
        {
            var min = new Vector3(Coordinate(size), Snap(Between(-1, 3)), Coordinate(size));
            triangles.AddRange(RecastShapes.Box(min, min + new Vector3(Snap(Between(0.5f, 3)), Snap(Between(0.1f, 4)), Snap(Between(0.5f, 3)))));
        }
        for (int i = Sometimes(0.3) ? random.Next(30) : 0; i > 0; i--)
            for (int k = 0; k < 3; k++)
                triangles.Add(new(Coordinate(size), Snap(Between(-1, 4)), Coordinate(size)));

        var blockers = new List<Vector3>();
        var volumes = new List<RecastVolume>();
        for (int i = Sometimes(0.4) ? random.Next(1, 5) : 0; i > 0; i--)
        {
            // A box turned around the Y axis
            var center = new Vector3(Coordinate(size), Between(-1, 3), Coordinate(size));
            var half = new Vector3(Between(0.3f, 2), Between(0.3f, 2), Between(0.3f, 2));
            var turn = Matrix4x4.CreateRotationY(Between(0, 6)) * Matrix4x4.CreateTranslation(center);
            blockers.AddRange(RecastShapes.Box(-half, half).Select(v => Vector3.Transform(v, turn)));
            var outline = new[] { new Vector3(-half.X, 0, -half.Z), new(-half.X, 0, half.Z), new(half.X, 0, half.Z), new(half.X, 0, -half.Z) }
                .Select(v => Vector3.Transform(v * 1.1f, turn)).Select(v => new Vector2(v.X, v.Z)).ToArray();
            volumes.Add(new(outline, center.Y - half.Y - 0.9f, center.Y + half.Y + 0.1f));
        }

        var settings = new RecastSettings
        {
            CellSize = Between(0.15f, 0.5f), CellHeight = Between(0.05f, 0.3f), AgentMaxSlope = Between(20, 80), AgentHeight = Between(0.5f, 3),
            AgentRadius = Between(0, 0.8f), AgentMaxClimb = Between(0, 1.5f), RegionMinSize = random.Next(12), RegionMergeSize = random.Next(40),
            EdgeMaxLen = Sometimes(0.2) ? 0 : Between(0.5f, 14), EdgeMaxError = Between(0.3f, 3), VertsPerPoly = random.Next(3, 7),
            BorderSize = Sometimes(0.25) ? random.Next(1, 6) : 0,
        };
        if (grid > 0 && Sometimes(0.7))
            settings = settings with { CellSize = 0.25f, CellHeight = 0.125f };
        return new($"random {seed}", settings, triangles) { Blockers = blockers, Volumes = volumes };
    }

    /// <summary>A random case with settings and coordinates nobody would choose, and small holes.</summary>
    public static RecastCase Odd(int seed)
    {
        var c = Case(seed);
        var random = new Random(~seed);
        bool Sometimes(double chance) => random.NextDouble() < chance;
        float Of(params float[] values) => values[random.Next(values.Length)];

        var s = c.Settings;
        if (Sometimes(0.3)) s = s with { CellSize = Of(0.1f, 0.2f, 0.25f, 0.5f, 1, 2) };
        if (Sometimes(0.2)) s = s with { CellHeight = Of(0.01f, 0.1f, 0.5f, 1, 0.001f, 0, 1e-9f) };
        if (Sometimes(0.2)) s = s with { AgentMaxClimb = Of(0, -0.5f, 1e10f, float.NaN, float.PositiveInfinity, 3) };
        if (Sometimes(0.2)) s = s with { AgentHeight = Of(0, -1, 1e10f, float.NaN, 0.1f, 6) };
        if (Sometimes(0.2)) s = s with { AgentRadius = Of(0, -1, 1e10f, float.NaN, 0.1f, 2) };
        if (Sometimes(0.2)) s = s with { AgentMaxSlope = Of(0, -30, 90, 120, 180, float.NaN, 45) };
        if (Sometimes(0.2)) s = s with { EdgeMaxLen = Of(0, -1, 1e10f, 20000, float.NaN, 0.3f, 0.5f) };
        if (Sometimes(0.2)) s = s with { EdgeMaxError = Of(0, -1, 1e10f, float.NaN, 0.1f, 5, 10, 2) };
        if (Sometimes(0.2)) s = s with { RegionMinSize = (int)Of(0, -1, 50000, 1000, 1) };
        if (Sometimes(0.4)) s = s with { RegionMergeSize = (int)Of(0, -1, 50000, 1000, 1) };
        if (Sometimes(0.2)) s = s with { VertsPerPoly = random.Next(3, 20) };
        if (Sometimes(0.3)) s = s with { BorderSize = random.Next(12) };

        var triangles = c.Triangles;
        if (Sometimes(0.25))
        {
            for (int i = random.Next(1, 4); i > 0; i--)
            {
                int at = random.Next(triangles.Count), axis = random.Next(3);
                var point = triangles[at];
                point[axis] = axis == 1 ? Of(float.NaN, 1e6f, 1e9f, float.PositiveInfinity, float.NegativeInfinity, -0f, 1e-40f) : Of(float.NaN, 1e6f, 200, -50, -0f, 1e-40f);
                triangles[at] = point;
            }
        }

        var move = Sometimes(0.2) ? new Vector3(Of(0, 1000, -5000), Of(0, 1000, -5000), Of(0, 1000, -5000)) : Vector3.Zero;
        var volumes = c.Volumes.Select(v => new RecastVolume(v.Outline.Select(p => p + new Vector2(move.X, move.Z)).ToArray(), v.MinY + move.Y, v.MaxY + move.Y)).ToList();
        for (int i = Sometimes(0.4) ? random.Next(1, 40) : 0; i > 0; i--)
        {
            var corner = new Vector2(random.Next(1, 40), random.Next(1, 40)) * s.CellSize;
            float size = random.Next(1, 4) * s.CellSize;
            volumes.Add(new(new[] { corner, corner + new Vector2(0, size), corner + new Vector2(size), corner + new Vector2(size, 0) }, -100, 100));
        }

        // A point far away must not take gigabytes
        float Extent(Func<Vector3, float> axis) => triangles.Select(axis).Where(float.IsFinite).Max() - triangles.Select(axis).Where(float.IsFinite).Min();
        float area = Extent(v => v.X) * Extent(v => v.Z);
        while (area / s.CellSize / s.CellSize > 1e6)
            s = s with { CellSize = s.CellSize * 2 };
        return new($"odd {seed}", s, triangles.Select(v => v + move).ToList()) { Blockers = c.Blockers.Select(v => v + move).ToList(), Volumes = volumes };
    }
}

/// <summary>Contours that RcMeshs.BuildPolyMesh gets by itself: shapes that BuildContours seldom or never makes.</summary>
public static class RecastMeshes
{
    /// <summary>A contour's corners as X, Y, Z and the region behind the edge, with its flags.</summary>
    private sealed record Contour(int Reg, int Area, int[] Verts);

    private sealed record Set(string Name, int Border, int Width, int Height, int Nvp, List<Contour> Contours);

    public static byte[] Run()
    {
        var text = new StringBuilder();
        var console = Console.Out;
        Console.SetOut(TextWriter.Null);
        foreach (var set in Enumerable.Range(1, 120).Select(Random).Concat(Large()))
        {
            object values = null;
            try
            {
                values = RecastRunner.Values(RecastRunner.MeshValues(Build(set)).ToArray());
            }
            catch (Exception)
            {
                // The Rust must fail too
            }
            // The test makes the large ones itself
            bool large = set.Contours.Sum(c => c.Verts.Length) > 10_000;
            text.Append(JsonSerializer.Serialize(new { set.Name, set.Border, set.Width, set.Height, set.Nvp, Contours = large ? null : set.Contours, Mesh = values })).Append('\n');
        }
        Console.SetOut(console);
        return Encoding.UTF8.GetBytes(text.ToString());
    }

    private static RcPolyMesh Build(Set set)
    {
        var contours = new RcContourSet { cs = 0.3f, ch = 0.2f, borderSize = set.Border, width = set.Width, height = set.Height, maxError = 1.3f };
        contours.conts.AddRange(set.Contours.Select(c => new RcContour { verts = c.Verts, nverts = c.Verts.Length / 4, reg = c.Reg, area = c.Area }));
        return RcMeshs.BuildPolyMesh(new RcContext(), contours, set.Nvp);
    }

    private static Contour Of(params (int X, int Z)[] corners) => new(1, 63, corners.SelectMany(c => new[] { c.X, 5, c.Z, 0 }).ToArray());

    private static IEnumerable<Set> Large()
    {
        // Strips one cell wide with a corner at each cell, stacked: more edges than an index of 16 bits can tell apart
        const int length = 50;
        var strips = Enumerable.Range(0, 650).Select(i => Of(Enumerable.Range(0, length).Select(x => (x, i + 1))
            .Concat(Enumerable.Range(0, length).Select(x => (length - 1 - x, i))).ToArray()));
        yield return new("strips", 0, 100, 100, 3, strips.ToList());

        // Up to the most corners there can be
        var triangles = Enumerable.Range(0, 21_843).Select(i => (X: i % 200 * 3, Z: i / 200 * 3)).Select(p => Of((p.X, p.Z), (p.X, p.Z + 2), (p.X + 2, p.Z))).ToList();
        yield return new("65533 corners", 0, 100, 100, 6, triangles.Append(Of((0, 900), (0, 902), (2, 902), (2, 900))).ToList());
        yield return new("65534 corners", 0, 100, 100, 6, triangles.Append(Of((0, 900), (0, 902), (1, 902), (2, 902), (2, 900))).ToList());
    }

    private static Set Random(int seed)
    {
        var random = new Random(seed);
        bool Sometimes(double chance) => random.NextDouble() < chance;

        var contours = new List<Contour>();
        double flagged = Sometimes(0.3) ? 0 : random.NextDouble() * 0.6;
        void Add(IEnumerable<(int X, int Z)> corners)
        {
            var verts = corners.SelectMany(c => new[]
            {
                c.X, Sometimes(0.9) ? 5 : random.Next(12), c.Z,
                random.Next(4) | (Sometimes(flagged) ? RcRecast.RC_BORDER_VERTEX : 0) | (Sometimes(0.2) ? RcRecast.RC_AREA_BORDER : 0),
            }).ToArray();
            if (verts.Length >= 12 || Sometimes(0.1))
                contours.Add(new(random.Next(5), random.Next(3), verts));
        }

        switch (seed % 5)
        {
            case 0: // Any corners
            {
                int range = Sometimes(0.5) ? random.Next(2, 6) : random.Next(5, 60);
                for (int i = random.Next(1, 6); i > 0; i--)
                    Add(Enumerable.Range(0, random.Next(20)).Select(_ => (random.Next(range), random.Next(range))));
                break;
            }
            case 1: // A grid of squares with more corners on their sides
            {
                int across = random.Next(1, 5), along = random.Next(1, 5), size = random.Next(1, 7);
                for (int i = 0; i < across * along; i++)
                {
                    if (Sometimes(0.1))
                        continue;
                    int x = i % across * size, z = i / across * size;
                    var sides = Enumerable.Range(0, size).Select(k => (x, z + k)).Concat(Enumerable.Range(0, size).Select(k => (x + k, z + size)))
                        .Concat(Enumerable.Range(0, size).Select(k => (x + size, z + size - k))).Concat(Enumerable.Range(0, size).Select(k => (x + size - k, z)));
                    Add(sides.Where((_, k) => k % size == 0 || Sometimes(0.5)).ToArray());
                }
                break;
            }
            case 2: // Triangles around a common corner
            {
                for (int i = random.Next(1, 4); i > 0; i--)
                {
                    int x = random.Next(5, 25), z = random.Next(5, 25), count = random.Next(3, 14), radius = random.Next(1, 14);
                    var ring = Enumerable.Range(0, count).Select(k => -k * 2 * MathF.PI / count)
                        .Select(angle => (x + (int)MathF.Round(radius * MathF.Cos(angle)), z + (int)MathF.Round(radius * MathF.Sin(angle)))).ToArray();
                    if (Sometimes(0.5))
                        Array.Reverse(ring);
                    for (int k = 0; k < count; k++)
                        if (!Sometimes(0.1))
                            Add(new[] { (x, z), ring[k], ring[(k + 1) % count] });
                }
                break;
            }
            case 3: // Numbers so large that their products wrap
            {
                int range = Sometimes(0.5) ? 1 << 30 : 1 << random.Next(14, 30);
                for (int i = random.Next(1, 5); i > 0; i--)
                    Add(Enumerable.Range(0, random.Next(3, 14)).Select(_ => (random.Next(range), random.Next(range))));
                break;
            }
            default: // A few corners that all contours share
            {
                var corners = Enumerable.Range(0, random.Next(4, 12)).Select(_ => (random.Next(12), random.Next(12))).ToArray();
                for (int i = random.Next(1, 20); i > 0; i--)
                    Add(Enumerable.Range(0, random.Next(3, 6)).Select(_ => corners[random.Next(corners.Length)]));
                break;
            }
        }
        return new($"random {seed}", Sometimes(0.4) ? random.Next(1, 4) : 0, random.Next(1, 30), random.Next(1, 30), Sometimes(0.2) ? 3 : random.Next(3, 13), contours);
    }
}
