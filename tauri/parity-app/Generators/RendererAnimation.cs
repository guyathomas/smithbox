using System.Globalization;
using System.Numerics;
using StudioCore.Application;
using StudioCore.Renderer;
using SoulsFormats;

namespace Smithbox.Parity.RendererAnimation;

/// <summary>
/// Models that play clips step by step, and others that follow them. The files are those of RendererAnimationData, which
/// has to run first if they change.
/// </summary>
public sealed class RendererAnimation : IFixtureGenerator
{
    public string Crate => "sb-render";

    public void Generate(Fixtures fixtures)
    {
        var folder = Path.Join(fixtures.Directory, "../../../sb-resources/tests/fixtures/animation_data");
        var scene = HavokAnimationReader.ReadScene(ProjectType.DS3, File.ReadAllBytes(Path.Join(folder, "poses.hkx.dcx")), null);
        var clips = scene.Select(t => t.Clip).Where(c => c != null).ToArray();
        var numbers = new Numbers(77);
        // Two of them move the root
        var roots = clips.Take(2).Select(clip =>
        {
            var samples = Enumerable.Range(0, 5).Select(_ => new Vector4(numbers.Vector(3), numbers.Float(2))).ToArray();
            clip.RootMotion = new HavokRootMotion(samples, clip.Duration, Vector3.UnitY);
            return samples.Select(Text.Of).ToArray();
        }).ToArray();

        (string File, ProjectType Game, string Name)[] models =
            [("0_2000D", ProjectType.ER, "C2000D"), ("0_10", ProjectType.DES, "c1000"), ("0_2001A", ProjectType.ER, "C2001A"), ("0_15", ProjectType.DES, "c1000")];
        ModelRig Rig(int number)
        {
            var (file, game, name) = models[number % models.Length];
            return ModelRig.Read(game, File.ReadAllBytes(Path.Join(folder, $"models/{file}.dcx")), name);
        }

        var values = new Values();
        var sessions = Enumerable.Range(0, models.Length).Select(number =>
        {
            var animator = new ModelAnimator(scene[0].Skeleton, Rig(number));
            var follower = new ModelAnimator(Rig(number + 1), animator);
            var steps = Enumerable.Range(0, 60).Select(_ => Step(numbers, clips, animator, follower, values)).ToArray();
            return new
            {
                Model = models[number].File, Game = models[number].Game.ToString(), models[number].Name,
                animator.HasBoneFollowingMeshes, animator.MappedNodeCount, Steps = steps
            };
        }).ToArray();
        fixtures.Json("animation/sessions.json", new { Roots = roots, Sessions = sessions });
        fixtures.Bytes("animation/sessions.bin", values.ToArray());
    }

    private static object Step(Numbers numbers, HavokClip[] clips, ModelAnimator animator, ModelAnimator follower, Values values)
    {
        string what, value = "";
        switch (numbers.Next(12))
        {
            case 0:
                var clip = numbers.Next(clips.Length);
                animator.Play(clips[clip]);
                (what, value) = ("Play", clip.ToString());
                // Else most of a session stands still
                animator.SetPlaying(true);
                break;
            case 1:
                var plays = !numbers.OneIn(3);
                animator.SetPlaying(plays);
                (what, value) = ("SetPlaying", plays ? "1" : "0");
                break;
            case 2:
                var time = numbers.Float(1) + 0.4f;
                animator.Seek(time);
                (what, value) = ("Seek", Text.Of(time));
                break;
            case 3:
                animator.Speed = numbers.Pick(1, 0.5f, 2, -1);
                (what, value) = ("Speed", Text.Of(animator.Speed));
                break;
            case 4:
                animator.Loop = !numbers.OneIn(3);
                (what, value) = ("Loop", animator.Loop ? "1" : "0");
                break;
            case 5:
                animator.ApplyRootMotion = !numbers.OneIn(3);
                (what, value) = ("ApplyRootMotion", animator.ApplyRootMotion ? "1" : "0");
                break;
            case 6:
                var scale = numbers.OneIn(3) ? HavokRootMotionScale.One : new HavokRootMotionScale(numbers.Float(2), numbers.Float(2), numbers.Float(2));
                animator.RootMotionScale = scale;
                (what, value) = ("RootMotionScale", Text.Of(scale.Ground, scale.Up, scale.Turn));
                break;
            case 7:
                animator.Turn = numbers.OneIn(3) ? 0 : numbers.Float(3);
                (what, value) = ("Turn", Text.Of(animator.Turn));
                break;
            case 8:
                var move = numbers.OneIn(3) ? Vector3.Zero : numbers.Vector(5);
                animator.RootOffset = Matrix4x4.CreateTranslation(move);
                (what, value) = ("RootOffset", Text.Of(move.X, move.Y, move.Z));
                break;
            case 9:
                var layers = Enumerable.Range(0, numbers.Next(3)).Select(_ => (Clip: numbers.Next(clips.Length), Time: numbers.Float(1) + 0.4f,
                    Weight: numbers.Float(1), Additive: numbers.OneIn(2))).ToArray();
                animator.SetLayers(layers.Select(l => (clips[l.Clip], l.Time, l.Weight, l.Additive)).ToArray());
                (what, value) = ("SetLayers", string.Join(' ', layers.Select(l => $"{l.Clip} {Text.Of(l.Time, l.Weight)} {(l.Additive ? 1 : 0)}")));
                break;
            default:
                what = "";
                break;
        }

        var delta = numbers.Pick(0, 1 / 60f, 1 / 30f, 0.3f);
        var changed = animator.Update(delta);
        if (changed)
        {
            follower.Follow();
            values.Add(animator.RootMotion);
            foreach (var one in new[] { animator, follower })
                for (var node = 0; node < one.NodeCount; node++)
                {
                    values.Add(one.GetNodeWorld(node));
                    values.Add(one.GetNodeDelta(node));
                }
        }
        return new { What = what, Value = value, Delta = Text.Of(delta), Changed = changed, Time = Text.Of(animator.Time), animator.Playing, Frame = Text.Of(animator.Frame) };
    }
}

internal sealed class Numbers(int seed)
{
    private readonly Random _random = new(seed);

    public int Next(int count) => _random.Next(count);

    /// <summary>Between plus and minus the size.</summary>
    public float Float(float size) => (_random.NextSingle() * 2 - 1) * size;

    public bool OneIn(int count) => Next(count) == 0;

    public float Pick(params float[] items) => items[Next(items.Length)];

    public Vector3 Vector(float size) => new(Float(size), Float(size), Float(size));
}

/// <summary>The numbers of a .bin file.</summary>
internal sealed class Values
{
    private readonly List<byte> _data = [];

    public void Add(Matrix4x4 m)
    {
        for (var i = 0; i < 16; i++) _data.AddRange(BitConverter.GetBytes(m[i / 4, i % 4]));
    }

    public byte[] ToArray() => _data.ToArray();
}

internal static class Text
{
    public static string Of(params float[] values) => string.Join(' ', values.Select(v => v.ToString("R", CultureInfo.InvariantCulture)));

    public static string Of(Vector4 v) => Of(v.X, v.Y, v.Z, v.W);
}
