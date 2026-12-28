using System.Numerics;
using StudioCore.Editors.ModelEditor;

namespace Smithbox.Parity;

/// Exercises welding, both windings, slope rejection and a multi-level hierarchy.
/// The Rust tests regenerate the input from the same integer coordinates.
public sealed class ModelGrass : IFixtureGenerator
{
    public string Crate => "ed-model";

    public void Generate(Fixtures fixtures)
    {
        var faces = new List<(Vector3, Vector3, Vector3)>();
        static Vector3 Point(int x, int z) => new(x, (x * z % 7) * 0.25f, z);
        for (int z = 0; z < 9; z++)
        {
            for (int x = 0; x < 11; x++)
            {
                var a = Point(x, z);
                var b = Point(x + 1, z);
                var c = Point(x, z + 1);
                var d = Point(x + 1, z + 1);
                faces.Add((a, b, c));
                faces.Add(x % 3 == 0 ? (b, c, d) : (b, d, c));
            }
        }
        faces.Add((Vector3.Zero, Vector3.Zero, Vector3.UnitY));
        faces.Add((Vector3.Zero, Vector3.UnitY, Vector3.UnitZ));
        foreach (var angle in new[] { 40, 180 })
        {
            var grass = GrassBuilder.Build(faces, new(angle, [1, 0, 0.25f, 0, 2, 0]));
            if (GrassBuilder.Check(grass).Count != 0 || GrassBuilder.CountKept(faces, angle) != grass.Faces.Count)
                throw new InvalidDataException($"Invalid grass for angle {angle}");
            fixtures.Bytes($"grass/{angle}.grass", grass.Write());
        }
    }
}
