using System.Numerics;
using System.Text.Json;
using StudioCore.Editors.MapEditor;
using Veldrid.Utilities;
using Auto = StudioCore.Editors.MapEditor.DisplayGroupAutoAssign;
using Nearby = StudioCore.Editors.MapEditor.DisplayGroupNeighbours;

namespace Smithbox.Parity;

/// <summary>Sampled collision islands with openings, low headroom, alternate group widths and out-of-scope parts.</summary>
public sealed class MaptoolsDisplayGroups : IFixtureGenerator
{
    public string Crate => "ed-maptools";

    private static FirstPersonTriangleTree Quad(Vector3 a, Vector3 x, Vector3 y)
        => new([a, a + y, a + y + x, a, a + y + x, a + x]);

    private static List<Auto.Target> Targets(int words, List<FirstPersonTriangleTree> obstacles)
    {
        var targets = new List<Auto.Target>();
        for (int i = 0; i < 96; i++)
        {
            bool collision = i < 52;
            var min = new Vector3(i % 8 * 5, collision ? 0 : 1 + i % 3, i / 8 % 7 * 5);
            var size = collision ? new Vector3(4, 0, 4) : new Vector3(2, 1, 1);
            FirstPersonTriangleTree floor = null;
            if (collision && i % 17 != 0)
            {
                floor = Quad(min, Vector3.UnitX * 4, Vector3.UnitZ * 4);
                obstacles.Add(floor);
                if (i % 13 == 0) obstacles.Add(Quad(min + Vector3.UnitY * .3f, Vector3.UnitX * 4, Vector3.UnitZ * 4));
            }
            var draw = new uint[words];
            var display = collision ? new uint[words] : null;
            if (i % 11 == 0) Array.Fill(draw, uint.MaxValue);
            else if (i % 4 == 0) draw[i % words] = 17u << (i % 27);
            if (collision && i % 3 == 0) display[i % words] = 1u << (i % 32);
            targets.Add(new Auto.Target {
                Name = $"島_{i}", InScope = i % 8 != 1, IsCollision = collision, IsPlayerCollision = collision && i % 9 != 0,
                Draw = draw, DrawCopy = draw, Display = display, DisplayCopy = display, Min = min, Max = min + size, Floor = floor
            });
        }
        obstacles.Add(Quad(new(14.5f,-1,-1), Vector3.UnitY * 11, Vector3.UnitZ * 25));
        obstacles.Add(Quad(new(24.5f,-1,6), Vector3.UnitY * 11, Vector3.UnitZ * 33));
        obstacles.Add(Quad(new(-1,-1,19.5f), Vector3.UnitY * 4, Vector3.UnitX * 20));
        return targets;
    }

    public void Generate(Fixtures fixtures)
    {
        var cases = new List<object>();
        var nearby = new List<object>();
        foreach (int words in new[] {1, 4, 8})
        {
            var obstacles = new List<FirstPersonTriangleTree>();
            var targets = Targets(words, obstacles);
            var samples = targets.Take(45).Select(t => new Nearby.Candidate { Bounds = new(t.Min,t.Max), Groups = t.Draw }).ToList();
            for (int i = 45; i < 66; i++)
            {
                var query = new BoundingBox(targets[i].Min, targets[i].Max);
                var chosen = Nearby.Suggest(query, samples, i % 14, i % 5 / 4f, words);
                nearby.Add(new { words, i, groups = chosen.Groups, count = chosen.NeighbourCount, near = chosen.NearestDistance, far = chosen.FarthestDistance });
            }
            for (int n = 0; n < 8; ++n)
            {
                var settings = new DisplayGroupAutoSettings {
                    Mode = (DisplayGroupAutoMode)(n % 2), EyeHeight = n % 3 + 0.7f, MaxSamples = 1 + n % 4,
                    IncludeNeighbours = (n & 2) != 0, MaxDistance = n < 4 ? 0 : 9
                };
                var progress = new Auto.Progress();
                var result = Auto.Compute(targets, obstacles, words, settings, progress, CancellationToken.None);
                cases.Add(new {
                    words, n, counts = new[] { result.Samplers, result.NoFloor, result.Groups, result.Merged,
                        result.Grouped, result.Unseen, result.NewCollisions, result.Borrowed },
                    assigned = result.Assignments.Select(a => new { i = targets.IndexOf(a.Target), draw = a.Draw, display = a.Display }).ToArray()
                });
            }
        }
        fixtures.Bytes("display/sight.json", JsonSerializer.SerializeToUtf8Bytes(new { cases, nearby }));
    }
}
