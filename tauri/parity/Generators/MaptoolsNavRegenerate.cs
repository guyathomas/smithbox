using System.Numerics;
using SoulsFormats;
using StudioCore.Editors.MapEditor;
using static Smithbox.Parity.Nav.NavOracle;

namespace Smithbox.Parity.Nav;

/// <summary>Two disconnected plateaux and a central asset strip. Exercise seeding, link transfer and model cuts.</summary>
public sealed class MaptoolsNavRegenerate : IFixtureGenerator
{
    public string Crate => "sb-navmesh";

    public void Generate(Fixtures fixtures)
    {
        List<object> worlds = [];
        foreach (var kind in NavWorld.Kinds)
            for (int mode = 0; mode < (kind.Name == "er" ? 4 : 1); mode++)
                worlds.Add(Run(Read(fixtures,kind), kind.Name, mode));
        Save(fixtures,"nav_generate/regenerate.json",worlds);
    }

    private static object Run(NavigationMap map, string name, int mode)
    {
        var input = new NavRegenInput {
            KeepModels = mode == 0, KeepFaceData = mode == 0, SeedFromCurrent = mode == 0,
            ReachOverLinks = mode == 2, SnapBorders = mode == 0
        };
        int first = map.Nva.Navmeshes[0].ModelID;
        if (name == "er")
        {
            var entry = map.Nva.Navmeshes.First(e => map.FileOf(e)?.FaceCount >= 4);
            var mesh = map.FileOf(entry).Mesh;
            var links = new List<NavUserEdgeLink>();
            foreach (var end in new Vector3[] { new(17,1.5f,4), new(5,0,3), new(3.6f,0,4), new(999,1,3) })
                links.Add(new(0,new Vector3(3.4f,0,4)-entry.Position,1,end-entry.Position,end.X < 6,0x312,90));
            foreach (var link in links) { var edit = NavUserEdges.Add(mesh,NavUserEdges.CachesOf(mesh),link); if (!edit.Ok) throw new InvalidOperationException(edit.Error); }
        }
        if (mode == 2) input.N = input.N.WithShape(NavFaceShape.Triangles) with { TriangleEdge = 4 };
        if (mode != 3) input.Seeds.Add(new Vector3(3,0.3f,3));
        if (mode == 0) input.Seeds.Add(new Vector3(16,2,3));
        for (int x=0; x<22; x++)
            for (int z=0; z<11; z++)
            {
                if (x == 12 || x == 13) continue;
                Vector3 V(int a,int b) => new(a,x >= 14 ? 1.5f : b * 0.03125f,b);
                int source = x switch { <4 => first, <6 => -1, <14 => first+10, _ => first+230 };
                uint material = z switch { <3 => 107u, <6 => 343u, <8 => 46u, _ => 0u };
                input.Add([V(x,z),V(x,z+1),V(x+1,z+1),V(x,z),V(x+1,z+1),V(x+1,z)],source,[material,material]);
            }

        var result = NavRegenerate.Run(map,input);
        if (!result.Ok) return new { name,mode,result.Error };
        return new
        {
            name,mode,result.Replaced,result.Added,result.Removed,result.Skipped,result.Connections,result.Gates,
            result.NodeBankFacesKept,result.NodeBankFacesDropped,result.CrossMapConnections,result.NeighboursNotLoaded,
            Sets = result.Sets.Select(s=>new { Set=s.Key.ToString(), Report=s.Value, Kept=Hash(result.Whole[s.Key].Kept.SelectMany(BitConverter.GetBytes).ToArray()) }),
            Files = result.Files.Select(f=>new { f.Name, After=f.After == null ? null : Hash(f.After) }),
            Nva = Hash(result.Map.Nva.Write(DCX.Type.None)),
            Nvc = result.Map.Nvcs.Select(f=>Hash(f.Nvc.Write(DCX.Type.None))),
            Changed = result.Changes.NvcsChanged.Select(f=>f.Name).Order().ToList()
        };
    }
}
