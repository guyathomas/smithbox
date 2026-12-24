using System.Collections;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using System.Text;
using System.Text.Json;
using Microsoft.Extensions.Logging;
using StudioCore.Application;
using StudioCore.Renderer;
using Veldrid;

namespace Smithbox.Parity.RendererScenePipelineFixtures;

/// <summary>
/// What SceneRenderPipeline tells the shaders of a frame, for made-up settings, lightings and lights, and the tables of the
/// games. Nothing is drawn, but the pipeline makes its buffers, so it needs a Vulkan device (a software one will do).
///
/// Every file has one JSON value on each line.
/// </summary>
public sealed class RendererScenePipeline : IFixtureGenerator
{
    public string Crate => "sb-render";

    private const BindingFlags Hidden = BindingFlags.Instance | BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public;
    private static readonly string Natives = Path.Join(AppContext.BaseDirectory, "runtimes", "linux-x64", "native");
    private static readonly JsonSerializerOptions Options = new() { IncludeFields = true };

    private readonly Random _random = new(1);

    private static byte[] Lines(IEnumerable<object> values) =>
        Encoding.ASCII.GetBytes(string.Concat(values.Select(value => JsonSerializer.Serialize(value, Options) + "\n")));

    private static string Hex<T>(T value) where T : unmanaged => Convert.ToHexString(MemoryMarshal.AsBytes(new ReadOnlySpan<T>(ref value)));

    public void Generate(Fixtures fixtures)
    {
        // An earlier build of the application (-p:AppBinaries) brings its libraries, but doesn't say where they are
        AssemblyLoadContext.Default.ResolvingUnmanagedDll += (_, name) =>
            NativeLibrary.TryLoad(Path.Join(Natives, $"lib{name}.so"), out var library) ? library : 0;
        CFG.Current = new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        StudioCore.Smithbox.Orchestrator = (ProjectOrchestrator)RuntimeHelpers.GetUninitializedObject(typeof(ProjectOrchestrator));

        fixtures.Bytes("scene_pipeline/layouts.jsonl", Lines([Layout<SceneParam>(), Layout<SceneLightingData>(), Layout<MapDirectionalLightData>()]));
        fixtures.Bytes("scene_pipeline/defaults.jsonl", Lines(Flat("", new GparamLighting())));
        fixtures.Bytes("scene_pipeline/games.jsonl", Lines(Enum.GetValues<ProjectType>().Select(Game)));
        fixtures.Bytes("scene_pipeline/timezones.jsonl", Lines(Timezones()));

        SceneRenderer.Initialize(GraphicsDevice.CreateVulkan(new GraphicsDeviceOptions(false)));
        fixtures.Bytes("scene_pipeline/frames.jsonl", Lines(Frames(60)));
    }

    private static object Layout<T>() where T : struct => typeof(T).GetFields(BindingFlags.Instance | BindingFlags.Public)
        .Select(field => new { field.Name, Start = (int)Marshal.OffsetOf<T>(field.Name) }).OrderBy(field => field.Start)
        .Append(new { Name = "", Start = Unsafe.SizeOf<T>() });

    /// <summary>All numbers and switches in an object and those in it, each with its path</summary>
    private static IEnumerable<object> Flat(string path, object value)
    {
        foreach (var field in value.GetType().GetFields(BindingFlags.Instance | BindingFlags.Public))
        {
            var (name, inner) = ($"{path}{field.Name}", field.GetValue(value));
            switch (inner)
            {
                case bool or int or float:
                    yield return new { Name = name, Value = Convert.ToDouble(inner) };
                    break;
                case Vector2 or Vector3 or Vector4:
                case object when inner.GetType().Name.StartsWith("Gparam"):
                    foreach (var item in Flat(name + ".", inner))
                        yield return item;
                    break;
            }
        }
    }

    private static object Game(ProjectType game)
    {
        var (render, gparam) = (RenderProfile.For(game), GparamProfile.For(game));
        var effects = gparam.CreateDefaults();
        return new
        {
            Game = (int)game,
            Family = render.Family.ToString(),
            Render = new[]
            {
                render.Flver0, render.OptimizedFlverLoad, render.Matbin, render.MatbinTexturePaths, render.GlossInSpecular, render.Metallic,
                render.DesMaterials, render.MaterialLightingType, render.SpeedTreeVertices, render.VertexAlphaOpacity
            },
            Lighting = new[]
            {
                gparam.Supported, gparam.DrawParamLighting, gparam.HasSsr, gparam.HasVolumetricFog, gparam.HasGsLightShaft, gparam.HasTaa,
                gparam.HasTimezones, gparam.HasLightProbes, gparam.HasDolLightmaps, gparam.MapLightsOnly, gparam.LutOwnAreaOnly, gparam.BloodborneToneMap
            },
            Exposure = gparam.Exposure.ToString(),
            Scales = new[] { gparam.LightmapScale, gparam.FogDensityScale, gparam.BloomScale },
            Texts = gparam.SharedFiles.Append(gparam.ExposureField).Append(gparam.AutoExposureField),
            Lut = gparam.LutPathFormat is { } format ? string.Format(format, 7) : null,
            Effects = new[] { effects.Ssr.Enabled, effects.VolumetricFog.Enabled, effects.LightShaft.Enabled }, AntiAlias = effects.AntiAlias.Type
        };
    }

    private IEnumerable<object> Timezones()
    {
        var hours = GparamLighting.TimeKeys.Concat([-30, -1, 23.99f, 24, 25, 100]).Concat(Enumerable.Range(0, 60).Select(_ => Range(-10, 40)));
        yield return new { Keys = GparamLighting.TimeKeys, Names = GparamLighting.TimezoneNames };
        foreach (var hour in hours)
        {
            var (from, to, ratio) = GparamLighting.TimezonesAt(hour);
            yield return new { Hour = hour, From = from, To = to, Ratio = ratio };
        }
    }

    private float Range(float from, float to) => from + (float)_random.NextDouble() * (to - from);

    private bool Chance(double chance) => _random.NextDouble() < chance;

    private Vector3 Vector(float from, float to) => new(Range(from, to), Range(from, to), Range(from, to));

    private Vector4 Color() => new(Vector(0, 1), Range(0, 5));

    /// <summary>Settings that no part of the parameters depends on are left out</summary>
    private Dictionary<string, object> Settings()
    {
        var changed = new Dictionary<string, object>();
        void Set(string name, object value)
        {
            var member = typeof(ViewportSettings).GetMember(name).Single();
            if (member is FieldInfo field)
                field.SetValue(RenderSettings.Viewport, value);
            else
                ((PropertyInfo)member).SetValue(RenderSettings.Viewport, value);
            changed[name] = value;
        }

        string[] switches =
        [
            "Enable_Texturing", "Enable_Selection_Dithering", "Enable_Selection_Tint", "Camera_Light", "Shadows", "GI_Enable", "GI_Auto_Exposure",
            "GI_Normalize_Reflections", "Map_Lighting", "Map_Lighting_Hemi_Inside_Volumes", "Map_Lighting_Model_Lights", "Map_Lighting_Background",
            "Map_DrawParam_Env_Lighting", "Post_Effects", "Post_Taa", "Post_Wet", "Post_Wet_Rain_Mask", "Camera_Clip_Enabled", "Wireframe_Only",
            "Material_Layer_Blending", "Material_Unlit", "Material_Wind", "Material_Emissive"
        ];
        foreach (var name in switches)
            Set("Viewport_" + name, Chance(0.75));
        string[] colors =
        [
            "Selection_Tint_Color", "Untextured_Selection_Tint_Color", "Selection_Outline_Color", "Scene_Sun_Color", "Camera_Light_Color",
            "Wireframe_Line_Color", "Bg_Color"
        ];
        foreach (var name in colors)
            Set("Viewport_" + name, Vector(0, 1));
        Set("Viewport_Scene_Light_Direction", Vector(-1, 1));
        // Some of them past their limits
        (string Name, float From, float To)[] numbers =
        [
            ("Selection_Tint_Strength", 0, 1), ("Scene_Sun_Intensity", 0, 4), ("Scene_Direct_Light_Mult", 0, 3), ("Scene_Indirect_Light_Mult", 0, 3),
            ("Scene_Brightness", 0, 3), ("Camera_Light_Intensity", -1, 9), ("Camera_Light_Range", -1, 50), ("Shadow_Strength", -0.5f, 1.5f),
            ("Collision_Opacity", -0.5f, 1.5f), ("GI_Intensity", 0, 3), ("Map_Lighting_Exposure_Scale", 0, 3), ("Map_Lights_Only_Base_Scale", -0.5f, 1.5f),
            ("Flat_Model_Brightness", 0, 2), ("Flat_Model_Saturation", 0, 2), ("Selection_Dither_Opacity", 0, 1), ("Camera_Clip_Radius", 0, 20),
            ("Wireframe_Line_Opacity", -0.5f, 1.5f), ("Wireframe_Line_Width", 0, 10), ("Wind_Direction", 0, 360), ("Wind_Strength", 0, 2)
        ];
        foreach (var (name, from, to) in numbers)
            Set("Viewport_" + name, Range(from, to));
        Set("Viewport_Render_Mode", Chance(0.8) ? 1 : 0);
        Set("Viewport_Texturing_Mode", _random.Next(2));
        Set("Viewport_Lighting_Debug_View", _random.Next(-1, 6));
        return changed;
    }

    private GparamDirectionalLight Directional() => new()
    {
        Angle = new Vector2(Range(-2, 2), Range(-4, 4)), Diffuse = Color(), Specular = Color(), Enabled = Chance(0.7), FollowCamera = Chance(0.5)
    };

    private GparamLighting Lighting(bool withModels)
    {
        var lighting = new GparamLighting
        {
            Sun = Directional(), Light1 = Directional(), LocalLight1 = Directional(), LocalLight2 = Directional(), HemiUp = Color(), HemiDown = Color(),
            Exposure = Range(0, 6), EnvMapSaturate = Range(0, 2), EnvMapScale = Color(), BackgroundColor = new Vector4(Vector(-0.2f, 1), Range(0, 3)),
            Models = withModels ? Lighting(false) : null
        };
        lighting.Shadow.Density = Range(-0.2f, 1.2f);
        lighting.PostEffects.AntiAlias.JitterCount = _random.Next(-1, 17);
        lighting.PostEffects.AntiAlias.Type = Chance(0.8) ? 5 : 4;
        lighting.PostEffects.Wet = new GparamWet
        {
            OverrideAlbedo = Color(), OverrideShininess = Range(0, 1), AlbedoRate = Range(-0.2f, 1.2f), ShininessRate = Range(-0.2f, 1.2f),
            Wetness = Chance(0.6) ? Range(-0.2f, 1.2f) : 0
        };
        // Their textures aren't loaded
        lighting.Env = new GparamEnvLighting { Enabled = Chance(0.5), DiffuseTexture = "a", DiffuseColor = Color(), SpecularColor = Color() };
        return lighting;
    }

    /// <summary>What the test reads of a lighting</summary>
    private static object Write(GparamLighting lighting)
    {
        if (lighting == null)
            return null;
        object Light(GparamDirectionalLight light) => new { light.Angle, light.Diffuse, light.Specular, light.Enabled, light.FollowCamera };
        var wet = lighting.PostEffects.Wet;
        return new
        {
            Lights = new[] { lighting.Sun, lighting.Light1, lighting.LocalLight1, lighting.LocalLight2 }.Select(Light), lighting.HemiUp, lighting.HemiDown,
            lighting.Exposure, lighting.EnvMapSaturate, lighting.EnvMapScale, lighting.BackgroundColor, lighting.Shadow.Density,
            lighting.PostEffects.AntiAlias.JitterCount, Wet = new { wet.OverrideAlbedo, wet.OverrideShininess, wet.AlbedoRate, wet.ShininessRate, wet.Wetness },
            Env = new { lighting.Env.Enabled, lighting.Env.DiffuseColor, lighting.Env.SpecularColor }, Models = Write(lighting.Models)
        };
    }

    private SceneLight Light() => new()
    {
        Type = (SceneLightType)_random.Next(3), Enabled = Chance(0.8), Position = Vector(-50, 50), Direction = Chance(0.2) ? Vector3.Zero : Vector(-1, 1),
        Color = Vector(0, 1), Intensity = Range(-1, 10), Range = Range(-2, 40), FadeAcrossRange = Chance(0.5), LinearFade = Chance(0.5),
        FullStrengthRange = Range(-5, 50), InnerConeAngleDegrees = Range(-10, 95), OuterConeAngleDegrees = Range(-10, 95)
    };

    private static float[] Numbers(Matrix4x4 matrix) => MemoryMarshal.Cast<Matrix4x4, float>(new ReadOnlySpan<Matrix4x4>(ref matrix)).ToArray();

    private static void Set(object on, string member, object value)
    {
        for (var type = on.GetType(); type != null; type = type.BaseType)
        {
            if ((type.GetField(member, Hidden) ?? type.GetField($"<{member}>k__BackingField", Hidden)) is not { } field)
                continue;
            field.SetValue(on, value);
            return;
        }
        throw new MissingMemberException(member);
    }

    private IEnumerable<object> Frames(int count)
    {
        var games = Enum.GetValues<ProjectType>().Where(game => game != ProjectType.Undefined).ToArray();
        var device = SceneRenderer.Device;
        var tasks = (Queue<Action<GraphicsDevice, CommandList>>)typeof(SceneRenderer).GetFields(Hidden)
            .Single(field => field.Name == "BackgroundUploadQueue").GetValue(null);

        for (var number = 0; number < count; number++)
        {
            var settings = Settings();
            var game = games[_random.Next(games.Length)];
            StudioCore.Smithbox.Orchestrator.SelectedProject = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } };
            var lighting = Chance(0.7) ? Lighting(Chance(0.6)) : null;
            var parts = Enumerable.Range(0, _random.Next(3)).Select(_ => Lighting(Chance(0.5))).ToArray();
            var lights = Enumerable.Range(0, Chance(0.1) ? 25 : _random.Next(6)).Select(_ => Light()).ToArray();
            var scene = new RenderScene();
            foreach (var light in lights)
                scene.Lights.Add(light);

            var size = (Width: _random.Next(1, 300), Height: _random.Next(1, 200));
            var pipeline = new SceneRenderPipeline(scene, device, size.Width, size.Height, false)
            {
                UseMapLighting = lighting != null, MapLightingSource = () => lighting, CanReduceToMapLights = Chance(0.7), AllowTaa = true,
                UseIrradianceVolumes = Chance(0.8), UseMapLights = Chance(0.8), EnvMapTexture = (uint)_random.Next(500)
            };
            SceneRenderer.MapLightSets = parts;
            pipeline.Target.EnsureSize(device, (uint)size.Width, (uint)size.Height);
            var jitterFrame = (long)_random.Next(100);
            Set(pipeline, "JitterFrame", jitterFrame);
            var volumes = (Count: (uint)_random.Next(200), AutoExposure: Range(0, 3));
            Set(SceneRenderer.IrradianceVolumes, "Count", volumes.Count);
            SceneRenderer.IrradianceVolumes.AutoExposure = volumes.AutoExposure;
            var mapLights = (uint)_random.Next(5000);
            Set(SceneRenderer.MapLights, "Count", mapLights);
            NavVolumeSlice.Height = Range(-20, 20);
            NavVolumeSlice.Enabled = Chance(0.5);
            NavVolumeSlice.ShowCrossSection = Chance(0.5);

            var eye = Vector(-100, 100);
            var projection = Chance(0.7)
                ? Matrix4x4.CreatePerspectiveFieldOfView(Range(0.3f, 2), size.Width / (float)size.Height, 0.1f, 2000)
                : Matrix4x4.CreateOrthographic(Range(1, 100), Range(1, 100), 0.1f, 2000);
            var view = Matrix4x4.CreateLookAt(eye, eye + Vector(-1, 1), Vector3.UnitY);

            tasks.Clear();
            pipeline.UpdateSceneParameters(projection, view, eye, 0, 0);
            var commands = SceneRenderer.Factory.CreateCommandList(QueueType.Graphics);
            while (tasks.TryDequeue(out var task))
                task(device, commands);
            device.SubmitCommands(commands);
            device.WaitForIdle();

            var sets = new List<string> { Hex(pipeline.SceneLighting) };
            var used = (int)typeof(SceneRenderPipeline).GetField("PartLightingCount", Hidden).GetValue(pipeline);
            var partSets = (SceneLightingData[])typeof(SceneRenderPipeline).GetField("PartLighting", Hidden).GetValue(pipeline);
            sets.AddRange(partSets.Take(used).Select(Hex));
            var background = pipeline.BackgroundColor;
            yield return new
            {
                Game = (int)game, IsMapEditor = pipeline.CanReduceToMapLights, Settings = settings, Size = new[] { size.Width, size.Height }, Eye = eye,
                Projection = Numbers(projection), View = Numbers(view), Lighting = Write(lighting), Parts = parts.Select(Write),
                Lights = lights.Select(light => new
                {
                    Kind = (int)light.Type, light.Enabled, light.Position, light.Direction, light.Color, light.Intensity, light.Range, light.FadeAcrossRange,
                    light.LinearFade, light.FullStrengthRange, Cone = new[] { light.InnerConeAngleDegrees, light.OuterConeAngleDegrees }
                }),
                Volumes = pipeline.UseIrradianceVolumes ? new { SceneRenderer.IrradianceVolumes.Start, volumes.Count, volumes.AutoExposure } : null,
                MapLights = pipeline.UseMapLights ? new[] { SceneRenderer.MapLights.Start, mapLights } : null, Lightmaps = SceneRenderer.Lightmaps.Start,
                Slice = NavVolumeSlice.Height, SliceFlags = NavVolumeSlice.Flags, EnvMap = pipeline.EnvMapTexture,
                Jitter = pipeline.PostEffects && TaaPass.Wants(pipeline.ActiveMapLighting) ? jitterFrame : (long?)null,
                pipeline.PostEffects, Background = new[] { background.R, background.G, background.B },
                Params = Hex(pipeline.SceneParams), Sets = sets
            };
            SceneRenderer.IrradianceVolumes.AutoExposure = 1;
            pipeline.Dispose();
        }
    }
}
