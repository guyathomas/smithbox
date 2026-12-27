using System.Numerics;
using System.Text;
using System.Text.Json;
using StudioCore.Application;
using StudioCore.Editors.Viewport;
using StudioCore.Renderer;
using Veldrid;
using Vortice.Vulkan;

namespace Smithbox.Parity.RendererPostScreenspaceFixtures;

/// <summary>
/// What the ambient occlusion, the reflections of the screen, the temporal anti-aliasing and the light shafts make of two frames of a random
/// scene, between which the camera moves a little. cases.jsonl has one case on each line. cases.bin has what is in the textures of the scene
/// that don't change (surface, indirect, reflection), and then for each frame the light, the depth and what was made of them.
/// </summary>
public sealed class RendererPostScreenspace() : PostPictures(32, 20), IFixtureGenerator
{
    public string Crate => "sb-render";

    private const int CaseCount = 28;

    private static readonly JsonSerializerOptions Options = new() { IncludeFields = true };

    public void Generate(Fixtures fixtures)
    {
        PrepareProgram();
        PrepareCard();
        // The application would fill it with its first frame. The table of textures isn't made without it.
        var handles = (List<TexturePool.TextureHandle>)typeof(TexturePool).GetField("_handles", Hidden).GetValue(SceneRenderer.GlobalTexturePool);
        handles[0].FillWithGPUTexture(Upload(VkFormat.R8G8B8A8Unorm, new byte[Width * Height * 4]));
        var bytes = new MemoryStream();
        var cases = Enumerable.Range(0, CaseCount).Select(number => JsonSerializer.Serialize(Case(number, bytes), Options) + "\n").ToArray();
        fixtures.Bytes("post_screenspace/cases.jsonl", Encoding.ASCII.GetBytes(string.Concat(cases)));
        fixtures.Bytes("post_screenspace/cases.bin", bytes.ToArray());
    }

    /// <summary>The first cases have one effect each</summary>
    private Dictionary<string, object> Settings(int number)
    {
        var changed = new Dictionary<string, object>();
        void Set(string name, object value) => Change(changed, name, value);
        var effects = new[] { "Ssao", "Ssr", "Taa", "Light_Shafts" };
        for (var i = 0; i < effects.Length; i++)
            Set("Post_" + effects[i], number < 16 ? number % 4 == i : Chance(0.7));
        Set("Post_Auto_Exposure", number >= 16 && Chance(0.6));
        foreach (var name in new[] { "Bloom", "Glow", "Fxaa" })
            Set("Post_" + name, false);
        Set("Post_Effects", true);
        Set("Map_Lighting", true);
        Set("Render_Mode", 1);
        Set("Post_Surface_View", 0);
        Set("Post_Ssao_Strength", Range(0.5f, 2));
        Set("Post_Ssr_Strength", Range(0.3f, 1.2f));
        Set("Map_Lighting_Exposure_Scale", Range(0.5f, 2));
        return changed;
    }

    private GparamLighting Lighting()
    {
        var lighting = new GparamLighting { Exposure = Range(0.5f, 6), AutoExposure = Chance(0.7), MiddleGray = Range(-4, 1) };
        lighting.Sun.Angle = new Vector2(Range(-0.6f, 0.1f), MathF.PI + Range(-0.8f, 0.8f));
        var effects = lighting.PostEffects;
        // It jumps to what it measures in the first frame, and stays there
        (effects.AutoExposure.LightAdaptSpeed, effects.AutoExposure.DarkAdaptSpeed) = (0, 0);
        var ssao = effects.Ssao;
        (ssao.UseNormal, ssao.SampleOffset, ssao.Scale, ssao.Offset) = (Chance(0.7), Range(50, 400), Range(0.5f, 3), Range(-0.3f, 0.1f));
        (ssao.KernelBaseDistance, ssao.KernelMin, ssao.KernelMax) = (Range(1, 50), Range(0.3f, 1), Range(0.5f, 4));
        (ssao.DepthFadeStart, ssao.DepthFadeRange, ssao.PrecisionDepth) = (Range(5, 60), Range(1, 50), Range(20, 200));
        ssao.DepthRejectRate = Range(0, 0.3f);
        var ssr = effects.Ssr;
        (ssr.Enabled, ssr.ShininessRejectThreshold, ssr.FresnelRejectThreshold) = (Chance(0.9), Range(0, 0.3f), Range(0, 0.2f));
        (ssr.DepthRejectThreshold, ssr.FadeToViewerStart, ssr.StepScaleMin, ssr.StepScaleMax) = (Range(30, 300), Range(-0.2f, 0.8f), Range(10, 80), Range(40, 120));
        (ssr.MipScale, ssr.MipOffset, ssr.DepthFadeRange, ssr.CrackDetectFactor) = (Range(0, 1.5f), Range(-0.5f, 1), Range(5, 60), Range(1, 1.6f));
        var smooth = effects.AntiAlias;
        (smooth.Enabled, smooth.Type, smooth.FeedbackWeight) = (Chance(0.95), Chance(0.9) ? 5 : 4, Range(0.3f, 1.05f));
        (smooth.JitterCount, smooth.SharpenIntensity) = (Random.Next(0, 17), Range(-0.2f, 1));
        (smooth.SharpenRangeMin, smooth.SharpenRangeMax) = (Range(-2, 0), Range(0, 2));
        smooth.BorderDepth = new Vector3(Range(5, 15), Range(15, 40), Range(40, 90));
        smooth.CancelByDepth = new Vector4(Vector(0, 0.6f), Range(0, 1.1f));
        var shaft = effects.LightShaft;
        (shaft.Enabled, shaft.Angle, shaft.EnableRefLight) = (Chance(0.95), new Vector2(Range(-0.6f, 0.1f), MathF.PI + Range(-0.8f, 0.8f)), Chance(0.5));
        (shaft.MaskDepthThreshold, shaft.SkyMaskSizeAngle, shaft.SkyMaskCenterPower) = (Range(20, 100), Range(0.5f, 2.5f), Range(0.2f, 3));
        (shaft.SkyMultiplyColor, shaft.SkyAddColor) = (new Vector4(Vector(-0.1f, 1), Range(0.5f, 3)), new Vector4(Vector(0, 0.3f), Range(0, 1)));
        (shaft.SkyColorSaturate, shaft.SkyColorThreshold, shaft.ExposureInfluenceAddColor) = (Range(-0.1f, 1.1f), Range(0, 0.5f), Range(0, 1.2f));
        (shaft.ParallelBeginAngle, shaft.ParallelEndAngle) = (Range(0, 1), Range(0, 2));
        (shaft.FadeOutBeginAngle, shaft.FadeOutEndAngle) = (Range(2, 4), Range(3, 6));
        (shaft.BlurRange, shaft.BlurRangeParallel, shaft.BlurFalloff, shaft.BlurCount) = (Range(0, 5), Range(-0.1f, 0.6f), Range(-0.2f, 3), Random.Next(0, 6));
        return lighting;
    }

    private static object Write(GparamLighting lighting)
    {
        if (lighting == null)
            return null;
        var effects = lighting.PostEffects;
        return new { lighting.Exposure, lighting.AutoExposure, lighting.MiddleGray, Sun = lighting.Sun.Angle, effects.Ssao, effects.Ssr, effects.AntiAlias, effects.LightShaft };
    }

    /// <summary>As the shaders of models write a normal</summary>
    private static Vector2 Octahedral(Vector3 normal)
    {
        var flat = new Vector2(normal.X, normal.Y) / (Math.Abs(normal.X) + Math.Abs(normal.Y) + Math.Abs(normal.Z));
        return normal.Z >= 0 ? flat : new Vector2((1 - Math.Abs(flat.Y)) * (flat.X >= 0 ? 1 : -1), (1 - Math.Abs(flat.X)) * (flat.Y >= 0 ? 1 : -1));
    }

    private static float[] Numbers(Matrix4x4 m) => [m.M11, m.M12, m.M13, m.M14, m.M21, m.M22, m.M23, m.M24, m.M31, m.M32, m.M33, m.M34, m.M41, m.M42, m.M43, m.M44];

    /// <summary>As the copies that the pipeline takes of its depth, but of colours, so that they can be filled from here</summary>
    private void ShowDepth(SceneDepth depth, byte[] bytes, bool hasPrevious)
    {
        var type = typeof(SceneDepth);
        var next = (int)type.GetField("Current", Hidden).GetValue(depth) ^ 1;
        var texture = Upload(VkFormat.R32Sfloat, bytes);
        var handle = SceneRenderer.GlobalTexturePool.AllocateTextureDescriptor();
        handle.FillWithGPUTexture(texture);
        ((Texture[])type.GetField("Copies", Hidden).GetValue(depth))[next] = texture;
        ((TexturePool.TextureHandle[])type.GetField("Handles", Hidden).GetValue(depth))[next] = handle;
        type.GetField("Current", Hidden).SetValue(depth, next);
        type.GetField("HasPrevious", Hidden).SetValue(depth, hasPrevious);
        // What a frame of the application begins with, once in each
        var pool = SceneRenderer.GlobalTexturePool;
        typeof(TexturePool).GetField("_lastUpdateFrame", Hidden).SetValue(pool, -1L);
        typeof(TexturePool).GetMethod("UpdateDescriptorTable", Hidden).Invoke(pool, [Device]);
    }

    private object Case(int number, Stream bytes)
    {
        var settings = Settings(number);
        var game = new[] { ProjectType.ER, ProjectType.SDT, ProjectType.DS3, ProjectType.NR }[Random.Next(4)];
        StudioCore.Smithbox.Orchestrator.SelectedProject = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } };
        var lighting = number < 8 || Chance(0.9) ? Lighting() : null;
        var pipeline = new SceneRenderPipeline(new RenderScene(), Device, Width, Height, false)
        {
            UseMapLighting = lighting != null, MapLightingSource = () => lighting, AllowTaa = true
        };
        var target = pipeline.Target;
        target.EnsureSize(Device, (uint)Width, (uint)Height);

        var isOrthographic = number % 9 == 8;
        var projection = isOrthographic
            ? ViewportUtils.CreateOrthographic(Device, true, Range(10, 60), Range(8, 40), 0.1f, 300)
            : ViewportUtils.CreatePerspective(Device, true, Range(0.6f, 1.4f), (float)Width / Height, 0.1f, 1000);
        var eye = Vector(-5, 5);
        var ahead = new Vector3(Range(-0.7f, 0.7f), Range(-0.4f, 0.3f), 1);

        Vector4 Light() => new(Vector(-0.05f, 1) * (Chance(0.15) ? Range(1, 30) : Range(0, 1)), 1);
        // Towards the camera and in z how rough, or no model
        Vector4 Shape()
        {
            var normal = Octahedral(new Vector3(Range(-1, 1), Range(-0.5f, 1), Range(-1, -0.2f)));
            return new Vector4(normal, Chance(0.15) ? -1 : Range(0, 0.8f), Range(0, 1));
        }
        // How far away. What is below 0 is a glossy floor or, above the horizon, the sky.
        var distances = Scene(() => new Vector4(Chance(0.5) ? -1 : Chance(0.3) ? Range(20, 100) : Range(2, 20)));
        var shapes = Scene(Shape);
        var floor = new Vector4(Octahedral(Vector3.UnitY), Range(0, 0.4f), Range(0.1f, 1));
        for (var i = 0; i < shapes.Length; i++)
            shapes[i] = distances[i].X < 0 ? floor : shapes[i];
        var surface = Halves(shapes);
        var (indirect, reflection) = (Packed(Scene(Light)), Packed(Scene(Light)));
        Set(target, "Surface", Upload(SceneTarget.SurfaceFormat, surface));
        Set(target, "Indirect", Upload(SceneTarget.IndirectFormat, indirect));
        Set(target, "Reflection", Upload(SceneTarget.ReflectionFormat, reflection));
        foreach (var part in new[] { surface, indirect, reflection })
            bytes.Write(part);

        // All of it leans a little
        var height = eye.Y - Range(1, 3);
        var (leanX, leanY) = (Range(-0.03f, 0.03f), Range(-0.03f, 0.03f));
        var colors = Scene(Light);
        var frames = new List<object>();
        for (var frame = 0; frame < 2; frame++)
        {
            if (frame == 1)
            {
                eye += Vector(-0.05f, 0.05f);
                ahead += Vector(-0.02f, 0.02f);
                // Something moved
                for (var i = 0; i < 60; i++)
                {
                    var at = Random.Next(6, 14) * Width + Random.Next(4, 12);
                    (distances[at], colors[at]) = (new Vector4(Range(2, 6)), Light());
                }
            }
            var view = Matrix4x4.CreateLookAtLeftHanded(eye, eye + ahead, Vector3.UnitY);
            Matrix4x4.Invert(view * projection, out var clipToWorld);
            var depth = new float[Width * Height];
            for (var i = 0; i < depth.Length; i++)
            {
                var distance = distances[i].X < 0 ? Floor(i) : distances[i].X * (1 + i % Width * leanX + i / Width * leanY);
                var clip = Vector4.Transform(new Vector3(0, 0, Math.Max(distance, 0.2f)), projection);
                depth[i] = distance <= 0 ? 0 : clip.Z / clip.W;
            }
            float Floor(int pixel)
            {
                Vector3 At(float depth)
                {
                    var (x, y) = ((pixel % Width + 0.5f) / Width * 2 - 1, 1 - (pixel / Width + 0.5f) / Height * 2);
                    var world = Vector4.Transform(new Vector4(x, y, depth, 1), clipToWorld);
                    return new Vector3(world.X, world.Y, world.Z) / world.W;
                }
                var (from, to) = (At(1), At(0.5f));
                var ray = to - from;
                var hit = from + ray * ((height - from.Y) / ray.Y);
                return ray.Y < 0 ? Vector3.Transform(hit, view).Z : 0;
            }
            var (light, stored) = (Halves(colors), depth.SelectMany(BitConverter.GetBytes).ToArray());

            var drawn = projection;
            if (TaaPass.Wants(pipeline.ActiveMapLighting))
            {
                // As SceneRenderPipeline.TestUpdateView does it
                var jitter = TaaPass.JitterFor(frame, (pipeline.ActiveMapLighting?.PostEffects.AntiAlias ?? new GparamAntiAlias()).JitterCount);
                var (x, y) = (jitter.X * 2.0f / Width, jitter.Y * 2.0f / Height);
                if (isOrthographic)
                    (drawn.M41, drawn.M42) = (drawn.M41 + x, drawn.M42 + y);
                else
                    (drawn.M31, drawn.M32) = (drawn.M31 + x * projection.M34, drawn.M32 + y * projection.M34);
            }
            (pipeline.SceneParams.View, pipeline.SceneParams.Projection, pipeline.SceneParams.EyePosition) = (view, drawn, new Vector4(eye, 0));
            Set(pipeline, "UnjitteredProjection", projection);
            Set(pipeline, "IsOrthographic", isOrthographic);
            Set(target, "Color", Upload(SceneTarget.ColorFormat, light));
            ShowDepth(pipeline.SceneDepth, stored, frame > 0);
            Texture made = null;
            Submit(commands => made = pipeline.PostProcess.Run(Device, commands, target, pipeline.ActiveMapLighting, pipeline.PostEffects));
            foreach (var part in new[] { light, stored, Pixels(made, SceneTarget.ColorFormat, 8) })
                bytes.Write(part);
            frames.Add(new { View = Numbers(view), Projection = Numbers(projection), Eye = eye, Ran = pipeline.PostProcess.LastActive.ToList() });
            if (pipeline.Ssr is { Ran: true })
            {
                var traced = Pixels(pipeline.Ssr.Result, SceneTarget.ColorFormat, 8);
                var hits = Enumerable.Range(0, Width * Height / 4).Count(i => BitConverter.ToHalf(traced, i * 8 + 6) > (Half)0);
                Console.WriteLine($"case {number}: {hits} rays of {Width * Height / 4} hit");
            }
        }
        pipeline.Dispose();
        return new { Game = (int)game, Settings = settings, Lighting = Write(lighting), Frames = frames };
    }
}
