using System.Numerics;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;
using StudioCore.Editors.MapEditor;
using StudioCore.Editors.Viewport;

namespace Smithbox.Parity.MaptoolsActionsSelectionFixtures;

/// <summary>
/// Places on a grid: AdjustToGridAction.SnapPositionToGrid and SnapRotationToGrid, for made-up objects and grids. Floats are their bits.
/// </summary>
public sealed class MaptoolsActionsSelection : IFixtureGenerator
{
    public string Crate => "ed-maptools";

    public void Generate(Fixtures fixtures)
    {
        var random = new Random(4711);
        var action = (AdjustToGridAction)RuntimeHelpers.GetUninitializedObject(typeof(AdjustToGridAction));
        float Next(float range) => MathF.Round((float)(random.NextDouble() * 2 - 1) * range, 3);
        bool Flip() => random.Next(4) != 0;
        Vector3 Vector(float range) => new(Next(range), Next(range), Next(range));
        Quaternion Turn() => Quaternion.CreateFromYawPitchRoll(Next(MathF.PI), Next(MathF.PI), Next(MathF.PI));

        var cases = new List<object>();
        for (var i = 0; i < 200; i++)
        {
            var (at, turned) = (Vector(500), Turn());
            var (origin, gridTurned) = i % 3 == 0 ? (Vector3.Zero, Quaternion.Identity) : (Vector(50), Turn());
            var size = i % 7 == 0 ? 1f : MathF.Abs(Next(20)) + 0.01f;
            var root = (ViewportGridRootAxis)(i % 3);
            var (x, y, z) = (Flip(), Flip(), Flip());
            var (rx, ry, rz) = (Flip(), Flip(), Flip());

            var position = action.SnapPositionToGrid(at, origin, gridTurned, size, root, x, y, z);
            var rotation = action.SnapRotationToGrid(turned, gridTurned, rx, ry, rz);
            cases.Add(new
            {
                at = Bits(at.X, at.Y, at.Z),
                turned = Bits(turned.X, turned.Y, turned.Z, turned.W),
                origin = Bits(origin.X, origin.Y, origin.Z),
                grid = Bits(gridTurned.X, gridTurned.Y, gridTurned.Z, gridTurned.W),
                size = Bits(size)[0],
                root = root.ToString(),
                snapPosition = new[] { x, y, z },
                snapRotation = new[] { rx, ry, rz },
                position = Bits(position.X, position.Y, position.Z),
                rotation = Bits(rotation.X, rotation.Y, rotation.Z, rotation.W),
            });
        }
        fixtures.Bytes("grid/snaps.json", Encoding.UTF8.GetBytes(JsonSerializer.Serialize(cases)));
    }

    private static uint[] Bits(params float[] values) => values.Select(BitConverter.SingleToUInt32Bits).ToArray();
}
