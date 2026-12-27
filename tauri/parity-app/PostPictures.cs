using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using Microsoft.Extensions.Logging;
using StudioCore.Application;
using StudioCore.Renderer;
using Veldrid;
using Vortice.Vulkan;

namespace Smithbox.Parity;

/// <summary>
/// Runs effects over the whole picture on random ones. It needs a Vulkan device (a software one will do, and is best, as the test has the
/// same).
/// </summary>
public abstract class PostPictures(int width, int height)
{
    protected const BindingFlags Hidden = BindingFlags.Instance | BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public;
    private static readonly string Natives = Path.Join(AppContext.BaseDirectory, "runtimes", "linux-x64", "native");

    protected readonly int Width = width, Height = height;
    protected readonly Random Random = new(1);
    protected GraphicsDevice Device;

    protected static void PrepareProgram()
    {
        // An earlier build of the application (-p:AppBinaries) brings its libraries, but doesn't say where they are
        AssemblyLoadContext.Default.ResolvingUnmanagedDll += (_, name) =>
            NativeLibrary.TryLoad(Path.Join(Natives, $"lib{name}.so"), out var library) ? library : 0;
        CFG.Current = new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        StudioCore.Smithbox.Orchestrator = (ProjectOrchestrator)RuntimeHelpers.GetUninitializedObject(typeof(ProjectOrchestrator));
    }

    protected void PrepareCard()
    {
        SceneRenderer.Initialize(GraphicsDevice.CreateVulkan(new GraphicsDeviceOptions(false) { PreferStandardClipSpaceYDirection = true }));
        Device = SceneRenderer.Device;
        // Shaders are told the format of a window, which none of these asks for
        var framebuffer = RuntimeHelpers.GetUninitializedObject(typeof(Swapchain).GetField("_framebuffer", Hidden).FieldType);
        framebuffer.GetType().GetField("_outputDescription", Hidden).SetValue(framebuffer, FxaaPass.ImageOutputs);
        var swapchain = RuntimeHelpers.GetUninitializedObject(typeof(Swapchain));
        typeof(Swapchain).GetField("_framebuffer", Hidden).SetValue(swapchain, framebuffer);
        typeof(GraphicsDevice).GetField("_mainSwapchain", Hidden).SetValue(Device, swapchain);
    }

    protected static void Change(Dictionary<string, object> changed, string name, object value)
    {
        var member = typeof(ViewportSettings).GetMember("Viewport_" + name).Single();
        if (member is FieldInfo field)
            field.SetValue(RenderSettings.Viewport, value);
        else
            ((PropertyInfo)member).SetValue(RenderSettings.Viewport, value);
        changed["Viewport_" + name] = value;
    }

    protected float Range(float from, float to) => from + (float)Random.NextDouble() * (to - from);

    protected bool Chance(double chance) => Random.NextDouble() < chance;

    protected Vector3 Vector(float from, float to) => new(Range(from, to), Range(from, to), Range(from, to));

    /// <summary>In smooth areas with edges and a few bright places, as a scene has them</summary>
    protected Vector4[] Scene(Func<Vector4> color)
    {
        var pixels = new Vector4[Width * Height];
        Array.Fill(pixels, color());
        for (var i = 0; i < 12; i++)
        {
            var (left, top, slope, own) = (Random.Next(-4, Width), Random.Next(-4, Height), Range(-1.5f, 1.5f), color());
            var (width, height) = (Random.Next(1, 12), Random.Next(1, 9));
            for (var y = Math.Max(top, 0); y < Math.Min(top + height, Height); y++)
            {
                var from = left + (int)((y - top) * slope);
                for (var x = Math.Max(from, 0); x < Math.Min(from + width, Width); x++)
                    pixels[y * Width + x] = own;
            }
        }
        return pixels;
    }

    protected static byte[] Halves(Vector4[] pixels) =>
        MemoryMarshal.AsBytes<Half>(pixels.SelectMany(pixel => new[] { (Half)pixel.X, (Half)pixel.Y, (Half)pixel.Z, (Half)pixel.W }).ToArray()).ToArray();

    protected static byte[] Packed(Vector4[] pixels)
    {
        // The bits of a half without the sign, and fewer of the rest
        static uint Bits(float value, int gone) => (uint)BitConverter.HalfToInt16Bits((Half)Math.Max(value, 0)) >> gone;
        return MemoryMarshal.AsBytes<uint>(pixels.Select(pixel => Bits(pixel.X, 4) | Bits(pixel.Y, 4) << 11 | Bits(pixel.Z, 5) << 22).ToArray()).ToArray();
    }

    protected Texture Upload(VkFormat format, byte[] bytes)
    {
        var usage = VkImageUsageFlags.Sampled | VkImageUsageFlags.TransferDst | VkImageUsageFlags.ColorAttachment;
        var texture = Device.ResourceFactory.CreateTexture(TextureDescription.Texture2D((uint)Width, (uint)Height, 1, 1, format, usage, VkImageCreateFlags.None,
            VkImageTiling.Optimal, VkSampleCountFlags.Count1));
        Device.UpdateTexture(texture, bytes, 0, 0, 0, (uint)Width, (uint)Height, 1, 0, 0);
        return texture;
    }

    protected static void Set(object on, string member, object value) => on.GetType().GetField($"<{member}>k__BackingField", Hidden).SetValue(on, value);

    protected void Submit(Action<CommandList> record)
    {
        var commands = Device.ResourceFactory.CreateCommandList(QueueType.Graphics);
        record(commands);
        Device.SubmitCommands(commands);
        Device.WaitForIdle();
    }

    protected byte[] Read(DeviceBuffer buffer)
    {
        using var staging = Device.ResourceFactory.CreateBuffer(new BufferDescription(buffer.SizeInBytes, VkBufferUsageFlags.TransferDst, VmaMemoryUsage.Auto,
            VmaAllocationCreateFlags.Mapped));
        Submit(commands => commands.CopyBuffer(buffer, 0, staging, 0, buffer.SizeInBytes));
        var bytes = new byte[buffer.SizeInBytes];
        Marshal.Copy(Device.Map(staging, MapMode.Read).Data, bytes, 0, bytes.Length);
        Device.Unmap(staging);
        return bytes;
    }

    protected byte[] Pixels(Texture texture, VkFormat format, int size)
    {
        using var staging = Device.ResourceFactory.CreateTexture(new TextureDescription
        {
            Width = texture.Width, Height = texture.Height, Depth = 1, MipLevels = 1, ArrayLayers = 1, Format = format, Type = VkImageType.Image2D,
            Tiling = VkImageTiling.Linear, SampleCount = VkSampleCountFlags.Count1
        });
        Submit(commands => commands.CopyTexture(texture, staging));
        var bytes = new byte[texture.Width * texture.Height * size];
        var mapped = Device.Map(staging, MapMode.Read);
        for (var y = 0; y < texture.Height; y++)
            Marshal.Copy(mapped.Data + y * (int)mapped.RowPitch, bytes, y * (int)texture.Width * size, (int)texture.Width * size);
        Device.Unmap(staging);
        return bytes;
    }
}
