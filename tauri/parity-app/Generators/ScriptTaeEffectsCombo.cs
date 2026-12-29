using Havok;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.TimeActEditor;
using StudioCore.Renderer;
using StudioCore.Utilities;

namespace Smithbox.Parity.ScriptTaeEffectsComboFixtures;

/// <summary>
/// Exercise the application's real HKX writer and event cuts with the
/// same synthetic, fully readable clips as the renderer tests.
/// </summary>
public sealed class ScriptTaeEffectsCombo : IFixtureGenerator
{
    public string Crate => "ed-tae";

    public void Generate(Fixtures fixtures)
    {
        HavokProfile.ResourceFolder = Path.GetFullPath(Path.Join(fixtures.Directory, "../../../../../src/Havok/Havok.Core/Res"));
        var clips = Path.GetFullPath(Path.Join(fixtures.Directory, "../../../sb-resources/tests/fixtures/animation_data/clips"));

        object Bake(ProjectType game, string first, string second)
        {
            var data = new[] { first, second }
                .Select(name => DCX.Decompress(File.ReadAllBytes(Path.Join(clips, name + ".hkx.dcx"))).ToArray()).ToArray();
            var skeleton = HavokAnimationReader.ReadSkeleton(game, data[0], null);
            var steps = new List<TimeActComboBakeStep>();
            for (int i = 0; i < data.Length; i++)
            {
                var clip = HavokAnimationReader.ReadClip(game, data[i], null, skeleton);
                var animation = new TAE.Animation(i, new TAE.Animation.AnimMiniHeader.Standard(), "");
                var group = new TAE.EventGroup(192);
                animation.EventGroups.Add(group);
                var start = clip.FrameDuration;
                var end = clip.Duration - clip.FrameDuration;
                void Add(int id, float from, float to)
                {
                    var ev = new TAE.Event(from, to, id, i, new byte[]{1, 2, 3, 4}, false);
                    if (id != 5)
                        ev.Group = group;
                    animation.Events.Add(ev);
                }
                Add(1, end, end);
                Add(2, start, 100);
                Add(3, 0, start);
                Add(4, 0, clip.Duration);
                Add(5, start, start);
                steps.Add(new TimeActComboBakeStep(animation, clip, start, end, i == 0 ? 0 : clip.FrameDuration * 2));
            }
            var result = TimeActComboBake.BakeClip(game, data[0], null, skeleton, steps);
            var name = $"{first}_{second}";
            fixtures.Bytes($"playback/combos/{name}.hkx", result.Bytes);
            var events = TimeActComboBake.BuildAnimation(4000, "a000_004000.hkx", steps, false);
            return new { Game = game.ToString(), First = first, Second = second, Name = name, result.FrameCount, result.Duration,
                result.HasRootMotion, Format = result.Write.Format.ToString(),
                Events = events.Events.Select(e => new { e.Type, e.StartTime, e.EndTime,
                    Group = e.Group == null ? -1 : events.EventGroups.IndexOf(e.Group), e.Unk04 }).ToArray() };
        }

        fixtures.Json("playback/combos/baked.json", new[] {
            Bake(ProjectType.DS3, "ds3_interleaved", "ds3_spline"),
            Bake(ProjectType.ER, "er_spline", "er_quantized"),
            Bake(ProjectType.ER, "er_quantized", "er_interleaved"),
        });
    }
}
