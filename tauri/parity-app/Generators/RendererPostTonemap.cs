using System.Numerics;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Renderer;
using Veldrid;
using Vortice.Vulkan;

namespace Smithbox.Parity.RendererPostTonemapFixtures;

/// <summary>
/// What the end of a picture makes of a random scene: the auto exposure over two frames, the bloom, the glow, the surface views, the curves,
/// the colour grading and FXAA. It needs a Vulkan device (a software one will do, and is best, as the test has the same).
///
/// luts/*.tpf are files with tables of colours, and luts.json is what is found in them. cases.jsonl has one case on each line, and cases.bin
/// what is in the textures of the scene, then the light of the frame before, then the state of the exposure after both frames, and the
/// picture.
/// </summary>
public sealed class RendererPostTonemap() : PostPictures(20, 14), IFixtureGenerator
{
    public string Crate => "sb-render";

    private const int CaseCount = 48;

    private static readonly JsonSerializerOptions Options = new() { IncludeFields = true };

    private ColorGradingLuts _luts;

    public void Generate(Fixtures fixtures)
    {
        PrepareProgram();
        fixtures.Bytes("post_tonemap/luts.json", Encoding.ASCII.GetBytes(JsonSerializer.Serialize(Luts(fixtures), Options)));
        PrepareCard();
        var bytes = new MemoryStream();
        var cases = Enumerable.Range(0, CaseCount).Select(number => JsonSerializer.Serialize(Case(number, bytes), Options) + "\n").ToArray();
        fixtures.Bytes("post_tonemap/cases.jsonl", Encoding.ASCII.GetBytes(string.Concat(cases)));
        fixtures.Bytes("post_tonemap/cases.bin", bytes.ToArray());
    }

    /// <summary>An uncompressed one. The table is a plain one with other brightness, so that the files are small when they are packed.</summary>
    private byte[] Dds(int width, int height, uint redMask)
    {
        var dds = new byte[128 + width * height * 4];
        "DDS "u8.CopyTo(dds);
        void Word(int at, uint value) => BitConverter.TryWriteBytes(dds.AsSpan(at), value);
        Word(4, 124);
        Word(8, 0x1007);
        Word(12, (uint)height);
        Word(16, (uint)width);
        Word(28, 1);
        Word(76, 32);
        Word(80, 0x41);
        Word(88, 32);
        Word(92, redMask);
        Word(96, 0xFF00);
        Word(100, 0xFF0000);
        Word(104, 0xFF000000);
        Word(108, 0x1000);
        var (scale, shift) = (Vector(8, 17), Vector(-20, 40));
        for (var y = 0; y < height; y++)
        {
            for (var x = 0; x < width; x++)
            {
                var color = new Vector3(x, y % 16, y / 16) * scale + shift;
                byte[] pixel = [(byte)Math.Clamp(color.X, 0, 255), (byte)Math.Clamp(color.Y, 0, 255), (byte)Math.Clamp(color.Z, 0, 255), 255];
                pixel.CopyTo(dds, 128 + (y * width + x) * 4);
            }
        }
        return dds;
    }

    private object Luts(Fixtures fixtures)
    {
        var files = new Dictionary<string, byte[]>();
        void File(int area, params (string Name, byte[] Data)[] textures)
        {
            var tpf = new TPF { Encoding = 1, Flag2 = 3 };
            foreach (var (name, data) in textures)
                tpf.Textures.Add(new TPF.Texture(name, 0, 0, data, TPF.TPFPlatform.PC));
            files[$"m{area:00}"] = tpf.Write();
        }
        byte[] Table() => Dds(16, 256, 0xFF);
        File(10, ("m10_00_CGrading0005", Table()), ("m10_01_cgrading0900", Table()));
        // Another name, size or layout
        File(60, ("m60_00_CGrading0001", Table()), ("m60_00_CGrading0005", Table()), ("m60_00_CGrading001", Table()), ("xm60_00_CGrading0002", Table()),
            ("m60_00_CGrading0003", Dds(16, 128, 0xFF)), ("m60_00_CGrading0004", Dds(16, 256, 0xFF0000)), ("M60_10_CGrading0005", Table()));
        files["m21"] = [1, 2, 3, 4];
        foreach (var (name, bytes) in files)
            fixtures.Bytes($"post_tonemap/luts/{name}.tpf", bytes);

        var failed = new List<string>();
        _luts = ColorGradingLuts.Load("/map/m{0:D2}/common/m{0:D2}_cgrading.tpf.dcx",
            path => files.TryGetValue(path[5..8], out var bytes) ? (Memory<byte>?)bytes : null, (path, _) => failed.Add(path));
        var found = new List<object>();
        foreach (var area in new[] { "m10_00", "m10_01", "M10_00", "m60_00", "m60_10", "m60_99", "m12_00", "m1", "" })
        {
            foreach (var id in new[] { -1, 1, 5, 900, 7 })
                found.Add(new { Area = area, Id = id, Place = _luts.Find(area, id), Own = _luts.Find(area, id, true) });
        }
        return new
        {
            Entries = _luts.Entries.Select(entry => new { entry.Owner, entry.Id }), Atlas = _luts.Atlas.Aggregate(0ul, (sum, value) => unchecked(sum * 31 + value)).ToString(), Failed = failed, Found = found
        };
    }

    /// <summary>Settings that nothing here depends on are left out</summary>
    private Dictionary<string, object> Settings(int number)
    {
        var changed = new Dictionary<string, object>();
        void Set(string name, object value) => Change(changed, name, value);
        foreach (var name in new[] { "Ssao", "Ssr", "Taa", "Light_Shafts" })
            Set("Post_" + name, false);
        foreach (var name in new[] { "Auto_Exposure", "Bloom", "Glow", "Fxaa", "Color_Grading", "Tone_Correction" })
            Set("Post_" + name, Chance(0.75));
        Set("Post_Effects", Chance(0.9));
        Set("Map_Lighting", Chance(0.9));
        Set("Render_Mode", Chance(0.92) ? 1 : 0);
        Set("ToneMap", Chance(0.5) ? 0 : Random.Next(1, 4));
        Set("ToneMap_Exposure", Chance(0.1) ? -1 : Range(0.3f, 2));
        Set("ToneMap_White_Point", Range(0, 3));
        Set("Post_Bloom_Strength", Range(0, 3));
        Set("Post_Glow_Strength", Range(0, 2));
        Set("Map_Lighting_Exposure_Scale", Range(0.5f, 2));
        // The last ones look at the surfaces
        Set("Post_Surface_View", Math.Max(number - CaseCount + 9, 0));
        Set("Texturing_Mode", number == CaseCount / 2 ? 1 : 0);
        return changed;
    }

    private GparamLighting Lighting()
    {
        var lighting = new GparamLighting
        {
            Exposure = Range(0.5f, 6), AutoExposure = Chance(0.7), MiddleGray = Range(-8, 1), ReinhardContrast = Range(0, 2), ReinhardWhiteBalance = Range(0, 2),
            ToneMapMode = new[] { 8, 8, 7, 3, GparamLighting.BloodborneExpMode, GparamLighting.YebisFilmicMode }[Random.Next(6)],
            ToneCorrection = new GparamToneCorrection
            {
                Enabled = Chance(0.5), Brightness = Vector(0.6f, 1.4f), Contrast = Vector(0.6f, 1.4f), Saturation = Range(0, 2), Hue = Chance(0.5) ? Range(-90, 90) : 0
            }
        };
        var effects = lighting.PostEffects;
        (effects.AutoExposure.AdaptionMin, effects.AutoExposure.AdaptionMax) = (Range(-2, 0), Range(0, 2));
        (effects.AutoExposure.LightAdaptSpeed, effects.AutoExposure.DarkAdaptSpeed) = (Range(0, 1.1f), Range(0, 1.1f));
        effects.AutoExposure.CenterWeight = Range(0, 9);
        var bloom = effects.Bloom;
        (bloom.Enabled, bloom.NumLevels, bloom.Luminance, bloom.Threshold) = (Chance(0.8), Random.Next(-1, 10), Range(0, 2), Range(0, 2));
        (bloom.Alpha, bloom.GaussianRadiusScale, bloom.SaturateControl) = (Range(-0.1f, 1), Range(-0.2f, 2), Range(-0.2f, 1.2f));
        var glow = effects.Glow;
        (glow.Enabled, glow.NumLevels, glow.BlurSmoothness) = (Chance(0.8), Random.Next(-1, 10), Range(0, 2));
        (glow.BlurSampleScale, glow.BlurRgbScale) = (Range(0, 2), Range(-0.1f, 2));
        var smooth = effects.AntiAlias;
        (smooth.Enabled, smooth.FxaaAlpha, smooth.FxaaReduceMin) = (Chance(0.9), Range(0, 1.3f), Range(-0.01f, 0.05f));
        (smooth.FxaaReduceMul, smooth.FxaaSpanMax) = (Range(0, 0.4f), Range(-1, 10));
        var grading = effects.ColorGrading;
        (grading.Enabled, grading.LutSourceId, grading.NextLutSourceId) = (Chance(0.8), Id(), Id());
        grading.Blend = Range(-0.2f, 1.2f);
        return lighting;

        int Id() => new[] { 1, 5, 900, -1 }[Random.Next(4)];
    }

    private static object Write(GparamLighting lighting)
    {
        if (lighting == null)
            return null;
        var effects = lighting.PostEffects;
        var (bloom, glow, smooth, grading) = (effects.Bloom, effects.Glow, effects.AntiAlias, effects.ColorGrading);
        return new
        {
            lighting.Exposure, lighting.AutoExposure, lighting.MiddleGray, lighting.ReinhardContrast, lighting.ReinhardWhiteBalance, lighting.ToneMapMode,
            lighting.ToneCorrection,
            Adapt = new[]
            {
                effects.AutoExposure.AdaptionMin, effects.AutoExposure.AdaptionMax, effects.AutoExposure.LightAdaptSpeed, effects.AutoExposure.DarkAdaptSpeed,
                effects.AutoExposure.CenterWeight
            },
            Bloom = new { bloom.Enabled, bloom.NumLevels, Numbers = new[] { bloom.Luminance, bloom.Threshold, bloom.Alpha, bloom.GaussianRadiusScale, bloom.SaturateControl } },
            Glow = new { glow.Enabled, glow.NumLevels, Numbers = new[] { glow.BlurSmoothness, glow.BlurSampleScale, glow.BlurRgbScale } },
            Fxaa = new { smooth.Enabled, Numbers = new[] { smooth.FxaaAlpha, smooth.FxaaReduceMin, smooth.FxaaReduceMul, smooth.FxaaSpanMax } },
            Grading = new { grading.Enabled, grading.LutSourceId, grading.NextLutSourceId, grading.Blend }
        };
    }

    private object Case(int number, Stream bytes)
    {
        var settings = Settings(number);
        var game = new[] { ProjectType.ER, ProjectType.SDT, ProjectType.DS3, ProjectType.BB, ProjectType.NR }[Random.Next(5)];
        StudioCore.Smithbox.Orchestrator.SelectedProject = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } };
        var lighting = Chance(0.9) ? Lighting() : null;
        var area = new[] { "m10_00", "m60_10", "m12_00" }[Random.Next(3)];
        if (lighting != null)
        {
            var grading = lighting.PostEffects.ColorGrading;
            var own = GparamProfile.Current.LutOwnAreaOnly;
            (grading.Luts, grading.Slot, grading.NextSlot) = (_luts, _luts.Find(area, grading.LutSourceId, own), _luts.Find(area, grading.NextLutSourceId, own));
        }

        var pipeline = new SceneRenderPipeline(new RenderScene(), Device, Width, Height, false)
        {
            UseMapLighting = lighting != null, MapLightingSource = () => lighting, CanReduceToMapLights = Chance(0.5)
        };
        var glows = Chance(0.8);
        Set(pipeline, "GlowDrawn", glows);
        var target = pipeline.Target;
        target.EnsureSize(Device, (uint)Width, (uint)Height);

        Vector4 Light() => new(Vector(-0.05f, 1) * (Chance(0.15) ? Range(1, 30) : Range(0, 1)), 1);
        var color = Halves(Scene(Light));
        var before = Halves(Scene(Light));
        var surface = Halves(Scene(() => new Vector4(Range(-1, 1), Range(-1, 1), Chance(0.3) ? -1 : Range(0, 1), Range(0, 1))));
        var (indirect, reflection, glow) = (Packed(Scene(Light)), Packed(Scene(Light)), Packed(Scene(() => Chance(0.6) ? Vector4.Zero : Light())));
        var output = Upload(FxaaPass.ImageFormat, new byte[Width * Height * 4]);
        var framebuffer = Device.ResourceFactory.CreateFramebuffer(new FramebufferDescription(null, output));
        Set(target, "Surface", Upload(SceneTarget.SurfaceFormat, surface));
        Set(target, "Indirect", Upload(SceneTarget.IndirectFormat, indirect));
        Set(target, "Reflection", Upload(SceneTarget.ReflectionFormat, reflection));
        Set(target, "Glow", Upload(SceneTarget.GlowFormat, glow));

        var states = new List<byte[]>();
        foreach (var light in new[] { before, color })
        {
            Thread.Sleep(Random.Next(60));
            Set(target, "Color", Upload(SceneTarget.ColorFormat, light));
            Submit(commands =>
            {
                // As VulkanViewport.Draw does it
                var active = pipeline.ActiveMapLighting;
                var source = pipeline.PostProcess.Run(Device, commands, target, active, pipeline.PostEffects);
                var passThrough = pipeline.SurfaceView.ShowsDisplayValues || !RenderMode.IsGame || pipeline.MapLightsOnly;
                var smooths = pipeline.PostEffects && pipeline.Fxaa.IsActive(active);
                if (smooths)
                {
                    pipeline.Fxaa.BeginImage(Device, commands, target);
                    pipeline.ToneMap.Draw(Device, commands, source, FxaaPass.ImageOutputs, Vector2.Zero, active, pipeline.AutoExposure, passThrough);
                }
                commands.SetFramebuffer(framebuffer);
                commands.SetFullViewport(0);
                if (smooths)
                    pipeline.Fxaa.Draw(Device, commands, FxaaPass.ImageOutputs, Vector2.Zero, active);
                else
                    pipeline.ToneMap.Draw(Device, commands, source, FxaaPass.ImageOutputs, Vector2.Zero, active, pipeline.AutoExposure, passThrough);
            });
            states.Add(pipeline.AutoExposure.Applied ? Read(pipeline.AutoExposure.StateBuffer) : new byte[16]);
        }
        var parameters = (AutoExposureParam)typeof(AutoExposurePass).GetField("Params", Hidden).GetValue(pipeline.AutoExposure);
        var ran = pipeline.PostProcess.LastActive.ToList();
        if (pipeline.PostEffects && pipeline.Fxaa.IsActive(pipeline.ActiveMapLighting))
            ran.Add("FXAA");

        pipeline.Dispose();
        foreach (var part in new[] { color, surface, indirect, reflection, glow, before, states[0], states[1], Pixels(output, FxaaPass.ImageFormat, 4) })
            bytes.Write(part);
        return new
        {
            Game = (int)game, IsMapEditor = pipeline.CanReduceToMapLights, Settings = settings, Lighting = Write(lighting), Area = area, Glows = glows,
            Seconds = parameters.Adapt.X, Ran = ran
        };
    }
}
