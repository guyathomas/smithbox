using System.Numerics;
using SoulsFormats;
using StudioCore.Editors.MapEditor;
using static Smithbox.Parity.Nav.NavOracle;

namespace Smithbox.Parity.Nav;

/// <summary>Five meshes share six gate runs, including a seam interrupted by a hole.</summary>
public sealed class MaptoolsNavNgp : IFixtureGenerator
{
    public string Crate => "sb-navmesh";

    public void Generate(Fixtures fixtures) => Save(fixtures, "nav_ngp/edits.json", new[] {
        Case(fixtures,NgpGameProfile.DS2), Case(fixtures,NgpGameProfile.DS2S) });

    private static NGP.Mesh Tile(int index)
    {
        var polygons = new List<IReadOnlyList<Vector3>>();
        Vector3 V(int x, int z)
        {
            x += index % 3 * 4;
            z += index / 3 * 5;
            return new(x, x * 0.125f + z * 0.25f, z);
        }
        for (int z = 0; z < 5; z++)
        for (int x = 0; x < 4; x++)
        {
            if (index == 1 && x == 0 && z == 2) continue;
            polygons.Add([V(x,z), V(x,z+1), V(x+1,z+1), V(x+1,z)]);
        }
        return NgpModelEdit.FromPolygons(polygons, 3789 + 7300 * index);
    }

    private static object Case(Fixtures fixtures,NgpGameProfile profile)
    {
        var indices = Enumerable.Range(0,5).ToArray();
        var ngp = new NGP { Version=profile.Version, MapId=NGP.Ids.Map(18), Meshes=indices.Select(Tile).ToList() };
        ngp = NgpRebuild.Rebuild(ngp, indices);
        ngp.Gates[^1].Position += new Vector3(0.01f,0.01f,-0.02f);
        var parts = indices.Select(i=>new NgpReader.PartInfo($"mesh{i}", $"n{(i==0?17:12)}_{i:D2}05",null)).ToList();
        var world = Matrix4x4.CreateTranslation(11,-3,5);
        var map = NgpReader.Build("m12_01_00_00",profile,ngp,parts,world);
        fixtures.Bytes($"nav_ngp/{profile.Game}.ngp",ngp.Write());
        var issues = Issues(NgpValidator.Validate(map));
        var names = NgpModelEdit.NewNames(map,["n12_0500_0000"]);
        var modified = NgpEdit.WithFlags(ngp,new Dictionary<(int,int),uint> {
            [(0,2)] = 0x27, [(1,3)] = 0x47, [(2,11)] = 0x877, [(4,18)] = 0x512, [(-1,7)] = 55,
        });
        var editedMap = NgpReader.Build(map.MapId,profile,modified,parts,world);
        var flags = Hash(modified.Write());
        var warnings = Issues(NgpValidator.Validate(editedMap));
        var positions = ngp.Meshes[1].Vertices.Select((p,i)=>p + new Vector3(i%2*0.07f,0.21f,i%3*0.25f)).ToList();
        var moved = NgpEdit.WithVertices(ngp,new Dictionary<int,IReadOnlyList<Vector3>> { [1]=positions });
        var added = NgpModelEdit.WithMeshAdded(ngp,Tile(5));
        var replaced = NgpModelEdit.WithMeshReplaced(ngp,2,NgpModelEdit.Moved(ngp.Meshes[0],new Vector3(8,1,0)));
        var removed = NgpModelEdit.WithMeshRemoved(ngp,1);
        var layers = Enum.GetValues<NavOverlayLayer>().ToHashSet();
        var overlays = Enum.GetValues<NgpColorBy>().Select(by=>LegacyNavWorld.Overlay(
            NgpOverlayBuilder.Build(editedMap,layers,by,m=>m.Index!=3,1,m=>m.Index==1?positions:null))).ToArray();
        var hit = NgpOverlayBuilder.Pick(map,new Vector3(16.125f,25,8.7f),-Vector3.UnitY);
        var gate = NgpOverlayBuilder.PickGate(map,map.Place(ngp.Gates[0].Position) + new Vector3(0,12,0),-Vector3.UnitY,0.3f);
        var boxes = NgpGeometry.FacesInBoxes(map,[(Matrix4x4.CreateScale(2,3,4)*world,new(1,0,0.5f),new(3,1,1))],0.2f);
        var kept = boxes.Select(b=>new[] {b.Mesh,b.Face}).ToArray();
        var rebuilt = NgpRebuild.Rebuild(ngp,[1,3]);
        modified.MapId ^= 32;
        modified.Meshes[2].Id ^= 512;
        modified.Meshes[0].Faces[4].HalfEdge2 = 64537;
        modified.Meshes[0].Faces[6].HalfEdge3 ^= 1;
        modified.Meshes[1].Faces[10].V2 = -7;
        modified.Meshes[3].BoundingBoxMin -= Vector3.One;
        modified.Meshes[4].SplitTreeRoot = new() { FaceIndices = [99,15] };
        modified.Gates[0].Id ^= 8;
        modified.Gates[1].MeshAId ^= 23;
        modified.GateLinks[0].TargetGate = 90;
        modified.GateEdgeRefs[^1] = 0;
        var damaged = Issues(NgpValidator.Validate(editedMap));
        return new { profile.Game, issues, flags, warnings, names.Model,names.Part, damaged, overlays, kept, gate,
            Hit = Points([hit.Point]), Mesh = hit.Mesh.Index, hit.Face, Highlight = LegacyNavWorld.Overlay(NgpOverlayBuilder.Highlight(map,hit)),
            Moved=Hash(moved.Write()), Added=Hash(added.Write()), Replaced=Hash(replaced.Write()), Removed=Hash(removed.Write()), Rebuilt=Hash(rebuilt.Write()) };
    }
}
