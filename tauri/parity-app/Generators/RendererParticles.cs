using System.Numerics;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using StudioCore.Application;
using StudioCore.Editors.Viewport;
using StudioCore.Renderer;
using Veldrid;
using Vortice.Vulkan;

namespace Smithbox.Parity.RendererParticlesFixtures;

/// <summary>
/// Random particles of effects over a random scene: billboards of every kind, and small models. cases.jsonl has one case on each line. cases.bin
/// has for each the light of the scene, its depth, three textures, the vertices of the model if it is one, and the picture.
/// </summary>
public sealed class RendererParticles() : PostPictures(32, 20), IFixtureGenerator
{
    public string Crate => "sb-render";

    private const int CaseCount = 105;

    /// <summary>What the cases show, in turn</summary>
    private enum Kind
    {
        Sprites,
        Layers,
        Distortion,
        RadialBlur,
        Segments,
        Flares,
        Models
    }

    private static readonly JsonSerializerOptions Options = new() { IncludeFields = true };

    public void Generate(Fixtures fixtures)
    {
        PrepareProgram();
        PrepareCard();
        StudioCore.Smithbox.Orchestrator.SelectedProject = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = ProjectType.ER } };
        // The application would fill it with its first frame. The table of textures isn't made without it.
        var handles = (List<TexturePool.TextureHandle>)typeof(TexturePool).GetField("_handles", Hidden).GetValue(SceneRenderer.GlobalTexturePool);
        handles[0].FillWithGPUTexture(Upload(VkFormat.R8G8B8A8Unorm, new byte[Width * Height * 4]));
        var bytes = new MemoryStream();
        var cases = Enumerable.Range(0, CaseCount).Select(number => JsonSerializer.Serialize(Case(number, bytes), Options) + "\n").ToArray();
        fixtures.Bytes("particles/cases.jsonl", Encoding.ASCII.GetBytes(string.Concat(cases)));
        fixtures.Bytes("particles/cases.bin", bytes.ToArray());
    }

    private static byte[] Raw<T>(params T[] values) where T : unmanaged => MemoryMarshal.AsBytes<T>(values).ToArray();

    private static float[] Numbers(Matrix4x4 m) => [m.M11, m.M12, m.M13, m.M14, m.M21, m.M22, m.M23, m.M24, m.M31, m.M32, m.M33, m.M34, m.M41, m.M42, m.M43, m.M44];

    private static uint Put(Texture texture)
    {
        var handle = SceneRenderer.GlobalTexturePool.AllocateTextureDescriptor();
        handle.FillWithGPUTexture(texture);
        return handle.TexHandle;
    }

    private Vector4 Color(float most) => new(Vector(0, most), Range(0.3f, 1.2f));

    private Vector4 Layer() => Chance(0.3) ? new Vector4(0, 0, 1, 1) : new Vector4(Range(-1, 1), Range(-1, 1), Range(0.3f, 3), Range(0.3f, 3));

    private static uint Limits(float cut, float fade) => (uint)MathF.Round(cut * 65535f) | (uint)MathF.Round(fade * 65535f) << 16;

    private object Case(int number, Stream bytes)
    {
        var kind = (Kind)(number % 7);
        var pipeline = new SceneRenderPipeline(new RenderScene(), Device, Width, Height, false);
        var target = pipeline.Target;
        target.EnsureSize(Device, (uint)Width, (uint)Height);

        var isOrthographic = number % 5 == 4;
        var projection = isOrthographic
            ? ViewportUtils.CreateOrthographic(Device, true, Range(10, 25), Range(8, 15), 0.1f, 100)
            : ViewportUtils.CreatePerspective(Device, true, Range(0.6f, 1.4f), (float)Width / Height, 0.1f, 1000);
        var eye = Vector(-5, 5);
        var ahead = Vector3.Normalize(Vector(-1, 1) with { Y = Range(-0.9f, 0.9f) });
        var view = Matrix4x4.CreateLookAtLeftHanded(eye, eye + ahead, Vector3.UnitY);

        var light = Halves(Scene(() => new Vector4(Vector(0, 1) * (Chance(0.15) ? Range(1, 5) : 1), Range(0, 1))));
        var distances = Scene(() => new Vector4(Chance(0.3) ? -1 : Range(5, 25)));
        var stored = Raw(distances.Select(distance =>
        {
            var clip = Vector4.Transform(new Vector3(0, 0, distance.X), projection);
            return distance.X <= 0 ? 0 : clip.Z / clip.W;
        }).ToArray());
        bytes.Write(light);
        bytes.Write(stored);
        Set(target, "Color", Upload(SceneTarget.ColorFormat, light));
        Set(target, "Framebuffer", Device.ResourceFactory.CreateFramebuffer(new FramebufferDescription(target.Depth, target.Color, target.Surface, target.Indirect,
            target.Reflection, target.Glow)));
        var textures = new uint[3];
        for (var i = 0; i < 3; i++)
        {
            var texels = Scene(() => new Vector4(Vector(0, 1), Chance(0.5) ? 1 : Range(0, 1)))
                .SelectMany(pixel => new[] { pixel.X, pixel.Y, pixel.Z, pixel.W }).Select(value => (byte)(value * 255)).ToArray();
            bytes.Write(texels);
            textures[i] = Put(Upload(VkFormat.R8G8B8A8Unorm, texels));
        }
        ref var scene = ref pipeline.SceneParams;
        (scene.View, scene.Projection, scene.EyePosition) = (view, projection, new Vector4(eye, 0));
        scene.SceneDepthTexture = Chance(0.9) ? Put(Upload(VkFormat.R32Sfloat, stored)) : 0;
        var sceneColor = Put(Upload(SceneTarget.ColorFormat, light));

        // What a frame of the application begins with, once in each
        var pool = SceneRenderer.GlobalTexturePool;
        typeof(TexturePool).GetField("_lastUpdateFrame", Hidden).SetValue(pool, -1L);
        typeof(TexturePool).GetMethod("UpdateDescriptorTable", Hidden).Invoke(pool, [SceneRenderer.Device]);
        Submit(commands => commands.UpdateBuffer(pipeline.SceneParamBuffer, 0, Raw(pipeline.SceneParams)));

        // Somewhere in front of the camera, mostly in the picture
        Vector3 Place()
        {
            var (right, up) = (Vector3.Normalize(Vector3.Cross(Vector3.UnitY, ahead)), Vector3.UnitY);
            return eye + ahead * Range(3, 20) + right * Range(-3, 3) + up * Range(-2, 2);
        }

        var (material, particles, draws) = kind == Kind.Models ? Models(textures, bytes, Place) : Billboards(kind, textures, sceneColor, Place);
        Submit(commands =>
        {
            commands.SetFramebuffer(target.Framebuffer);
            commands.ClearDepthStencil(0);
            draws(commands, pipeline);
        });
        bytes.Write(Pixels(target.Color, SceneTarget.ColorFormat, 8));
        return new
        {
            Kind = kind.ToString(), View = Numbers(view), Projection = Numbers(projection), Eye = eye, HasDepth = scene.SceneDepthTexture != 0, Material = material,
            Particles = particles
        };
    }

    private (object, object[], Action<CommandList, SceneRenderPipeline>) Billboards(Kind kind, uint[] textures, uint sceneColor, Func<Vector3> place)
    {
        var showsScene = kind is Kind.Distortion or Kind.RadialBlur;
        var blend = showsScene ? 2 : Random.Next(0, 8);
        var orientation = Random.Next(0, 8);
        var (hasTexture, hasSecond, hasThird) = (Chance(0.85), Chance(0.8), Chance(0.8));
        var (columns, frames) = Chance(0.5) ? (Random.Next(1, 5), Random.Next(1, 14)) : (1, 1);
        var (blendsFrames, fades, premultiplies, stretchesLast, isPlain) = (Chance(0.5), Chance(0.5), Chance(0.3), Chance(0.4), kind == Kind.Segments && Chance(0.3));
        var (opacity, how, shape, blurs) = (Random.Next(0, 4), Random.Next(0, 5), Random.Next(0, 3), Random.Next(0, 10));
        var (brightness, fade) = (Range(0.5f, 3), Range(0.2f, 4));
        if (showsScene || kind == Kind.Flares)
            (columns, frames, blendsFrames, premultiplies) = (1, 1, false, false);
        // The application never fades them there, and the test turns the depth over for the source
        if (kind == Kind.Flares)
            fades = false;

        void Flag(ref uint flags, bool isSo, uint flag) => flags |= isSo ? flag : 0;
        uint flags = 0;
        Flag(ref flags, blendsFrames, FxBillboardMaterial.FlagInterpolate);
        Flag(ref flags, fades, FxBillboardMaterial.FlagDepthBlend);
        Flag(ref flags, premultiplies, FxBillboardMaterial.FlagPremultiply);
        Flag(ref flags, stretchesLast, FxBillboardMaterial.FlagRotateBeforeScale);
        Flag(ref flags, isPlain, FxBillboardMaterial.FlagSolid);
        Flag(ref flags, kind == Kind.Layers, FxBillboardMaterial.FlagMultiTexture);
        Flag(ref flags, kind == Kind.Distortion, FxBillboardMaterial.FlagDistortion);
        Flag(ref flags, kind == Kind.RadialBlur, FxBillboardMaterial.FlagRadialBlur);
        Flag(ref flags, kind == Kind.Flares, FxBillboardMaterial.FlagLensFlare);
        var material = new FxBillboardMaterial
        {
            Texture1 = hasTexture ? textures[0] : 0,
            Texture2 = hasSecond && (kind is Kind.Layers or Kind.Distortion) ? textures[1] : 0,
            Texture3 = hasThird && kind == Kind.Layers ? textures[2] : 0,
            LayerCount = kind == Kind.Layers ? 3u : 1,
            Columns = (uint)columns, TotalFrames = (uint)frames, Flags = flags,
            Orientation = kind == Kind.Segments ? 100 : kind == Kind.Flares ? 101 : (uint)orientation,
            BlendMode = (uint)blend, LayerOpacityMode = (uint)opacity, SceneColor = showsScene ? sceneColor : 0,
            ScreenParams = (uint)(how | shape << 4 | blurs << 8), Tuning = new Vector4(brightness, fade, 0, 0)
        };

        var written = new List<object>();
        var data = Enumerable.Range(0, Random.Next(1, 4)).Select(_ =>
        {
            var (cut, stretch, frame) = (Chance(0.6) ? 0 : Range(0, 0.4f), Chance(0.6) ? 0 : Range(0, 0.5f), Range(0, 20));
            var limits = BitConverter.UInt32BitsToSingle(Limits(cut, stretch));
            var (at, size, color) = (place(), new Vector2(Range(2, 9), Range(2, 9)), Color(2));
            if (kind == Kind.Segments)
            {
                var (end, halfA, halfB, colorB, layer) = (place(), Vector(-1.5f, 1.5f), Vector(-1.5f, 1.5f), Color(2), Layer());
                written.Add(new { A = at, B = end, HalfA = halfA, HalfB = halfB, ColorA = color, ColorB = colorB, Layer = layer, Frame = frame, Cut = cut, Fade = stretch });
                return new FxBillboardGpu
                {
                    A0 = new Vector4(at, 0), A1 = new Vector4(1, 1, frame, 0), A2 = color, A3 = new Vector4(0, 0, limits, 0), A4 = layer, A5 = new Vector4(halfA, 0),
                    B0 = new Vector4(halfB, 0), B1 = colorB, B4 = new Vector4(end, 0)
                };
            }
            if (kind == Kind.Flares)
            {
                var (offset, reflection, radius, source) = (Range(-0.3f, 1.2f), Random.Next(0, 3), Chance(0.4) ? 0 : Range(5, 30), Range(0, 3));
                written.Add(new { Source = at, Size = size, Color = color, Offset = offset, Reflection = reflection, Radius = radius, Diameter = source });
                return new FxBillboardGpu
                {
                    A0 = new Vector4(at, 0), A1 = new Vector4(size, 0, 0), A2 = color, A3 = new Vector4(offset, reflection, 0, radius), A4 = new Vector4(0, 0, 1, 1),
                    A5 = new Vector4(0, 0, 1, 1), B0 = new Vector4(source, 0, 0, 0), B1 = Vector4.One, B2 = Vector4.One, B3 = Vector4.One
                };
            }
            var (turn, forward) = (Vector(-3, 3), Chance(0.5) ? 0 : Range(-2, 2));
            var layers = new[] { Layer(), Layer(), Layer() };
            var colors = new[] { Color(1.5f), Color(1.5f), Color(1.5f) };
            if (showsScene)
                (layers[0], layers[2]) = (new Vector4(0, 0, 1, 1), new Vector4(Range(0, 4), Range(0.5f, 1.4f), Range(-3, 3), Range(0, 1)));
            var node = Matrix4x4.CreateFromYawPitchRoll(Range(-3, 3), Range(-1, 1), Range(-1, 1));
            var (right, up) = (new Vector3(node.M11, node.M12, node.M13), new Vector3(node.M21, node.M22, node.M23));
            written.Add(new { Center = at, Size = size, Turn = turn, Color = color, Forward = forward, Layers = layers, Colors = colors, Right = right, Up = up, Frame = frame,
                Cut = cut, Fade = stretch });
            return new FxBillboardGpu
            {
                A0 = new Vector4(at, turn.Z), A1 = new Vector4(size, frame, 0), A2 = color, A3 = new Vector4(turn.X, turn.Y, limits, forward), A4 = layers[0],
                A5 = layers[1], B0 = layers[2], B1 = colors[0], B2 = colors[1], B3 = colors[2], B4 = new Vector4(right, 0), B5 = new Vector4(up, 0)
            };
        }).ToArray();

        var (a, b, c, d) = (new Vector3(-0.5f, -0.5f, 0), new Vector3(0.5f, -0.5f, 0), new Vector3(0.5f, 0.5f, 0), new Vector3(-0.5f, 0.5f, 0));
        // The shader has the colour and the normal of the shape as well, but reads neither
        var vertices = Raw(new[] { a, b, c, a, c, d }.SelectMany(corner => new[] { corner.X, corner.Y, corner.Z, 0, 0, 0, 0 }).ToArray());
        var layout = new VertexLayoutDescription(new VertexElementDescription("position", VkFormat.R32G32B32Sfloat),
            new VertexElementDescription("color", VkFormat.R8G8B8A8Uint), new VertexElementDescription("normal", VkFormat.R32G32B32Sfloat));
        var isFlare = kind == Kind.Flares;
        var facts = new
        {
            Blend = blend, Orientation = orientation, HasTexture = hasTexture, HasSecond = hasSecond, HasThird = hasThird, Columns = columns, Frames = frames,
            BlendsFrames = blendsFrames, Fades = fades, Premultiplies = premultiplies, StretchesLast = stretchesLast, IsPlain = isPlain, Opacity = opacity, How = how,
            Shape = shape, Blurs = blurs, Brightness = brightness, FadeDistance = fade
        };
        return (facts, written.ToArray(), (commands, pipeline) => Draw<FxBillboardRenderableProxy>(commands, pipeline, "FxBillboard", blend,
            isFlare ? DepthStencilStateDescription.Disabled : DepthStencilStateDescription.DepthOnlyGreaterEqualRead, VkCullModeFlags.None, layout, vertices,
            Raw(material), Raw(data), data.Length, []));
    }

    private (object, object[], Action<CommandList, SceneRenderPipeline>) Models(uint[] textures, Stream bytes, Func<Vector3> place)
    {
        var blend = Random.Next(0, 8);
        var (columns, frames) = Chance(0.5) ? (Random.Next(1, 5), Random.Next(1, 14)) : (1, 1);
        var (hasTexture, isLit, isOpaque, culls, has1024) = (Chance(0.85), Chance(0.5), Chance(0.5), Chance(0.5), Chance(0.5));
        var brightness = Range(0.5f, 3);
        var material = new FxModelMaterial
        {
            Albedo = hasTexture ? textures[0] : 0, Columns = (uint)columns, TotalFrames = (uint)frames, Flags = isLit ? FxModelMaterial.FlagLit : 0,
            BlendMode = (uint)blend, Tuning = new Vector4(brightness, 0, 0, 0)
        };
        // Triangles anywhere
        var vertices = new MemoryStream();
        for (var i = 0; i < 24; i++)
        {
            vertices.Write(Raw(Vector(-1, 1)));
            vertices.Write(Raw((short)Random.Next(-4000, 4000), (short)Random.Next(-4000, 4000)));
            vertices.Write(Raw((sbyte)Random.Next(-127, 128), (sbyte)Random.Next(-127, 128), (sbyte)Random.Next(-127, 128), (sbyte)0));
        }
        bytes.Write(vertices.ToArray());
        var written = new List<object>();
        var data = Enumerable.Range(0, Random.Next(1, 4)).Select(_ =>
        {
            var world = Matrix4x4.CreateScale(Vector(1, 4)) * Matrix4x4.CreateFromYawPitchRoll(Range(-3, 3), Range(-1, 1), Range(-3, 3)) *
                Matrix4x4.CreateTranslation(place());
            var (color, offset, frame) = (Color(2), new Vector2(Range(-1, 1), Range(-1, 1)), Range(0, 20));
            written.Add(new { World = Numbers(world), Color = color, Offset = offset, Frame = frame });
            return FxModelGpu.From(world, color, offset, frame, 0);
        }).ToArray();
        var layout = new VertexLayoutDescription(new VertexElementDescription("position", VkFormat.R32G32B32Sfloat),
            new VertexElementDescription("uv", VkFormat.R16G16Sint), new VertexElementDescription("normal", VkFormat.R8G8B8A8Sint));
        var facts = new
        {
            Blend = blend, HasTexture = hasTexture, Columns = columns, Frames = frames, IsLit = isLit, IsOpaque = isOpaque, Culls = culls, Has1024 = has1024,
            Brightness = brightness
        };
        // As FxModelRenderableProxy.Solid
        var isSolid = blend is 2 or 6 && isOpaque;
        return (facts, written.ToArray(), (commands, pipeline) => Draw<FxModelRenderableProxy>(commands, pipeline, "FxModel", blend,
            isSolid ? DepthStencilStateDescription.DepthOnlyGreaterEqual : DepthStencilStateDescription.DepthOnlyGreaterEqualRead,
            culls ? VkCullModeFlags.Back : VkCullModeFlags.None, layout, vertices.ToArray(), Raw(material), Raw(data), data.Length, [new SpecializationConstant(51, has1024)]));
    }

    private ResourceLayout SceneLayout()
    {
        var cache = typeof(SceneRenderer).Assembly.GetType("StudioCore.Renderer.StaticResourceCache");
        var description = cache.GetMember("SceneParamLayoutDescription", Hidden).Single();
        return (ResourceLayout)cache.GetMethod("GetResourceLayout", Hidden).Invoke(null,
            [Device.ResourceFactory, description is FieldInfo field ? field.GetValue(null) : ((PropertyInfo)description).GetValue(null)]);
    }

    /// <summary>As the proxy does it, but from buffers of its own</summary>
    private void Draw<TProxy>(CommandList commands, SceneRenderPipeline pipeline, string shader, int blend, DepthStencilStateDescription depth, VkCullModeFlags cull,
        VertexLayoutDescription layout, byte[] vertices, byte[] material, byte[] particles, int count, SpecializationConstant[] own)
    {
        var factory = Device.ResourceFactory;
        DeviceBuffer Buffer(byte[] content, VkBufferUsageFlags usage)
        {
            var buffer = factory.CreateBuffer(new BufferDescription((uint)content.Length, usage | VkBufferUsageFlags.TransferDst, VmaMemoryUsage.Auto, 0));
            Device.UpdateBuffer(buffer, 0, content);
            return buffer;
        }
        var storage = factory.CreateResourceLayout(new ResourceLayoutDescription(
            new ResourceLayoutElementDescription("a", VkDescriptorType.StorageBuffer, VkShaderStageFlags.Vertex | VkShaderStageFlags.Fragment)));
        ResourceLayout[] layouts =
        [
            SceneLayout(), storage, SceneRenderer.GlobalTexturePool.GetLayout(),
            SceneRenderer.GlobalCubeTexturePool.GetLayout(), storage, SamplerSet.SamplersLayout
        ];
        var stages = new[] { VkShaderStageFlags.Vertex, VkShaderStageFlags.Fragment }
            .Select(stage => factory.CreateShader(new ShaderDescription(stage, ShaderHelper.LoadBytecode(shader, stage), "main"))).ToArray();
        var constants = own.Append(new SpecializationConstant(SceneTarget.LinearOutputConstant, true)).ToArray();
        var attachment = (BlendAttachmentDescription)typeof(TProxy).GetMethod("BlendFor", Hidden).Invoke(null, [blend]);
        commands.SetPipeline(factory.CreateGraphicsPipeline(new GraphicsPipelineDescription(
            SceneTarget.WithSurface(new BlendStateDescription(RgbaFloat.Black, attachment)), depth,
            new RasterizerStateDescription(cull, VkPolygonMode.Fill, VkFrontFace.CounterClockwise, true, false), VkPrimitiveTopology.TriangleList,
            new ShaderSetDescription([layout], stages, constants), layouts, SceneTarget.Outputs)));
        commands.SetVertexBuffer(0, Buffer(vertices, VkBufferUsageFlags.VertexBuffer));
        commands.SetGraphicsResourceSet(0, pipeline.SceneParamResourceSet);
        commands.SetGraphicsResourceSet(1, factory.CreateResourceSet(new ResourceSetDescription(storage, Buffer(particles, VkBufferUsageFlags.StorageBuffer))));
        SceneRenderer.GlobalTexturePool.BindTexturePool(commands, 2);
        commands.SetGraphicsResourceSet(4, factory.CreateResourceSet(new ResourceSetDescription(storage, Buffer(material, VkBufferUsageFlags.StorageBuffer))));
        commands.SetGraphicsResourceSet(5, SamplerSet.SamplersSet);
        commands.Draw((uint)vertices.Length / layout.Stride, (uint)count, 0, 0);
    }

}
