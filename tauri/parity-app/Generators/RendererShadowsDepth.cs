using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using StudioCore.Renderer;
using Veldrid;
using Veldrid.Utilities;

namespace Smithbox.Parity.RendererShadowsDepthFixtures;

/// <summary>
/// From where the maps of the depth are drawn: the parts of the sun's shadow, what the rain reaches and what is ahead of groups that are
/// snapped. Only what is worked out on the processor, so no graphics card is needed.
/// </summary>
public sealed class RendererShadowsDepth : IFixtureGenerator
{
    public string Crate => "sb-render";

    private const BindingFlags Hidden = BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.Instance;

    private readonly Random _random = new(1);
    private GraphicsDevice _device;

    public void Generate(Fixtures fixtures)
    {
        _device = Empty<GraphicsDevice>();
        // What Smithbox asks Vulkan for
        Set(_device, "_standardClipYDirection", true);
        Lines(fixtures, "shadows", Enumerable.Range(0, 120).Select(_ => Shadows()));
        Lines(fixtures, "rain", Enumerable.Range(0, 20).Select(_ => Rain()));
        Lines(fixtures, "snap", Enumerable.Range(0, 80).Select(_ => Snap()));
    }

    private object Shadows()
    {
        var viewport = RenderSettings.Viewport;
        viewport.Viewport_Shadow_Resolution = Pick(1024, 2048, 4096);
        viewport.Viewport_Shadow_Bias_Scale = Range(0, 2);
        var settings = new GparamShadow
        {
            Near = Range(0, 2), CascadeSplits = new Vector3(Range(-1, 40), Range(30, 200), Range(150, 1200)), FarFadeStart = Range(1, 3000),
            FarFadeDistance = Range(-5, 50), CascadeFadeRangeScale = Range(-0.1f, 0.7f), DepthBias = _random.Next(6), SlopeScaledDepthBias = Range(0, 5),
            CascadeCount = _random.Next(0, 6), AlignTexel = Chance(0.7)
        };
        var perspective = Chance(0.7);
        // As the viewport's: with perspective the depth goes to w
        var projection = perspective
            ? new Matrix4x4(Range(0.4f, 3), 0, 0, 0, 0, Range(0.4f, 3), 0, 0, 0, 0, 0, 1, 0, 0, 0.1f, 0)
            : new Matrix4x4(Range(0.001f, 1), 0, 0, 0, 0, Range(0.001f, 1), 0, 0, 0, 0, 0.001f, 0, 0, 0, 0.5f, 1);
        var rotation = Matrix4x4.CreateFromYawPitchRoll(Range(-3, 3), Range(-1.5f, 1.5f), 0);
        var view = Matrix4x4.CreateTranslation(Vector(-500, 500)) * rotation;
        var direction = Chance(0.1) ? Vector3.Zero : Chance(0.2) ? new Vector3(0, -Range(0.5f, 2), 0.001f) : Vector(-1, 1);
        float? focus = perspective ? null : Range(1, 400);

        var shadows = Empty<ShadowCascades>();
        Set(shadows, "Device", _device);
        Set(shadows, "Views", new Matrix4x4[4]);
        Set(shadows, "Projections", new Matrix4x4[4]);
        Set(shadows, "Frustums", new BoundingFrustum[4]);
        shadows.Update(true, view, projection, direction, settings, focus);
        var parameters = shadows.Parameters;
        return new
        {
            Resolution = viewport.Viewport_Shadow_Resolution, BiasScale = viewport.Viewport_Shadow_Bias_Scale, settings.Near, Splits = Numbers(settings.CascadeSplits),
            settings.FarFadeStart, settings.FarFadeDistance, FadeRange = settings.CascadeFadeRangeScale, settings.DepthBias,
            SlopeBias = settings.SlopeScaledDepthBias, settings.CascadeCount, settings.AlignTexel, View = Numbers(view), Projection = Numbers(projection),
            Direction = Numbers(direction), Focus = focus,
            Expected = shadows.ActiveCount == 0 ? null : new
            {
                Count = shadows.ActiveCount, shadows.MapSize,
                Matrices = new[] { parameters.Matrix0, parameters.Matrix1, parameters.Matrix2, parameters.Matrix3 }.Take(shadows.ActiveCount).Select(Numbers),
                Splits = Numbers(parameters.Splits), TexelSizes = Numbers(parameters.TexelSizes), DepthScales = Numbers(parameters.DepthScales),
                Rest = new[] { parameters.FadeStart, parameters.FadeEnd, parameters.DepthBias, parameters.SlopeBias, parameters.CascadeFade }
            }
        };
    }

    private object Rain()
    {
        var eye = Vector(-5000, 5000);
        var rain = Empty<RainOcclusion>();
        Set(rain, "Device", _device);
        typeof(RainOcclusion).GetMethod("StartRedraw", Hidden).Invoke(rain, [eye]);
        return new { Eye = Numbers(eye), Center = Numbers((Vector3)Get(rain, "PendingCenter")), Lookup = Numbers((Matrix4x4)Get(rain, "PendingLookup")) };
    }

    private object Snap()
    {
        var pass = Empty<SnapDepthPass>();
        Set(pass, "Device", _device);
        var type = typeof(SnapDepthPass).GetNestedType("GpuGroup", Hidden);
        Set(pass, "Groups", Array.CreateInstance(type, SnapDepthPass.MaxGroups));
        var middle = Vector(-1000, 1000);
        var groups = Enumerable.Range(0, Chance(0.05) ? 0 : _random.Next(1, 6)).Select(_ =>
        {
            var center = middle + Vector(-20, 20);
            var half = Chance(0.2) ? Vector3.Zero : Vector(0, 5);
            return new BoundingBox(center - half, center + half);
        }).ToList();
        var direction = Chance(0.05) ? Vector3.Zero : Chance(0.5) ? -Vector3.UnitY : Vector(-1, 1);
        var request = new SnapDepthRequest { Direction = direction, MaxDistance = Range(1, 200), Groups = groups };
        var hasStarted = (bool)typeof(SnapDepthPass).GetMethod("Start", Hidden).Invoke(pass, [request]);
        var records = ((Array)Get(pass, "Groups")).Cast<object>().Take(groups.Count);
        return new
        {
            Direction = Numbers(direction), request.MaxDistance, Groups = groups.Select(box => new[] { Numbers(box.Min), Numbers(box.Max) }),
            Expected = !hasStarted ? null : new
            {
                Matrix = Numbers((Matrix4x4)Get(pass, "View") * (Matrix4x4)Get(pass, "Projection")), Near = (float)Get(pass, "NearPlane"),
                Range = (float)Get(pass, "Range"), Texels = records.Select(record => new[] { "X0", "Y0", "X1", "Y1" }.Select(name => (int)type.GetField(name).GetValue(record))),
                Limits = records.Select(record => ((Vector4)type.GetField("Limit").GetValue(record)).X)
            }
        };
    }

    private static T Empty<T>()
    {
        var made = RuntimeHelpers.GetUninitializedObject(typeof(T));
        GC.SuppressFinalize(made);
        return (T)made;
    }

    private static FieldInfo Field(object of, string name) => of.GetType().GetField(name, Hidden) ?? throw new MissingMemberException(name);
    private static void Set(object on, string name, object value) => Field(on, name).SetValue(on, value);
    private static object Get(object of, string name) => Field(of, name).GetValue(of);

    private static void Lines(Fixtures fixtures, string name, IEnumerable<object> lines)
    {
        var text = string.Concat(lines.Select(line => JsonSerializer.Serialize(line) + "\n"));
        fixtures.Bytes($"shadows_depth/{name}.jsonl", Encoding.ASCII.GetBytes(text));
    }

    private static float[] Numbers<T>(T value) where T : unmanaged => MemoryMarshal.Cast<T, float>(new ReadOnlySpan<T>(ref value)).ToArray();
    private T Pick<T>(params T[] from) => from[_random.Next(from.Length)];
    private float Range(float from, float to) => from + (float)_random.NextDouble() * (to - from);
    private Vector3 Vector(float from, float to) => new(Range(from, to), Range(from, to), Range(from, to));
    private bool Chance(double share) => _random.NextDouble() < share;
}
