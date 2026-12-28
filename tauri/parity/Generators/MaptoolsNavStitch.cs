using System.Numerics;
using SoulsFormats;
using StudioCore.Editors.MapEditor;
using static Smithbox.Parity.Nav.NavOracle;

namespace Smithbox.Parity.Nav;

/// <summary>Fitting and stitching a grid after removing connections or pulling an entry away from its neighbours.</summary>
public sealed class MaptoolsNavStitch : IFixtureGenerator
{
    public string Crate => "sb-navmesh";

    public void Generate(Fixtures fixtures)
    {
        var worlds = new List<object>();
        foreach (var kind in NavWorld.Kinds)
        {
            var map = Read(fixtures, kind);
            foreach (var set in map.Profile.Sets)
            {
                var save = new NavConnectionState(map.Nva, map.Nvcs);
                var meshes = NavStitchPlanner.Meshes(map, set, Vector3.Zero);
                var parameters = new NavStitchParameters { MaxSeparation = 0.55f, MaxStepHeight = 1.25f, MinOverlap = 0.1f, MinAlignment = 0.8f };
                var fits = NavigationStitch.FindWithFit(meshes, parameters);
                var samples = fits.Select(x => new Vector3(x.Fit.Alignment, x.Fit.Separation, x.Fit.Step)).ToList();
                samples.AddRange(fits.Select(x => new Vector3(x.Fit.Overlap, x.Pair.FaceA, x.Pair.EdgeA)));
                var first = map.FindNavmesh(meshes[0].NameID);
                Vector3 old = first.Position;
                for (int mode = 0; mode < 4; mode++)
                {
                    save.Restore();
                    first.Position = old;
                    if (mode == 1 || mode == 3) first.Position += new Vector3(1, 13, -2);
                    if (mode == 2) map.Nva.Connectors.Clear();
                    if (mode == 3 && map.Nva.Connectors.Count > 0)
                    {
                        var connector = map.Nva.Connectors[^1];
                        if (connector.NavMeshConnections.Count > 0) connector.NavMeshConnections[0].EdgeIndex = -1;
                        map.Nva.Connectors.RemoveAt(0);
                    }
                    var plan = NavStitchPlanner.Plan(map, set, null, parameters, mode == 1 ? first.NameID : null, mode != 2);
                    var result = NavStitchPlanner.Apply(map, plan, true, true);
                    var gaps = plan.Broken.Select(s => new Vector3(plan.BrokenGaps[s.Connection], s.Connection.EdgeIndex, s.Connection.OppositeEdgeIndex));
                    worlds.Add(new { kind.Name, Set = set.ToString(), Mode = mode, Fits = Points(samples), plan.Checked, plan.MissingReverse, Broken = Points(gaps),
                        result.Dropped, result.Changed, result.NvaChanged, State = Hash(map.Nva.Write(DCX.Type.None)) });
                }
                save.Restore();
                first.Position = old;
            }
        }
        Save(fixtures, "nav_stitch/plans.json", worlds);
    }
}
