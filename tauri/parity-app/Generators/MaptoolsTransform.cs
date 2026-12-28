using System.Numerics;
using System.Reflection;
using StudioCore.Application;
using StudioCore.Editors.MapEditor;
using StudioCore.Renderer;
using StudioCore.Utilities;
using Veldrid.Utilities;

namespace Smithbox.Parity;

/// <summary>Exercise the same placement helpers as RotateAction and SnapToFloorAction.</summary>
public sealed class MaptoolsTransform : IFixtureGenerator
{
    public string Crate => "ed-maptools";

    private static float[] Components(Vector3 v) => [v.X, v.Y, v.Z];

    public void Generate(Fixtures fixtures)
    {
        var before = CFG.Current;
        try
        {
            CFG.Current = new CFG();
            var settings = CFG.Current.MapEditor;
            var delta = typeof(SnapToFloorAction).GetMethod("GetDelta", BindingFlags.NonPublic | BindingFlags.Static)!;
            Vector3[] axes = [-Vector3.UnitY, Vector3.UnitY, -Vector3.UnitX,
                Vector3.UnitX, -Vector3.UnitZ, Vector3.UnitZ];
            var box = new BoundingBox(new Vector3(-8.5f, -4, 0.5f), new Vector3(3, 5, 17.25f));
            var snaps = new List<object>();
            foreach (var direction in axes)
            foreach (var offset in new float[] { 0, 2, -1.25f })
            {
                const float plane = 22.5f;
                var hit = new SnapDepthResult { Request = new() { Direction = direction }, SurfacePlanes = [plane] };
                settings.MapEditor_SnapToFloor_Offset = offset;
                object[] args = [box,hit,0,Vector3.Zero];
                var movement = (Vector3)delta.Invoke(null, args)!;
                snaps.Add(new { direction = Components(direction), plane, offset, delta = Components(movement),
                    face = Components((Vector3)args[3]) });
            }
            var turns = new List<object>();
            var center = new Vector3(8.25f, -11f, -5.5f);
            Vector3[] positions = [new Vector3(15,0,1), new Vector3(1.5f,-22,-12)];
            foreach (var angles in new Vector3[] { new(MathF.PI * .5f,0,0), new(0,-MathF.PI,0),
                new(.3f,1.2f,-.8f), new(-9.87f,3.456f,0) })
            {
                var moved = new List<float[]>();
                foreach (var original in positions)
                {
                    var v = Utils.RotateVectorAboutPoint(original, center, Vector3.UnitX, angles.X);
                    v = Utils.RotateVectorAboutPoint(v, center, Vector3.UnitY, angles.Y);
                    v = Utils.RotateVectorAboutPoint(v, center, Vector3.UnitZ, angles.Z);
                    moved.Add(Components(v));
                }
                turns.Add(new { angles = Components(angles), moved });
            }
            fixtures.Json("transform/geometry.json", new { turns, snaps });
        }
        finally
        {
            CFG.Current = before;
        }
    }
}
