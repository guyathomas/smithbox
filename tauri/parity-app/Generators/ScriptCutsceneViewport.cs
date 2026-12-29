using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.CutsceneEditor;
using StudioCore.Renderer;

namespace Smithbox.Parity.ScriptCutsceneViewportFixtures;

/// <summary>Draw-independent cutscene samples from the running editor classes.</summary>
public sealed class ScriptCutsceneViewport : IFixtureGenerator
{
    public string Crate => "ed-cutscene";

    public void Generate(Fixtures fixtures)
    {
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        var cfg = CFG.Current.CutsceneEditor;
        var before = (cfg.CutsceneEditor_Camera_Forward_Axis, cfg.CutsceneEditor_Camera_Up_Axis);
        try
        {
            fixtures.Json("viewport/samples.json", new { Cameras = Cameras().ToArray(), Frames = Frames().ToArray(), Bones = Bones() });
        }
        finally
        {
            (cfg.CutsceneEditor_Camera_Forward_Axis, cfg.CutsceneEditor_Camera_Up_Axis) = before;
        }
    }

    private static float[] V(Vector3 v) => [v.X, v.Y, v.Z];
    private static float[] Matrix(Matrix4x4 m) =>
        [m.M11, m.M12, m.M13, m.M14, m.M21, m.M22, m.M23, m.M24,
            m.M31, m.M32, m.M33, m.M34, m.M41, m.M42, m.M43, m.M44];

    private static IEnumerable<object> Cameras()
    {
        var cfg = CFG.Current.CutsceneEditor;
        for (int f = 0; f < 6; f++)
        for (int u = 0; u < 6; u++)
        {
            cfg.CutsceneEditor_Camera_Forward_Axis = f;
            cfg.CutsceneEditor_Camera_Up_Axis = u;
            var world = Matrix4x4.CreateScale(3, 2, 1) * Matrix4x4.CreateFromYawPitchRoll(f / 3f, u / 5f, 1.3f)
                * Matrix4x4.CreateTranslation(2, 4, -3);
            CutsceneCamera.GetView(world, out var eye, out var forward, out var up);
            var rotation = CutsceneCamera.ViewportRotation(forward, up);
            yield return new { F = f, U = u, World = Matrix(world), Eye = V(eye), Forward = V(Vector3.Transform(Vector3.UnitZ, rotation)), Up = V(Vector3.Transform(Vector3.UnitY, rotation)) };
        }
    }

    private static object Bones()
    {
        var skeleton = new HavokSkeletonData
        {
            Name = "c1000_0000",
            Names = ["c1000_0000", "c1000_0000_R_Shoulder", "c1000_0000_R_Arm", "L_Arm"],
            Parents = [-1, 0, 1, 0],
            ReferencePose = Enumerable.Range(0, 4).Select(i => new HavokTransformData
            {
                Translation = new Vector3(1+i, i/3f, 1),
                Scale = new Vector3(1, i+1, 1),
                Rotation = Quaternion.CreateFromAxisAngle(Vector3.UnitZ, i * 0.2f)
            }).ToArray()
        };
        return new {
            Names = CutsceneSkeletonPose.WithoutActorPrefix(skeleton).Names,
            Transforms = Enumerable.Range(0, 4).Select(i => Matrix(CutsceneSkeletonPose.BoneWorld(skeleton, null, i, 0))).ToArray()
        };
    }

    private static IEnumerable<object> Frames()
    {
        var camera = new CutsceneCamera(0, new MQB.Resource { Name = "cam0010" });
        var actor = new CutsceneActor(0, new MQB.Resource { Name = "c1000_0000" });
        actor.Events = camera.Events = [new MQB.Event { StartFrame = 0, Duration = 0 }, new MQB.Event { StartFrame = 3, Duration = 11 }];
        var play = new MQB.Event { StartFrame = 2, Duration = 16, Parameters = [new MQB.Parameter {
            Name = "playFrameValue", Type = MQB.Parameter.DataType.Float, Value = 0.8f,
            Sequences = [new MQB.Parameter.Sequence {
                ValueType = MQB.Parameter.DataType.Float, PointType = 1, ValueIndex = 0,
                Points = Enumerable.Range(1, 4).Select(i => new MQB.Parameter.Sequence.Point { Value = i / 4f, Unk08 = 2 * i }).ToList()
            }]
        }] };
        var editor = (CutsceneEditorView)RuntimeHelpers.GetUninitializedObject(typeof(CutsceneEditorView));
        var fades = new CutsceneFades(editor);
        // A new editor has no scene and structure version 0. Supply the
        // timeline events directly so no window or Vulkan device is needed.
        static MQB.Parameter Color(string name, uint value) => new() { Name = name, Value = value };
        List<(MQB.Event, int)> events = [
            (new MQB.Event {StartFrame = 1, Duration = 5, Parameters = [Color("FadeCol", 0xFF55AACC)]}, 16),
            (new MQB.Event {StartFrame = 8, Duration = 4, Parameters = [Color("fadeCol", 0xFFFFFFFF)]}, 15),
            (new MQB.Event {StartFrame = 8, Duration = 4, Parameters = [Color("beginFadeCol", 0x809944FF), Color("endFadeCol", 0x33FF8800)]}, 17),
            (new MQB.Event {StartFrame = 14, Duration = 0, Parameters = [Color("fadeCol", 0xFF000000)]}, 15)
        ];
        typeof(CutsceneFades).GetField("Events", BindingFlags.NonPublic | BindingFlags.Instance)!.SetValue(fades, events);
        foreach (var frame in new float[] { -2, 0, 0.5f, 1, 2, 3, 3.5f, 4, 4.25f, 5, 6, 7.5f, 8, 8.5f, 10, 12, 13.5f, 14, 14.5f, 15, 21 })
        {
            var color = fades.ColorAt(frame);
            float[] rgba = color is Vector4 c ? [c.X, c.Y, c.Z, c.W] : null;
            yield return new { At = frame, Camera = camera.IsActiveAt(frame), Actor = actor.IsVisibleAt(frame),
                Value = CutsceneVertexAnimation.PlayValue(play, frame), Fade = rgba };
        }
    }
}
