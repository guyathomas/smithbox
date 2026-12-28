using System.Numerics;
using SoulsFormats;
using StudioCore.Editors.MapEditor;
using static StudioCore.Editors.MapEditor.EdgeAuthoring;
using static StudioCore.Editors.MapEditor.EdgeHandleKind;

namespace Smithbox.Parity;

/// <summary>Check the exact bytes at each operation, including untouched unknown fields.</summary>
public sealed class MaptoolsEdge : IFixtureGenerator
{
    public string Crate => "sb-mapfiles";
    private static float[] Values(Vector3 v) => [v.X, v.Y, v.Z];

    public void Generate(Fixtures fixtures)
    {
        List<object> states = [];
        EDGE Save(string name, EDGE file)
        {
            fixtures.Bytes($"edge_edit/{name}.edge", file.Write());
            var handles = EdgeHandles.Build(file).Select(h => new {
                h.Kind, Position = Values(h.Position), h.Points, End = GetChainEnd(h).ToString()
            });
            var issues = EdgeChecks.Check(file);
            states.Add(new { Name = name, Handles = handles.ToArray(), Issues = issues });
            return file;
        }
        EdgeHandle Pick(EDGE e, int entry, int point, EdgeHandleKind kind = Vertex) =>
            EdgeHandles.Find(EdgeHandles.Build(e), kind, new EdgePointRef(entry, point));

        var hang = EDGE.EdgeType.Hang;
        var hug = EDGE.EdgeType.Hug;
        var edge = CreateFile("h000123");
        var x = Vector3.UnitX;
        var y = Vector3.UnitY;
        var z = Vector3.UnitZ;
        edge = Save("hang", AddChain(edge, hang, x, y, out _));
        edge = Save("wall", AddChain(edge, hug, x, y, out _));
        edge = Save("grapple", AddGrapple(edge, x + z, new(2, 3, -1), out _));
        edge = Save("pull", SetPullPoint(edge, 0, true, y));
        edge = Save("move", EdgeHandles.Move(edge, Pick(edge, 0, 1, Grapple), new(1, 2, 3)));
        edge = Save("remove_pull", DeletePoint(edge, Pick(edge, 0, 3, Pull)));
        edge = Save("extend", Extend(edge, Pick(edge, 1, 2), y + z, out _));
        edge = Save("extend_head", Extend(edge, Pick(edge, 1, 1), x + y, out _));
        edge = Save("shared", EdgeHandles.Move(edge, Pick(edge, 2, 2), y * 2));
        edge = Save("split", Split(edge, 2, 2));
        edge = Save("remove_point", DeletePoint(edge, Pick(edge, 2, 2)));
        edge = Save("chain", AddChain(edge, hang, z * 4, x * 4, out var start, 7));
        edge = Save("join", Join(edge, Pick(edge, start, 2), Pick(edge, 1, 1), out _));
        var last = ChainOf(edge, 2).Last();
        edge = Save("loop", Join(edge, Pick(edge, last, 2), Pick(edge, ChainOf(edge, 2).First(), 1), out _));
        edge = Save("remove_chain", DeleteChain(edge, 2));
        edge = Save("object", AddGrapple(edge, x, -z, out _, ObjectDefaults.Variation(EDGE.EdgeType.Grapple)));

        edge.Edges[0].V2 = edge.Edges[0].V1;
        edge.Edges[0].Unk2C = 1;
        edge.Edges[1].V3 = y;
        edge.Edges[2].V3 = x;
        edge.Edges[2].Unk36 = 6;
        edge.Edges.Add(edge.Edges[2].Clone());
        edge.Edges.Add(new EDGE.Edge { Type = hang, V1 = z, V2 = z, Unk30 = 8 });
        edge.Edges.Add(new EDGE.Edge { Type = hang, V1 = x, V2 = y, Unk30 = 7 });
        edge.Edges.Add(new EDGE.Edge { Type = hang, V1 = y, V2 = x + z * 0.021f, Unk30 = 7 });
        Save("broken", edge);
        Save("fixed", EdgeChecks.FixAll(edge, y, out int count));

        var rng = new Random(337);
        Vector3 V() => new(rng.NextSingle(), rng.NextSingle(), rng.NextSingle());
        List<object> rays = [];
        for (int i = 0; i < 80; ++i)
        {
            var origin = V();
            var direction = Vector3.Normalize(V() - origin);
            var a = i % 6 == 0 ? origin : V();
            var b = i % 4 == 0 ? a : V();
            var r = rng.NextSingle() * .35f;
            rays.Add(new {
                O = Values(origin), D = Values(direction), A = Values(a), B = Values(b), R = r,
                Sphere = EdgeHandles.RaySphere(origin, direction, a, r),
                Segment = EdgeHandles.RaySegment(origin, direction, a, b, r)
            });
        }
        fixtures.Json("edge_edit/edits.json", new { States = states, Count = count, Rays = rays });
    }
}
