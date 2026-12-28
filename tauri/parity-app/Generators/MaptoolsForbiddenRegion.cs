using System.Numerics;
using SoulsFormats;
using StudioCore.Editors.MapEditor;

namespace Smithbox.Parity;

public sealed class MaptoolsForbiddenRegion : IFixtureGenerator
{
    public string Crate => "ed-maptools";

    private static float[] Values(Vector3 p) => [p.X, p.Y, p.Z];
    private static float[] Q(Quaternion q) => [q.X, q.Y, q.Z, q.W];

    public void Generate(Fixtures fixtures)
    {
        var cases = new List<object>();
        var rng = new Random(302);
        Vector3 V() => new(rng.NextSingle(), rng.NextSingle(), rng.NextSingle());
        for (int i = 0; i < 64; ++i)
        {
            var low = (V() - new Vector3(.5f)) * 60;
            var high = low + (i % 7 == 0 ? Vector3.Zero : V() * 8);
            var entry = MfrBoxMath.FromBounds(low, high, MFR.EntryType.MultiplayLimit);
            var a = V() * MathF.PI;
            var q = Quaternion.CreateFromYawPitchRoll(a.X, a.Y, a.Z);
            bool mirror = (i & 1) != 0;
            MfrBoxMath.SetRotation(entry, q, mirror);
            var copy = MfrBoxMath.Copy(entry);
            var m = MfrBoxMath.GetDrawMatrix(copy);
            var ray = Vector3.Normalize(V() - new Vector3(.5f));
            var start = (i % 4) switch {
                0 => entry.Center,
                1 => entry.Center - ray * 40,
                2 => entry.Center + ray * 8,
                _ => entry.Center - entry.AxisX * 12,
            };
            if (i % 4 == 3) ray = entry.AxisX;
            var drawn = Vector3.Transform(new Vector3(.5f, 1, -.5f), m);
            cases.Add(new {
                low = Values(low), high = Values(high), mirror, q = Q(q),
                centre = Values(copy.Center), half = Values(copy.HalfExtents),
                axis = Values(copy.AxisZ), rotated = Q(MfrBoxMath.GetRotation(copy)),
                drawn = Values(drawn), start = Values(start), ray = Values(ray),
                hit = MfrBoxMath.RayHit(copy, start, ray)
            });
        }
        fixtures.Json("forbidden/boxes.json", cases);
    }
}
