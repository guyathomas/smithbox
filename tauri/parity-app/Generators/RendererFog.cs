using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using StudioCore.Application;
using StudioCore.Editors.Viewport;
using StudioCore.Renderer;
using Veldrid;
using Vortice.Vulkan;

namespace Smithbox.Parity.RendererFogFixtures;

/// <summary>
/// What the volumetric fog, the distance fog and the boxes of fog make of a random scene. cases.jsonl has one case on each line. cases.bin has
/// for each the light of the scene, its depth, the map of the shadows, the two maps of the boxes, and what was made of them.
/// </summary>
public sealed class RendererFog() : PostPictures(32, 20), IFixtureGenerator
{
    public string Crate => "sb-render";

    private const int CaseCount = 40;
    private const uint MapSize = 32;

    private static readonly JsonSerializerOptions Options = new() { IncludeFields = true };

    public void Generate(Fixtures fixtures)
    {
        PrepareProgram();
        PrepareCard();
        // The application would fill it with its first frame. The table of textures isn't made without it.
        var handles = (List<TexturePool.TextureHandle>)typeof(TexturePool).GetField("_handles", Hidden).GetValue(SceneRenderer.GlobalTexturePool);
        handles[0].FillWithGPUTexture(Upload(VkFormat.R8G8B8A8Unorm, new byte[Width * Height * 4]));
        using var bytes = new MemoryStream();
        using var placed = new MemoryStream();
        var cases = Enumerable.Range(0, CaseCount).Select(number => JsonSerializer.Serialize(Case(number, bytes, placed), Options) + "\n").ToArray();
        var json = Encoding.ASCII.GetBytes(string.Concat(cases));
        // The shader uses a sine hash for noise and jitter. Different implementations of sin
        // in software drivers change the noise. Keep a complete run of these pictures together.
        if (Environment.GetEnvironmentVariable("SMITHBOX_FOG_BOXES") == "mesa25")
        {
            var directory = Path.Join(fixtures.Directory, "fog");
            if (!json.AsSpan().SequenceEqual(File.ReadAllBytes(Path.Join(directory, "cases.jsonl"))))
                throw new InvalidDataException("Fog settings differ from the reference cases.");
            var original = File.ReadAllBytes(Path.Join(directory, "cases.bin"));
            var record = original.Length / CaseCount;
            var inputs = record - checked((int)(Width * Height * 8));
            var current = bytes.ToArray();
            if (current.Length != original.Length)
                throw new InvalidDataException("Unexpected fog fixture size.");
            for (int i = 0; i < CaseCount; ++i)
                if (!current.AsSpan(i * record, inputs).SequenceEqual(original.AsSpan(i * record, inputs)))
                    throw new InvalidDataException($"Fog inputs differ in case {i + 1}.");
            fixtures.Bytes("fog/boxes-mesa25.bin", placed.ToArray());
            return;
        }
        fixtures.Bytes("fog/cases.jsonl", json);
        fixtures.Bytes("fog/cases.bin", bytes.ToArray());
    }

    private static byte[] Raw<T>(params T[] values) where T : unmanaged => MemoryMarshal.AsBytes<T>(values).ToArray();

    private static float[] Numbers(Matrix4x4 m) => [m.M11, m.M12, m.M13, m.M14, m.M21, m.M22, m.M23, m.M24, m.M31, m.M32, m.M33, m.M34, m.M41, m.M42, m.M43, m.M44];

    /// <summary>The first cases have one kind of fog each</summary>
    private Dictionary<string, object> Settings(int number)
    {
        var changed = new Dictionary<string, object>();
        void Set(string name, object value) => Change(changed, name, value);
        Set("Post_Volumetric_Fog", number < 24 ? number % 3 == 0 : Chance(0.7));
        Set("Post_Distance_Fog", number < 24 ? number % 3 == 1 : Chance(0.4));
        Set("Post_Effects", number < 24 || Chance(0.9));
        Set("Post_Fog_Shadows", Chance(0.8));
        Set("Post_Fog_Local_Lights", Chance(0.8));
        Set("Post_Fog_Density_Scale", Range(0.5f, 2));
        Set("Map_Lighting", true);
        Set("Render_Mode", 1);
        Set("Map_Lighting_Exposure_Scale", Range(0.5f, 2));
        return changed;
    }

    private Vector4 Color(float most) => new(Vector(0, 1), Range(0, most));

    private GparamLighting Lighting()
    {
        var lighting = new GparamLighting { Exposure = Range(0.5f, 3) };
        lighting.Sun.Angle = new Vector2(Range(-1.2f, 0.1f), Range(-3, 3));
        var fog = lighting.PostEffects.VolumetricFog;
        (fog.Enabled, fog.GameScale) = (Chance(0.95), Range(0.5f, 3));
        (fog.VolumeWidth, fog.VolumeDepth, fog.SampleCount) = (Random.Next(4, 40), Random.Next(2, 40), Random.Next(0, 10));
        (fog.NearDepth, fog.FarDepth, fog.FogEndDepth) = (Range(0, 2), Range(10, 80), Range(0, 200));
        fog.EnableAnalyticalFog = Chance(0.6);
        (fog.FixedDensity, fog.HeightFogDensityScale) = (Range(-0.01f, 0.03f), Range(0, 0.08f));
        (fog.HeightFogDistribution, fog.HeightFogOffset) = (Range(0, 1), Range(-5, 5));
        (fog.ScatteringG, fog.LocalLightScale, fog.LocalLightDistScale) = (Range(-1, 1), Range(0, 2), Range(0.2f, 1.5f));
        fog.AbsorptionScale = Vector(-0.2f, 1);
        (fog.SkyColor, fog.SkyHeightAtten, fog.SkyStartDistance) = (Color(1), Range(-0.1f, 0.3f), Range(0, 8));
        (fog.DirectColor, fog.OppositeColor, fog.DirHeightAtten, fog.DirStartDistance) = (Color(4), Color(1), Range(-0.1f, 0.3f), Range(0, 8));
        var plain = lighting.PostEffects.DistanceFog;
        (plain.Enabled, plain.Begin, plain.MaxDensity) = (Chance(0.95), Range(-5, 20), Range(-0.05f, 1.2f));
        (plain.End, plain.Color, plain.Exponential, plain.Density) = (plain.Begin + Range(-2, 100), Color(2), Chance(0.4), Range(0, 0.1f));
        return lighting;
    }

    private SceneLight Lamp(Vector3 around) => new()
    {
        Type = (SceneLightType)(Chance(0.05) ? 0 : Random.Next(1, 3)), Position = around + Vector(-15, 15), Direction = Vector(-1, 1), Color = Vector(0, 1),
        Intensity = Range(0, 8), Range = Chance(0.1) ? 0 : Range(2, 25), FadeAcrossRange = Chance(0.7), InnerConeAngleDegrees = Range(5, 40),
        OuterConeAngleDegrees = Range(20, 85), HorizontalAxis = Vector(-1, 1), HorizontalOuterConeAngleDegrees = Chance(0.5) ? 0 : Range(20, 80)
    };

    private FogVolumeSettings Fog()
    {
        var angle = new Vector2(Range(-1.5f, 1.5f), Range(-3, 3));
        return new FogVolumeSettings
        {
            NearFadeMinDistance = Range(0, 3), NearFadeMaxDistance = Range(0, 8), FarFadeMinDistance = Range(5, 30), FarFadeMaxDistance = Range(5, 80),
            EdgeFadeDistance = Range(0, 2), EdgeFadeExponent = Range(0, 3), HeightFallOff = Range(-0.5f, 2), FadeDistanceForHeightMap = Chance(0.3) ? 0 : Range(0, 3),
            MaxInjectingDepth = Chance(0.7) ? 0 : Range(5, 50), MaxSampleCount = (uint)Random.Next(0, 80), SteppingDistance = Chance(0.2) ? 0 : Range(0.01f, 0.3f),
            SuspendedTransmittance = Chance(0.3) ? 0 : Range(0, 0.1f), DirectionalLightAngle = angle, LightOverwrite = Chance(0.5),
            DirectionalLightColor = Color(3), DirectionalLightOppositeColor = Color(1), AmbientColor = Color(1), OctaveNumPerlinNoise = (uint)Random.Next(0, 8),
            ColorMapTextureIntensity = Range(0, 1.2f), ColorMapTextureUVTiling = new Vector2(Range(0.5f, 3), Range(0.5f, 3)), DensityIntensity = Range(0.02f, 0.4f),
            PerlinNoiseFrequency = Range(0.05f, 0.6f), PerlinNoiseLacunarity = Range(1.5f, 4), PerlinNoiseGain = Range(0.3f, 0.7f), PerlinNoiseOffset = Range(-0.3f, 0.5f),
            ScrollSpeed = Vector(-1, 1), ScrollDetailScale = Range(0, 1)
        };
    }

    private static object Write(GparamLighting lighting)
    {
        var effects = lighting.PostEffects;
        return new { lighting.Exposure, Sun = lighting.Sun.Angle, effects.VolumetricFog, effects.DistanceFog };
    }

    private static void Refill()
    {
        // What a frame of the application begins with, once in each
        var pool = SceneRenderer.GlobalTexturePool;
        typeof(TexturePool).GetField("_lastUpdateFrame", Hidden).SetValue(pool, -1L);
        typeof(TexturePool).GetMethod("UpdateDescriptorTable", Hidden).Invoke(pool, [SceneRenderer.Device]);
    }

    private static uint Put(Texture texture)
    {
        var handle = SceneRenderer.GlobalTexturePool.AllocateTextureDescriptor();
        handle.FillWithGPUTexture(texture);
        return handle.TexHandle;
    }

    private object Case(int number, Stream bytes, Stream placed)
    {
        var settings = Settings(number);
        var game = new[] { ProjectType.ER, ProjectType.SDT, ProjectType.DES, ProjectType.NR }[Random.Next(4)];
        StudioCore.Smithbox.Orchestrator.SelectedProject = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } };
        var lighting = Lighting();
        var pipeline = new SceneRenderPipeline(new RenderScene(), Device, Width, Height, false) { UseMapLighting = true, MapLightingSource = () => lighting };
        var target = pipeline.Target;
        target.EnsureSize(Device, (uint)Width, (uint)Height);

        var isOrthographic = number % 13 == 12;
        var projection = isOrthographic
            ? ViewportUtils.CreateOrthographic(Device, true, Range(10, 60), Range(8, 40), 0.1f, 300)
            : ViewportUtils.CreatePerspective(Device, true, Range(0.6f, 1.4f), (float)Width / Height, 0.1f, 1000);
        var drawn = projection;
        var eye = Vector(-5, 5);
        var ahead = Vector(-1, 1) with { Y = Range(-0.5f, 0.4f) };
        var view = Matrix4x4.CreateLookAtLeftHanded(eye, eye + ahead, Vector3.UnitY);

        var colors = Scene(() => new Vector4(Vector(0, 1) * (Chance(0.15) ? Range(1, 10) : 1), 1));
        var distances = Scene(() => new Vector4(Chance(0.2) ? -1 : Chance(0.4) ? Range(20, 150) : Range(1, 20)));
        var depth = distances.Select((distance, i) =>
        {
            var clip = Vector4.Transform(new Vector3(0, 0, distance.X * (1 + i % Width * 0.01f)), projection);
            return distance.X <= 0 ? 0 : clip.Z / clip.W;
        }).ToArray();
        var (light, stored) = (Halves(colors), Raw(depth));
        bytes.Write(light);
        bytes.Write(stored);
        Set(target, "Color", Upload(SceneTarget.ColorFormat, light));
        Set(target, "Framebuffer", Device.ResourceFactory.CreateFramebuffer(new FramebufferDescription(target.Depth, target.Color, target.Surface, target.Indirect,
            target.Reflection, target.Glow)));

        var sun = GparamLighting.AngleToDirection(lighting.Sun.Angle);
        ref var scene = ref pipeline.SceneParams;
        (scene.View, scene.Projection, scene.EyePosition) = (view, drawn, new Vector4(eye, 0));
        scene.SceneDepthTexture = Put(Upload(VkFormat.R32Sfloat, stored));
        scene.MaterialTime = Range(0, 20);
        scene.SceneBrightness = Range(0.5f, 1.5f);

        // Shadows from anywhere, each part larger than the one before
        var shadows = Enumerable.Range(0, (int)(MapSize * MapSize)).Select(_ => Range(0.2f, 0.8f)).ToArray();
        bytes.Write(Raw(shadows));
        var map = Device.ResourceFactory.CreateTexture(TextureDescription.Texture2D(MapSize, MapSize, 1, 1, VkFormat.R32Sfloat,
            VkImageUsageFlags.Sampled | VkImageUsageFlags.TransferDst, VkImageCreateFlags.None, VkImageTiling.Optimal, VkSampleCountFlags.Count1));
        Device.UpdateTexture(map, Raw(shadows), 0, 0, 0, MapSize, MapSize, 1, 0, 0);
        var cascades = (ShadowCascades)RuntimeHelpers.GetUninitializedObject(typeof(ShadowCascades));
        typeof(ShadowCascades).GetField("Map", Hidden).SetValue(cascades, map);
        var count = Random.Next(0, 5);
        Set(cascades, "ActiveCount", count);
        Set(pipeline, "Shadows", cascades);
        var matrices = new[] { 15f, 40, 90, 200 }.Select(size =>
            Matrix4x4.CreateLookAtLeftHanded(eye - sun * size, eye, Vector3.UnitX) * ViewportUtils.CreateOrthographic(Device, true, size, size, 0.1f, size * 2)).ToArray();
        (scene.ShadowMatrix0, scene.ShadowMatrix1, scene.ShadowMatrix2, scene.ShadowMatrix3) = (matrices[0], matrices[1], matrices[2], matrices[3]);
        (scene.ShadowSplits, scene.ShadowTexelSizes) = (new Vector4(6, 18, 40, 90), new Vector4(1, 2.5f, 5.5f, 12));
        scene.ShadowDepthScales = new Vector4(0.03f, 0.012f, 0.006f, 0.0025f);
        (scene.ShadowTexture, scene.ShadowCascadeCount) = (count > 0 ? 1u : 0, (uint)count);
        (scene.ShadowFadeStart, scene.ShadowFadeEnd, scene.ShadowStrength, scene.ShadowMapSize) = (Range(20, 60), Range(60, 100), Range(0.5f, 1), MapSize);
        var written = new
        {
            Matrices = matrices.Select(Numbers), Splits = scene.ShadowSplits, TexelSizes = scene.ShadowTexelSizes, DepthScales = scene.ShadowDepthScales, Count = count,
            FadeStart = scene.ShadowFadeStart, FadeEnd = scene.ShadowFadeEnd, Strength = scene.ShadowStrength
        };

        var toGpu = typeof(SceneLight).GetMethod("ToMapGpu", Hidden);
        var lamps = Enumerable.Range(0, Random.Next(0, 9)).Select(_ => (MapLightData)toGpu.Invoke(Lamp(eye + Vector3.Normalize(ahead) * 15), null)).ToArray();
        var room = SceneRenderer.MaterialBufferAllocator.Allocate((uint)Marshal.SizeOf<MapLightData>() * 8, Marshal.SizeOf<MapLightData>());
        (scene.MapLightStart, scene.MapLightCount) = (room.AllocationStart / (uint)Marshal.SizeOf<MapLightData>(), (uint)lamps.Length);

        // Boxes over most of the view, sometimes around the camera
        var heights = Scene(() => new Vector4(Range(0, 1)));
        var tones = Scene(() => new Vector4(Vector(0, 1), 1));
        byte[] Texels(Vector4[] pixels) => pixels.SelectMany(pixel => new[] { pixel.X, pixel.Y, pixel.Z, pixel.W }).Select(value => (byte)(value * 255)).ToArray();
        var (heightMap, colorMap) = (Texels(heights), Texels(tones));
        bytes.Write(heightMap);
        bytes.Write(colorMap);
        var maps = new[] { Put(Upload(VkFormat.R8G8B8A8Unorm, heightMap)), Put(Upload(VkFormat.R8G8B8A8Unorm, colorMap)) };
        var boxes = new List<(Matrix4x4 World, FogVolumeSettings Fog, bool Height, bool Color)>();
        for (var i = number < 24 ? number % 3 == 2 ? 1 : 0 : Random.Next(0, 3); i > 0; i--)
        {
            var world = Matrix4x4.CreateScale(Vector(5, 40)) * Matrix4x4.CreateFromYawPitchRoll(Range(-3, 3), Range(-0.3f, 0.3f), 0) *
                Matrix4x4.CreateTranslation(eye + Vector3.Normalize(ahead) * Range(0, 40));
            boxes.Add((world, Fog(), Chance(0.4), Chance(0.4)));
        }
        Refill();

        pipeline.Fog.Prepare(view, drawn, isOrthographic ? null : lighting, sun);
        pipeline.DistanceFog.Prepare(isOrthographic ? null : lighting);
        Submit(commands =>
        {
            commands.UpdateBuffer(pipeline.SceneParamBuffer, 0, Raw(pipeline.SceneParams));
            commands.UpdateBuffer(pipeline.SceneLightingBuffer, 0, Raw(new Vector4(sun, 0)));
            if (lamps.Length > 0)
                room.FillBuffer(commands, lamps);
        });
        Submit(commands =>
        {
            pipeline.Fog.Build(Device, commands, pipeline);
            commands.SetFramebuffer(target.Framebuffer);
            commands.ClearDepthStencil(0);
            pipeline.DistanceFog.Apply(Device, commands, pipeline);
            pipeline.Fog.Draw(commands, pipeline);
            foreach (var box in boxes)
                Draw(commands, pipeline, box.World, box.Fog, box.Height ? maps[0] : 0, box.Color ? maps[1] : 0);
        });
        var picture = Pixels(target.Color, SceneTarget.ColorFormat, 8);
        bytes.Write(picture);
        if (boxes.Count > 0)
            placed.Write(picture);
        var made = new
        {
            Game = (int)game, Settings = settings, Lighting = Write(lighting), View = Numbers(view), Projection = Numbers(projection), Eye = eye,
            Shadows = written, Lamps = Convert.ToHexString(Raw(lamps)), scene.MaterialTime, scene.SceneBrightness,
            Boxes = boxes.Select(box => new { World = Numbers(box.World), box.Fog, box.Height, box.Color }),
            Ran = new[] { pipeline.Fog.Drawn, pipeline.DistanceFog.Drawn }
        };
        return made;
    }

    private ResourceLayout SceneLayout()
    {
        var cache = typeof(SceneRenderer).Assembly.GetType("StudioCore.Renderer.StaticResourceCache");
        var description = cache.GetMember("SceneParamLayoutDescription", Hidden).Single();
        return (ResourceLayout)cache.GetMethod("GetResourceLayout", Hidden).Invoke(null,
            [Device.ResourceFactory, description is FieldInfo field ? field.GetValue(null) : ((PropertyInfo)description).GetValue(null)]);
    }

    /// <summary>As FogVolumeRenderableProxy does it, but from buffers of its own</summary>
    private void Draw(CommandList commands, SceneRenderPipeline pipeline, Matrix4x4 world, FogVolumeSettings fog, uint heightMap, uint colorMap)
    {
        var proxy = (FogVolumeRenderableProxy)RuntimeHelpers.GetUninitializedObject(typeof(FogVolumeRenderableProxy));
        void Fill(string name, object value) => typeof(FogVolumeRenderableProxy).GetField(name, Hidden).SetValue(proxy, value);
        Fill("_world", world);
        Fill("_settings", fog);
        var textures = typeof(FogVolumeRenderableProxy).GetField("_textures", Hidden);
        textures.SetValue(proxy, Array.CreateInstance(textures.FieldType.GetElementType(), 2));
        var material = (FogVolumeMaterial)typeof(FogVolumeRenderableProxy).GetMethod("BuildMaterial", Hidden).Invoke(proxy, null);
        (material.HeightMapTexture, material.ColorMapTexture) = (heightMap, colorMap);

        // Two triangles for each side
        var corners = new List<Vector3>();
        for (var side = 0; side < 6; side++)
        {
            var (axis, sign) = (side / 2, side % 2 - 0.5f);
            Vector3 At(float a, float b) => axis == 0 ? new(sign, a, b) : axis == 1 ? new(b, sign, a) : new(a, b, sign);
            corners.AddRange([At(-0.5f, -0.5f), At(0.5f, -0.5f), At(0.5f, 0.5f), At(-0.5f, -0.5f), At(0.5f, 0.5f), At(-0.5f, 0.5f)]);
        }
        var factory = Device.ResourceFactory;
        DeviceBuffer Buffer(byte[] content, VkBufferUsageFlags usage)
        {
            var buffer = factory.CreateBuffer(new BufferDescription((uint)content.Length, usage | VkBufferUsageFlags.TransferDst, VmaMemoryUsage.Auto, 0));
            Device.UpdateBuffer(buffer, 0, content);
            return buffer;
        }
        var layout = new VertexLayoutDescription(new VertexElementDescription("position", VkFormat.R32G32B32Sfloat));
        var storage = factory.CreateResourceLayout(new ResourceLayoutDescription(
            new ResourceLayoutElementDescription("a", VkDescriptorType.StorageBuffer, VkShaderStageFlags.Vertex | VkShaderStageFlags.Fragment)));
        ResourceLayout[] layouts =
        [
            SceneLayout(), storage, SceneRenderer.GlobalTexturePool.GetLayout(),
            SceneRenderer.GlobalCubeTexturePool.GetLayout(), storage, SamplerSet.SamplersLayout
        ];
        var stages = new[] { VkShaderStageFlags.Vertex, VkShaderStageFlags.Fragment }
            .Select(stage => factory.CreateShader(new ShaderDescription(stage, ShaderHelper.LoadBytecode("FogVolume", stage), "main"))).ToArray();
        var constants = ShaderHelper.GetSpecializations(Device).Append(new SpecializationConstant(SceneTarget.LinearOutputConstant, true)).ToArray();
        commands.SetPipeline(factory.CreateGraphicsPipeline(new GraphicsPipelineDescription(SceneTarget.WithSurface(BlendStateDescription.SingleAlphaBlend),
            DepthStencilStateDescription.Disabled, new RasterizerStateDescription(VkCullModeFlags.None, VkPolygonMode.Fill, VkFrontFace.CounterClockwise, false, false),
            VkPrimitiveTopology.TriangleList, new ShaderSetDescription([layout], stages, constants), layouts, SceneTarget.Outputs)));
        commands.SetVertexBuffer(0, Buffer(Raw(corners.ToArray()), VkBufferUsageFlags.VertexBuffer));
        commands.SetGraphicsResourceSet(0, pipeline.SceneParamResourceSet);
        commands.SetGraphicsResourceSet(1, factory.CreateResourceSet(new ResourceSetDescription(storage,
            Buffer(Raw(new InstanceData { WorldMatrix = world }), VkBufferUsageFlags.StorageBuffer))));
        SceneRenderer.GlobalTexturePool.BindTexturePool(commands, 2);
        commands.SetGraphicsResourceSet(4, factory.CreateResourceSet(new ResourceSetDescription(storage, Buffer(Raw(material), VkBufferUsageFlags.StorageBuffer))));
        commands.SetGraphicsResourceSet(5, SamplerSet.SamplersSet);
        commands.Draw((uint)corners.Count);
    }
}
