using System.Numerics;

namespace Smithbox.Parity;

/// <summary>
/// System.Numerics.Plane, which the frustum of the viewport uses. numerics_plane.bin: per case a plane and a point,
/// then Plane.Normalize and Plane.DotCoordinate with both planes, all as floats.
/// </summary>
public sealed class NumericsPlaneFixtures : IFixtureGenerator
{
    public string Crate => "sb-io";

    public void Generate(Fixtures fixtures)
    {
        var random = new Random(20261224);
        float[] special = [0f, -0f, 1f, -1f, float.NaN, float.PositiveInfinity, float.NegativeInfinity, float.Epsilon, float.MaxValue, 1e-20f, 1e20f];

        var stream = new MemoryStream();
        var writer = new BinaryWriter(stream);
        for (int c = 0; c < 160; c++)
        {
            float Next()
            {
                var value = (float)(random.NextDouble() * 2 - 1);
                return (c % 3) switch
                {
                    0 => value * 4,
                    1 => value * MathF.Pow(2, random.Next(-14, 14)),
                    _ => random.Next(3) == 0 ? special[random.Next(special.Length)] : value,
                };
            }

            var plane = new Plane(Next(), Next(), Next(), Next());
            var point = new Vector3(Next(), Next(), Next());
            // Normals of length zero, and too long to measure
            if (c % 32 == 2)
                plane.Normal = c % 64 == 2 ? Vector3.Zero : new Vector3(1e20f, 0, 0);

            var normalized = Plane.Normalize(plane);
            float[] values =
            [
                plane.Normal.X, plane.Normal.Y, plane.Normal.Z, plane.D, point.X, point.Y, point.Z,
                normalized.Normal.X, normalized.Normal.Y, normalized.Normal.Z, normalized.D,
                Plane.DotCoordinate(plane, point), Plane.DotCoordinate(normalized, point),
            ];
            foreach (var value in values)
                writer.Write(value);
        }
        fixtures.Bytes("numerics_plane.bin", stream.ToArray());
    }
}
