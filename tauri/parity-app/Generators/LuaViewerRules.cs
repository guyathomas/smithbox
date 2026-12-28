using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.LuaEditor;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;

namespace Smithbox.Parity;

/// <summary>Run the Lua viewer's coordinate and event rules without constructing a graphics device.</summary>
public sealed class LuaViewerRules : IFixtureGenerator
{
    public string Crate => "ed-lua";

    private static T Create<T>()
    {
        var value = (T)RuntimeHelpers.GetUninitializedObject(typeof(T));
        GC.SuppressFinalize(value);
        return value;
    }

    private static void Set(object value, string field, object replacement)
    {
        const BindingFlags fields = BindingFlags.NonPublic | BindingFlags.Instance;
        var type = value.GetType();
        (type.GetField(field, fields) ?? type.GetField($"<{field}>k__BackingField", fields)).SetValue(value, replacement);
    }

    private static LuaCharacter Body(LuaViewer viewer, Vector3 forward)
    {
        var body = Create<LuaCharacter>();
        Set(body, "Viewer", viewer);
        Set(body, "Key", new object());
        Set(body, "_forward", forward);
        body.Placement = Matrix4x4.Identity;
        return body;
    }

    public void Generate(Fixtures fixtures)
    {
        var viewer = Create<LuaViewer>();
        Set(viewer, "Panel", new AnimationPreviewPanel(new ProjectEntry()));
        Set(viewer, "FirstPerson", new LuaFirstPerson(viewer));
        var scene = (ILuaScene)viewer;
        var self = Body(viewer, -Vector3.UnitZ);
        var target = Body(viewer, Vector3.UnitX);
        var player = new LuaActPlayer(viewer);
        var actorAngle = typeof(LuaActPlayer).GetMethod("AngleToTarget", BindingFlags.NonPublic | BindingFlags.Instance);
        List<object> poses = [];
        void Capture(string name)
        {
            poses.Add(new
            {
                Name = name, Point = viewer.TargetPoint(), Front = viewer.Target?.WorldForward,
                viewer.TargetDistance, viewer.TargetBearing,
                scene.Distance, scene.TargetAngleFromSelf, scene.SelfAngleFromTarget,
                PlayerAngle = actorAngle.Invoke(player, null)
            });
        }
        viewer.TargetDistance = 6.5f;
        viewer.TargetBearing = 42;
        Capture("empty");
        Set(viewer, "Self", self);
        Capture("without target");
        Set(viewer, "Target", target);
        viewer.PlaceTarget();
        Capture("placed");
        self.Placement = LuaCharacter.Facing(new Vector3(3, 5, -7), new Vector3(-2, 0, 5), self.Forward);
        Capture("moved");
        viewer.MoveTargetTo(new Vector3(-2, 4, -10));
        Capture("dragged");
        viewer.SetTargetPose(new Vector3(3, 1.3f, -8), Vector3.UnitX);
        Capture("walking");
        viewer.SetTargetPose(new Vector3(3, 2, -7), Vector3.UnitZ);
        Capture("coincident");
        Set(viewer, "Target", null);
        viewer.SetTargetPose(new Vector3(-1, 2, 3), Vector3.UnitZ);
        Capture("unseen");
        var play = new LuaTimeActPlay(self, 3000, 0, 2);
        foreach (var (start, end, speed) in new[] { (0f, 1f, 30f), (0.25f, 0.5f, -1f), (0.75f, 1.5f, 0f) })
            play.TurnEvents.Add((new TAE.Event(start, end, 0, 0, Array.Empty<byte>(), false), speed));
        var turns = new[] { -0.01f, 0, 0.249f, 0.25f, 0.4f, 0.5f, 0.75f, 1, 1.5f }
            .Select(time => new { Time = time, Speed = play.TurnSpeedAt(time) }).ToArray();
        var ids = new[] { "", ", 12; 8 12 -2 +5;0; 8,1,42 ", "cat;6;7x; 0001 2147483648" }
            .Select(text => new { Text = text, Values = LuaFirstPerson.ParseIds(text) }).ToArray();
        var animations = new long[] { 0, 15, 3000, 1000012, 888888888 }
            .Select(id => new { Id = id, Name = LuaTimeAct.FormatAnimation(id) }).ToArray();
        fixtures.Json("battle/viewer.json", new { Poses = poses, Turns = turns, Ids = ids, Animations = animations });
    }
}
