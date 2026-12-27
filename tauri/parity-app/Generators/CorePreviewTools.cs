using System.Globalization;
using System.Numerics;
using StudioCore.Application;
using StudioCore.Editors.Common;

namespace Smithbox.Parity.CorePreviewTools;

/// <summary>Recorded cameras: how they move, how they are smoothed, and the files they are saved as.</summary>
public sealed class CorePreviewTools : IFixtureGenerator
{
    public string Crate => "ed-preview";

    public void Generate(Fixtures fixtures)
    {
        var random = new Random(41);
        float Float(float size) => (random.NextSingle() * 2 - 1) * size;
        var cases = new List<object>();
        foreach (var (count, seconds) in new[] { (0, 1f), (1, 1f), (2, 1f), (3, 0.05f), (40, 0.2f), (40, 0f), (60, 1.5f), (25, 99f) })
        {
            var clip = new CameraClip
            {
                Name = $"clip {count}/{seconds.ToString(CultureInfo.InvariantCulture)}", MapId = count % 2 == 0 ? "" : "m10_00_00_00", Created = new DateTime(2026, 5, 6, 7, 8, 9, DateTimeKind.Utc),
                CaptureRate = 24.5f, FovDegrees = 47.25f, Aspect = 2.5f
            };
            var time = 0f;
            var rotation = Quaternion.Identity;
            for (var i = 0; i < count; i++)
            {
                rotation = Quaternion.Normalize(rotation * Quaternion.CreateFromYawPitchRoll(Float(0.3f), Float(0.3f), Float(0.3f)));
                clip.Samples.Add(new CameraClipSample { Time = time, Position = new Vector3(Float(100), Float(100), Float(100)), Rotation = rotation });
                time += random.NextSingle() * 0.08f + 0.001f;
            }

            var before = Json(clip);
            clip = Read(before);
            var read = Json(clip);
            var times = Enumerable.Range(0, 12).Select(_ => Float(clip.Duration + 0.2f)).Append(0).Append(clip.Duration).ToArray();
            var sampled = times.Select(t => Text(clip.Sample(t))).ToArray();
            clip.Smooth(seconds);
            cases.Add(new { Seconds = Text(seconds), Before = before, Read = read, Times = Text(times), Sampled = sampled, Smoothed = clip.Samples.Select(Text).ToArray(), After = Json(clip) });
        }

        fixtures.Json("camera_clips.json", cases);
    }

    /// <summary>What the program writes for it.</summary>
    private static string Json(CameraClip clip)
    {
        CameraClipStore.Save(ProjectType.ER, clip);
        var text = File.ReadAllText(clip.FilePath);
        File.Delete(clip.FilePath);
        return text;
    }

    private static CameraClip Read(string text)
    {
        var folder = CameraClipStore.FolderFor(ProjectType.ER);
        var path = Path.Join(folder, "read.json");
        File.WriteAllText(path, text);
        CameraClipStore.Refresh();
        var clip = CameraClipStore.Clips(ProjectType.ER).Single();
        File.Delete(path);
        return clip;
    }

    private static string Text(params float[] values) => string.Join(' ', values.Select(v => v.ToString("R", CultureInfo.InvariantCulture)));

    private static string Text(CameraClipSample s) => Text(s.Time, s.Position.X, s.Position.Y, s.Position.Z, s.Rotation.X, s.Rotation.Y, s.Rotation.Z, s.Rotation.W);
}
