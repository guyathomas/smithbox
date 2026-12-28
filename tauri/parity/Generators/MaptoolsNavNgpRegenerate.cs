using System.Numerics;
using SoulsFormats;
using StudioCore.Editors.MapEditor;
using static Smithbox.Parity.Nav.NavOracle;

namespace Smithbox.Parity.Nav;

/// <summary>Use the five adjoining meshes from MaptoolsNavNgp, and a second island without a group.</summary>
public sealed class MaptoolsNavNgpRegenerate : IFixtureGenerator
{
    public string Crate => "sb-navmesh";

    public void Generate(Fixtures fixtures)
    {
        List<object> cases = [];
        foreach (string game in new[] { "DS2", "DS2S" })
        {
            var current = NGP.Read(Path.Join(fixtures.Directory,"nav_ngp",game + ".ngp"));
            foreach (var mesh in current.Meshes)
                for (int f=0; f<mesh.Faces.Count; f++)
                    mesh.FaceFlags[f] = 0x80u | ((uint)(f%4)+4u) | (f%3==0 ? 0x18u : f%2==0 ? 0x58u : 0);
            for (int mode=0; mode<6; mode++)
            {
                var input = new NgpRegenInput { SeedFromCurrent=mode==0, KeepMeshes=mode==0, KeepFlags=mode!=2, SteepSlope=13 };
                input.MeshGroups.AddRange([1,2,2,4,5]);
                if (mode==3) input.Parameters = input.Parameters.WithShape(NavFaceShape.Triangles) with { TriangleEdge=2.5f, Simplify=false };
                if (mode==1 || mode==2) input.Seeds.Add(new Vector3(3,1,3));
                if (mode==2 || mode==3) input.Seeds.Add(new Vector3(17,1,3));
                if (mode!=5)
                    for (int x=0;x<20;x++)
                        for (int z=0;z<10;z++)
                        {
                            if (x==12 || x==13) continue;
                            Vector3 V(int u,int w) => new(u,x<12 ? u*0.125f+w*0.25f : 0.5f,w);
                            int group=x switch { < 3=>1, <5=>-1, <12=>2, _=>-1 };
                            input.Add([V(x,z),V(x,z+1),V(x+1,z+1),V(x,z),V(x+1,z+1),V(x+1,z)],group,mode==3 && x<3);
                        }
                var r=NgpRegenerate.Run(current,input);
                if (r.Error!=null)
                {
                    cases.Add(new { game,mode,r.Error });
                    continue;
                }
                var added=NgpRegenerate.WithLadders(r.Ngp,[(new(5,2,5),Vector3.UnitZ,6),(Vector3.Zero,Vector3.UnitY,4)]);
                cases.Add(new { game,mode,r.Generated,r.Kept,r.Seeds,r.SeedsPlaced,r.ByCurrent,r.ByCollision,r.BySpread,r.ByNearest,
                    r.Dropped,r.SeededByCollision,r.ContourUsed,r.FlagsKept,r.Steep,r.MeshFaces,r.KeptAsBefore,
                    Value=Hash(r.Ngp.Write()),Ladders=Hash(added.Ngp.Write()),added.Both,added.One,added.Failed });
            }
        }
        Save(fixtures,"nav_generate/ngp.json",cases);
    }
}
