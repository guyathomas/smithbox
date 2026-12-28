using System.Numerics;
using Havok;
using Havok.Shared;
using StudioCore.Editors.MapEditor;
using static Smithbox.Parity.Nav.NavOracle;

namespace Smithbox.Parity.Nav;

/// <summary>Recast, generated topology and rebuilt game-specific file graphs on a stepped surface with a mound.</summary>
public sealed class MaptoolsNavGenerate : IFixtureGenerator
{
    public string Crate => "sb-navmesh";

    private static List<Vector3> Terrain()
    {
        List<Vector3> vertices = [];
        for (int floor = 0; floor < 3; floor++)
        {
            Vector3 V(int x, int z)
            {
                float y = floor switch
                {
                    0 => Math.Max(0, 3 - Math.Max(Math.Abs(x - 4), Math.Abs(z - 5))) * 0.375f,
                    1 => 1.25f + z * 0.0625f,
                    _ => -4f,
                };
                return new(x - 13 + 9.25f * floor, y, z - 5);
            }
            for (int x = 0; x < 8; x++)
                for (int z = 0; z < 10; z++)
                {
                    if (floor == 2 && x >= 5 && z < 4) continue;
                    vertices.AddRange([V(x,z), V(x,z+1), V(x+1,z+1), V(x,z), V(x+1,z+1), V(x+1,z)]);
                }
        }
        return vertices;
    }

    private static (NavGenParameters P, NavBlocker[] Blocks) Case(int id)
    {
        var p = NavGenParameters.DefaultN;
        NavBlocker[] blocks = [
            new(new(-9,-1,1), new(2,0,1), new(0,4,0), new(-1,0,2)),
            new(new(-1,0,-4), new(1,0,0), new(0,5,0), new(0,0,3)),
        ];
        return id switch
        {
            0 => (p, []),
            1 => (p with { FaceSize = 0, SnapToCollision = false }, []),
            2 => (p with { Links = true, Spill = 0.25f }, blocks),
            3 => (p.WithShape(NavFaceShape.Triangles) with { TriangleEdge = 2.5f, ContourError = 0.06f, Links = true }, []),
            4 => (p.WithShape(NavFaceShape.Triangles) with { TriangleEdge = 0, Spill = 0.6f, Simplify = true, Links = true }, blocks),
            5 => (NavGenParameters.DefaultO with { Links = true, TrianglesOnly = true }, []),
            6 => (p with { FaceSize = 1.75f, Simplify = true, SimplifyError = 0.11f, ContourError = 0.05f }, []),
            7 => (p with { Borders = [(new(-13,0,5),new(-13,0,-5)),(new(-5,0,-5),new(-5,0,5)),(new(0,0,0),new(0,1,0))] }, []),
            8 => (p with { Spill = 1.5f, Links = true, TrianglesOnly = true }, blocks),
            9 => (p with { Simplify = true, SnapToCollision = false, Spill = 0.125f, FaceSize = 0 }, []),
            10 => (p.WithShape(NavFaceShape.Triangles) with { TriangleEdge = 3.5f, SnapToCollision = false }, blocks),
            _ => throw new ArgumentException(),
        };
    }

    private static object GenerateCase(HavokDocument template, List<Vector3> vertices, int id)
    {
        var (p, blocks) = Case(id);
        var a = NavigationGenerator.GeneratePolygons(vertices, p, blocks);
        var b = NavigationGenerator.Generate(vertices, p, template.ObjectsOf<IHavokNavMeshEdit>().First(), blocks);
        var mesh = b.Mesh;
        var document = NavGenFile.Build(template, mesh);
        return new
        {
            id, a.InputTriangles, a.SnappedVertices, a.SpilledVertices, a.BorderVertices, a.ClippedFaces,
            a.ContouredFaces, a.SimplifiedVertices, a.FlippedEdges, a.RefinedEdges, b.InsideCut, b.DroppedFaces,
            b.JumpLinks, b.FallLinks, Polygons = a.Polygons.Count, Corners = Points(a.Polygons.SelectMany(q => q)),
            Vertices = Points(mesh.m_vertices.Select(v => new Vector3(v.X,v.Y,v.Z))), Faces = mesh.m_faces.Count,
            Edges = mesh.m_edges.Count, Hash = Hash(document),
        };
    }

    public void Generate(Fixtures fixtures)
    {
        var vertices = Terrain();
        List<object> worlds = [];
        foreach (var kind in NavWorld.Kinds)
        {
            var map = Read(fixtures, kind);
            var template = NavGenFile.FindTemplate(map);
            var file = map.Files.Values.First(f => f.Document == template);
            if (kind.Name == "er") template = WithInitialCaches(template);
            var cases = (kind.Name == "er" ? Enumerable.Range(0,11) : [2]).Select(i => GenerateCase(template, vertices, i)).ToList();
            worlds.Add(new { kind.Name, File = file.Name, Cases = cases });
        }
        string Error(List<Vector3> collision) => NavigationGenerator.GeneratePolygons(collision, NavGenParameters.DefaultN).Error;
        Save(fixtures,"nav_generate/generate.json", new
        {
            Worlds = worlds, Input = Points(vertices), None = Error([]), Line = Error([Vector3.Zero,Vector3.UnitX,Vector3.UnitY]),
            Small = Error([Vector3.Zero,Vector3.UnitZ,Vector3.UnitX]),
        });
    }
}
