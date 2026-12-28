using System.Numerics;
using Havok;
using Havok.Files;
using Havok.Shared;
using StudioCore.Editors.MapEditor;
using static Smithbox.Parity.Nav.NavOracle;
using static StudioCore.Editors.MapEditor.NavFaceCorner;

namespace Smithbox.Parity.Nav;

public sealed class MaptoolsNavFaces : IFixtureGenerator
{
    public string Crate => "sb-navmesh";

    public void Generate(Fixtures fixtures)
    {
        var cases = new List<object>();
        foreach (var kind in NavWorld.Kinds)
        {
            var map = Read(fixtures, kind);
            var file = map.Files.Values.First(f => f.FaceCount >= 4);
            cases.Add(Case(kind.Name, file.Name, file.Document));
            if (kind.Name == "er")
            {
                var data = HavokFile.Write(WithInitialCaches(file.Document));
                cases.Add(Case(kind.Name, "cached", HavokFile.Read(data,kind.Profile)));
            }
        }
        Save(fixtures, "nav_nvm/faces.json", new { Cases = cases, Nvm = new[] { Nvm(true), Nvm(false) } });
    }

    private static object Describe(NavFaceEditResult edit, int faceCount, int edgeCount)
    {
        string Indices(int count, Func<int,int> map) => Hash(Enumerable.Range(-1,count+4).Select(map).SelectMany(BitConverter.GetBytes).ToArray());
        if (!edit.Ok) return edit.Error;
        return new { edit.Face, edit.Joined, edit.NewVertices, edit.DataFrom, edit.GraphRebuilt, edit.Clearance, edit.FirstEdge,
            edit.LinksRemoved, edit.VerticesRemoved, edit.Opened, Edges = Indices(edgeCount, edit.EdgeMap), Faces = Indices(faceCount, edit.FaceMap),
            Hash = edit.Document != null ? Hash(edit.Document) : Hash(edit.Nvm.Write()), Mcg = edit.Mcg == null ? null : Hash(edit.Mcg.Write()) };
    }

    private static object Case(string name, string file, HavokDocument original)
    {
        var copy = NavModelEdit.Clone(original);
        var mesh = copy.ObjectsOf<IHavokNavMeshEdit>().First();
        var caches = NavUserEdges.CachesOf(mesh);
        foreach (int b in new[] { 0,2,3 })
        {
            var link = new NavUserEdgeLink(1, new Vector3(1,2,3), b, new Vector3(3,2,b), b != 2, 2, 103);
            var result = NavUserEdges.Add(mesh, caches, link);
            if (!result.Ok) throw new InvalidOperationException(result.Error);
        }
        object D(NavFaceEditResult edit) => Describe(edit,mesh.m_faces.Count,mesh.m_edges.Count);
        var edge = mesh.m_edges.First(e => e.m_oppositeFace == uint.MaxValue);
        Vector3 V(int index)
        {
            var p = mesh.m_vertices[index];
            return new Vector3(p.X, p.Y, p.Z);
        }
        var a = V(edge.m_a); var bPoint = V(edge.m_b);
        var d = bPoint - a;
        var next = (a + bPoint) / 2 + new Vector3(-d.Z, 1.3f, d.X);
        NavFaceCorner[] join = [Existing(edge.m_a, a), Existing(edge.m_b, bPoint), New(next)];
        var added = NavFaceAdd.Build(copy,join);
        if (!added.Ok) throw new InvalidOperationException(added.Error);
        var detached = NavFaceAdd.Build(copy, [New(new(31,4,17)),New(new(32,5,18)),New(new(34,3,16))]);
        var faces = new[] { 0,1,mesh.m_faces.Count / 2,mesh.m_faces.Count - 1 };
        return new { Name = name, File = file, Initial = Hash(copy), A = edge.m_a, B = edge.m_b, Next = new[] {next.X,next.Y,next.Z},
            Joined = D(added), Detached = D(detached), Connected = D(NavFaceAdd.Build(copy, join, _ => true)),
            Removed = faces.Select(f => D(NavFaceRemove.Build(copy,f))).ToArray() };
    }

    private static object Nvm(bool big)
    {
        var map = LegacyNavWorld.Map(big);
        var mesh = map.Rooms[0].Nvm;
        object D(NavFaceEditResult edit) => Describe(edit,mesh.Triangles.Count,0);
        var corners = new[] { Existing(0, default),Existing(1, default),New(new Vector3(1,0,-4)) };
        var added = NvmFaceAdd.Build(mesh,corners);
        return new { Big = big, Joined = D(added), Taken = D(NvmFaceAdd.Build(added.Nvm, corners)),
            Removed = new[] { 0,1,3,5,32,33,38,39 }.Select(t => D(NvmFaceRemove.Build(map,map.Rooms[0],t))).ToArray() };
    }
}
