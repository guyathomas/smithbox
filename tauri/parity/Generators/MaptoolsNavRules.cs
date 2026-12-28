using System.Numerics;
using Havok;
using Havok.Files;
using Havok.Shared;
using StudioCore.Editors.MapEditor;
using static Smithbox.Parity.Nav.NavOracle;
using Volume = Havok.hk2019.hkaiNavVolume;

namespace Smithbox.Parity.Nav;

/// <summary>Reference edits on the eight generated maps, plus a mesh with real initial clearance caches.</summary>
public sealed class MaptoolsNavRules : IFixtureGenerator
{
    public string Crate => "sb-navmesh";

    public void Generate(Fixtures fixtures)
    {
        var worlds = new List<object>();
        foreach (var kind in NavWorld.Kinds)
        {
            var map = Read(fixtures, kind);
            var issues = Issues(NavigationValidator.Validate(map));
            var file = map.Files.Values.First(f => f.FaceCount >= 4);
            var mesh = file.Mesh;
            var points = mesh.m_vertices.Select(v => new Vector3(v.X, v.Y, v.Z)).ToArray();
            var edit = new NavVertexFile(map.Nva.Navmeshes[0], file, Matrix4x4.CreateTranslation(8, 4, -2));
            var weights = edit.Falloff(edit.WorldVertex(0), 1.5f, 4f);
            edit.MoveWorld(weights, new Vector3(1.25f, 2, -0.125f));
            edit.OffsetWorld([(2, Vector3.UnitX), (0, new Vector3(0, 0.5f, 1))]);
            var moved = NavVertexEdit.Build(file.Document, edit.Vertices);
            var graph = NavCostGraph.Of(moved);
            string graphHash = null;
            if (graph != null)
            {
                var copy = NavModelEdit.Clone(file.Document);
                NavCostGraph.Rebuild(NavCostGraph.Of(copy), copy.ObjectsOf<IHavokNavMeshEdit>().First(), 3);
                graphHash = Hash(copy);
            }
            object cache = null;
            if (kind.Name == "er") cache = Cached(fixtures, file.Document);
            var links = Links(file.Document);
            var n = map.Nva.Navmeshes[0];
            n.FaceCount += 7;
            n.FaceDataIndex = -14;
            n.Unk4C |= 1;
            map.Nva.Navmeshes[1].NameID = n.NameID;
            file.BinderId = 57;
            if (n.GateNodes.Count > 0) n.GateNodes[0].ConnectedNavmeshIndex = -3;
            if (map.Nva.Connectors.Count > 0)
            {
                var c = map.Nva.Connectors[0];
                c.TargetNameID = -235;
                if (c.NavMeshConnections.Count > 0) c.NavMeshConnections[0].FaceIndex = -16;
            }
            worlds.Add(new { kind.Name, File = file.Name, Issues = issues, Edited = Issues(NavigationValidator.Validate(map)),
                Moved = Hash(moved), edit.MovedCount, Vertices = Points(edit.Vertices), Graph = graphHash, Cache = cache, Links = links });
        }
        Save(fixtures, "nav_rules/rules.json", new { Worlds = worlds, Volumes = Volumes(), Blockers = Blockers() });
    }

    private static object Cached(Fixtures fixtures, HavokDocument document)
    {
        var copy = WithInitialCaches(document);
        var mesh = copy.ObjectsOf<IHavokNavMeshEdit>().First();
        fixtures.Bytes("nav_rules/cached.hkx", HavokFile.Write(copy));
        var vertices = mesh.m_vertices.Select(v => new Vector3(v.X, v.Y, v.Z)).ToArray();
        vertices[0] += new Vector3(1.75f, 1f, -0.25f);
        vertices[3] += new Vector3(0, 0.5f, 1f);
        var moved = NavVertexEdit.Build(copy, vertices, out var summary);
        return new { Hash = Hash(moved), Summary = summary, Links = Links(copy) };
    }

    private static object Links(HavokDocument document)
    {
        var copy = NavModelEdit.Clone(document);
        var mesh = copy.ObjectsOf<IHavokNavMeshEdit>().First();
        var caches = NavUserEdges.CachesOf(mesh);
        int[] from = [1, 3, 2, 0, 3, 2], to = [3, 1, 1, 1, 0, 3];
        var links = from.Select((a, i) => new NavUserEdgeLink(a, new Vector3(a, i, 3), to[i],
            new Vector3(to[i], 0, i), (i % 2) == 0, 2 + i, (byte)(121 + i))).ToArray();
        var steps = new List<object>();
        object State() => new { Hash = Hash(copy), Problem = NavUserEdges.Check(mesh, caches), Mismatched = NavUserEdges.MismatchedBlocks(mesh, caches) };
        foreach (var link in links)
        {
            var step = NavUserEdges.Add(mesh, caches, link);
            if (!step.Ok) throw new InvalidOperationException(step.Error);
            steps.Add(State());
        }
        for (int i = 0; i < links.Length; i++)
        {
            var step = NavUserEdges.Remove(mesh, caches, mesh.m_edges.Count - 1 - i % 2);
            if (!step.Ok) throw new InvalidOperationException(step.Error);
            steps.Add(State());
        }
        copy = NavModelEdit.Clone(document);
        mesh = copy.ObjectsOf<IHavokNavMeshEdit>().First();
        var batch = NavUserEdges.AddAll(mesh, links);
        return new { Steps = steps, Batch = batch.Ok ? Hash(copy) : null };
    }

    private static object Volumes()
    {
        var v = new Volume { m_quantizationScale = new(1.5f, 2, 3, 0), m_quantizationOffset = new(-17, 1, 7, 0) };
        v.m_res[0] = 13; v.m_res[1] = 8; v.m_res[2] = 11;
        for (ushort x = 0; x < 13; x++)
            for (ushort z = 0; z < 11; z++)
            {
                if ((x + z) % 7 == 0) continue;
                var c = new Volume.Cell();
                c.m_min[0] = x; c.m_min[1] = (ushort)((x * z) % 4); c.m_min[2] = z;
                c.m_max[0] = (ushort)(x + 1); c.m_max[1] = (ushort)(8 - (x + z) % 4); c.m_max[2] = (ushort)(z + 1);
                v.m_cells.Add(c);
            }
        return new[] { 1, 2, 5, 7, 13, 128 }.Select(n => Points(NavVolumeEnvelope.Build(v, n).SelectMany(line => new[] { line.A, line.B }))).ToArray();
    }

    private static object Blockers()
    {
        var box = new NavBlocker(new(0, 2, 0), new(3, 0, 1), new(0, -2, 0), new(-1, 0, 3)).Widened(0.25f, 1);
        var pieces = box.Outside([new(-4, 1, -4), new(-4, 1, 5), new(5, 1, 5), new(5, 1, -4)]);
        return new { Corners = Points(box.Corners()), Triangles = Points(box.Triangles()), Outside = pieces.Select(Points).ToArray() };
    }
}
