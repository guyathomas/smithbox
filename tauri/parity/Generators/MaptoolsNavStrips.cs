using System.Numerics;
using SoulsFormats;
using StudioCore.Editors.MapEditor;
using static Smithbox.Parity.Nav.NavOracle;

namespace Smithbox.Parity.Nav;

/// <summary>Joined, bridged and detached ladder landings and drops across multiple triangulations.</summary>
public sealed class MaptoolsNavStrips : IFixtureGenerator
{
    public string Crate => "sb-navmesh";

    public void Generate(Fixtures fixtures)
    {
        var cases = new List<object>();
        foreach (var same in new[] { true,false })
        foreach (var shift in new[] { 0f, -0.75f, 0.45f, 1.35f })
        {
            var ngp = Platforms(same,shift);
            var ladders = new[] {
                (new Vector3(0,0,0),Vector3.UnitZ,5f,-1),
                (new Vector3(0.33f,0.1f,0.09f),new Vector3(0.25f,0.3f,1),4.9f,-1),
                (new Vector3(0.91f,-0.15f,0.02f),new Vector3(-0.07f,0,1),5.1f,-1),
                (new Vector3(12,0,0),Vector3.UnitZ,7.6f,0),
                (new Vector3(12,0,0),Vector3.UnitZ,7.6f,-1),
                (Vector3.Zero,Vector3.UnitY,4f,-1),
                (Vector3.Zero,Vector3.UnitZ,0.5f,-1),
            }.Select(v=>Describe(NgpStripEdit.WithLadder(ngp,v.Item1,v.Item2,v.Item3,v.Item4))).ToArray();
            int upper = same ? 0 : 1;
            var edge = NgpStripEdit.NearestOpenEdge(ngp, upper, new Vector3(0.7f,5,shift));
            if (edge == null) throw new InvalidOperationException();
            int a = edge.Value.A, b = edge.Value.B;
            var drops = new[] {
                NgpStripEdit.WithDrop(ngp,upper,a,b), NgpStripEdit.WithDrop(ngp,upper,b,a,0.9f),
                NgpStripEdit.WithDrop(ngp,upper,a,b,0.5f,0.5f,1f), NgpStripEdit.WithDrop(ngp,upper,-1,b),
            }.Select(Describe).ToArray();
            cases.Add(new {same,shift,a,b,Initial=Hash(ngp.Write()),ladders,drops});
        }
        Save(fixtures,"nav_ngp/strips.json",cases);
    }

    private static NGP Platforms(bool same,float shift)
    {
        List<IReadOnlyList<Vector3>> Floor(int side)
        {
            var polygons = new List<IReadOnlyList<Vector3>>();
            Vector3 V(int x, int z) => new((x-3)*0.75f,side*5f,(z+(side==0?-5:0))*0.75f+(side==0?-shift:shift));
            for (int z=0;z<5;z++) for (int x=0;x<6;x++)
                polygons.Add([V(x,z),V(x+1,z),V(x+1,z+1),V(x,z+1)]);
            return polygons;
        }
        var ngp = new NGP { MapId=NGP.Ids.Map(13) };
        var bottom = Floor(0);
        if (same) bottom.AddRange(Floor(1));
        ngp.Meshes.Add(NgpModelEdit.FromPolygons(bottom, 9348));
        if (!same) ngp.Meshes.Add(NgpModelEdit.FromPolygons(Floor(1),256));
        foreach (var mesh in ngp.Meshes)
            for (int i=0;i<mesh.FaceFlags.Count;i++) mesh.FaceFlags[i] = (uint)(0x80 | (i%3+5));
        return NgpRebuild.Rebuild(ngp,Enumerable.Range(0,ngp.Meshes.Count).ToList());
    }

    private static object Describe(NgpStripResult s) => s.Problem != null ? s.Problem : new {
        s.Mesh,s.Changed,s.BottomJoined,s.TopJoined,s.BottomMesh,s.TopMesh,s.Bottom,s.Top,
        s.StripFaces,s.LandingFaces,s.MinSlope,s.Notes,s.Facing,s.BottomPoints,Hash=Hash(s.Ngp.Write()) };
}
