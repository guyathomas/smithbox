using System.Drawing;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using System.Text;
using System.Text.Json;
using Microsoft.Extensions.Logging;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MapEditor;
using StudioCore.Editors.Viewport;
using StudioCore.Keybinds;
using StudioCore.Renderer;
using Veldrid;
using Veldrid.Utilities;

namespace Smithbox.Parity.RendererGizmosGridsFixtures;

/// <summary>
/// The shapes and colours of the handles, whole sessions in which somebody drags them, where they are for a selection, and what the grid tool
/// and the drawing of the grids make of settings. crates/sb-viewport/tests/gizmos and crates/sb-render/tests/gizmos_grids do the same in
/// Rust. It needs a Vulkan device (a software one will do). Floats are given as their bits, but for settings.
/// </summary>
public sealed class RendererGizmosGrids : IFixtureGenerator
{
    public string Crate => "sb-viewport";

    private const BindingFlags Hidden = BindingFlags.Instance | BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public;
    private static readonly string Natives = Path.Join(AppContext.BaseDirectory, "runtimes", "linux-x64", "native");
    private static readonly JsonSerializerOptions WithFields = new() { IncludeFields = true };

    private readonly Random _random = new(20261224);
    private RenderScene _scene;

    private static T Blank<T>()
    {
        var made = RuntimeHelpers.GetUninitializedObject(typeof(T));
        GC.SuppressFinalize(made);
        return (T)made;
    }

    private static FieldInfo Field(Type type, string name)
    {
        for (var at = type; at != null; at = at.BaseType)
        {
            if ((at.GetField(name, Hidden) ?? at.GetField($"<{name}>k__BackingField", Hidden)) is { } field)
                return field;
        }
        throw new MissingFieldException(type.Name, name);
    }

    private static void Set(object target, string name, object value) => Field(target.GetType(), name).SetValue(target, value);

    private static T Get<T>(object target, string name) => (T)Field(target.GetType(), name).GetValue(target);

    private static uint Bits(float value) => BitConverter.SingleToUInt32Bits(value);

    private static uint[] Words(params float[] values) => values.Select(Bits).ToArray();

    private static uint[] Words(Vector3 v) => Words(v.X, v.Y, v.Z);

    private static uint[] Words(Matrix4x4 m) => Enumerable.Range(0, 16).Select(i => Bits(m[i / 4, i % 4])).ToArray();

    private static uint[] Words(Transform t) =>
        Words(t.Position.X, t.Position.Y, t.Position.Z, t.Rotation.X, t.Rotation.Y, t.Rotation.Z, t.Rotation.W, t.Scale.X, t.Scale.Y, t.Scale.Z);

    private static int[] Rgba(Color color) => [color.R, color.G, color.B, color.A];

    private float Range(float from, float to) => from + (float)_random.NextDouble() * (to - from);

    private bool Chance(double chance) => _random.NextDouble() < chance;

    private T OneOf<T>(params T[] values) => values[_random.Next(values.Length)];

    private Vector3 Vector(float from, float to) => new(Range(from, to), Range(from, to), Range(from, to));

    private Transform Place(float reach) =>
        new(Vector(-reach, reach), Chance(0.3) ? Quaternion.Identity : Quaternion.CreateFromYawPitchRoll(Range(-3, 3), Range(-1.5f, 1.5f), Range(-3, 3)), Vector(0.2f, 3));

    private static void Lines(Fixtures fixtures, string name, IEnumerable<object> lines) =>
        fixtures.Bytes($"gizmos/{name}.jsonl", Encoding.ASCII.GetBytes(string.Concat(lines.Select(line => JsonSerializer.Serialize(line, WithFields) + "\n"))));

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        AssemblyLoadContext.Default.ResolvingUnmanagedDll += (_, name) =>
            NativeLibrary.TryLoad(Path.Join(Natives, $"lib{name}.so"), out var library) ? library : 0;
        CFG.Current = new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        InputManager._mouseBindings.Entries.Clear();
        InputManager._defaultMouseBindings.Entries.Clear();
        DefaultMouseBindings.CreateDefaultBindings();
        SceneRenderer.Initialize(GraphicsDevice.CreateVulkan(new GraphicsDeviceOptions(false) { PreferStandardClipSpaceYDirection = true }));
        _scene = new RenderScene();

        Lines(fixtures, "handles", Handles());
        Lines(fixtures, "sessions", Enumerable.Range(0, 60).Select(_ => Session()));
        Lines(fixtures, "selections", Enumerable.Range(0, 120).Select(_ => Selection()));
        Lines(fixtures, "tools", Enumerable.Range(0, 20).Select(_ => Tool()));
        Lines(fixtures, "grids", Enumerable.Range(0, 120).Select(_ => Grid()));
    }

    private sealed class Target : IGizmoTarget
    {
        public bool HasTarget { get; set; } = true;
        public bool AllowScale { get; set; }
        public Transform Place;
        public (Transform From, Transform To, GizmoState.GizmosMode Mode, bool IsOver)? Told;
        public Transform GetTransform() => Place;
        public void Preview(Transform original, Transform current, GizmoState.GizmosMode mode) => Told = (original, current, mode, false);

        public void Commit(Transform original, Transform current, GizmoState.GizmosMode mode)
        {
            Told = (original, current, mode, true);
            Place = current;
        }
    }

    private static (string Name, DebugPrimitiveRenderableProxy Proxy)[] Proxies(Gizmos gizmos)
    {
        var (move, turn, scale) = (gizmos.TranslationGizmo, gizmos.RotationGizmo, gizmos.ScaleGizmo);
        return
        [
            ("Translate X", move.X_Arrow_Proxy), ("Translate Y", move.Y_Arrow_Proxy), ("Translate Z", move.Z_Arrow_Proxy),
            ("Translate Yz", move.X_Square_Proxy), ("Translate Xz", move.Y_Square_Proxy), ("Translate Xy", move.Z_Square_Proxy),
            ("Rotate X", turn.X_Ring_Proxy), ("Rotate Y", turn.Y_Ring_Proxy), ("Rotate Z", turn.Z_Ring_Proxy),
            ("Scale X", scale.X_Cube_Proxy), ("Scale Y", scale.Y_Cube_Proxy), ("Scale Z", scale.Z_Cube_Proxy)
        ];
    }

    private Gizmos New(ViewportCamera camera)
    {
        var viewport = Blank<VulkanViewport>();
        Set(viewport, "ViewportCamera", camera);
        Set(viewport, "ClickSelection", new ClickSelection(viewport));
        return new Gizmos(viewport, _scene.OverlayRenderables);
    }

    private IEnumerable<object> Handles()
    {
        var gizmos = New(null);
        foreach (var (name, proxy) in Proxies(gizmos))
        {
            var prim = Get<IDbgPrim>(proxy, "_debugPrimitive");
            var vertices = Get<List<VertexPositionColorNormal>>(prim, "Vertices");
            yield return new
            {
                Name = name, Color = Rgba(proxy.BaseColor), Highlight = Rgba(proxy.HighlightedColor),
                Plain = !proxy.RenderTranslucent && !proxy.RenderOverlay && !proxy.RenderOccludedOnly && proxy.Pickable && proxy.LocalShape.IsIdentity,
                Drawn = Get<List<short>>(prim, "Indices").SelectMany(index => Words(vertices[(ushort)index].Position)),
                Clickable = Get<List<Vector3>>(prim, "Tris").SelectMany(Words)
            };
        }
    }

    private static readonly FieldInfo Mouse = Field(typeof(InputManager), "_mouseCurrent");
    private static readonly FieldInfo Keys = Field(typeof(InputManager), "_current");

    private static void Hold(bool button, bool ctrl)
    {
        var (mouse, keys) = (new MouseSnapshot(), new KeyboardSnapshot());
        if (button)
            mouse.SetDown(MouseButton.Left);
        if (ctrl)
            keys.SetKeyDown(Key.ControlLeft);
        Mouse.SetValue(null, mouse);
        Keys.SetValue(null, keys);
    }

    /// <summary>Somebody points at the handles, drags one and lets go, some times</summary>
    private object Session()
    {
        var settings = CFG.Current.Viewport;
        settings.Viewport_Gizmo_Mode = OneOf(GizmoState.GizmosMode.Translate, GizmoState.GizmosMode.Translate, GizmoState.GizmosMode.Rotate, GizmoState.GizmosMode.Scale);
        settings.Viewport_Gizmo_Size_Distance_Scale = Range(0.02f, 0.1f);
        settings.Viewport_Gizmo_Snap_Rotation_Step = OneOf(0, 15, 45, Range(1, 90));
        settings.Viewport_Camera_FOV = Range(20, 100);
        settings.Viewport_Render_Gizmos = true;
        var camera = Blank<ViewportCamera>();
        camera.ViewMode = OneOf(ViewMode.Perspective, ViewMode.Perspective, ViewMode.Orthographic, ViewMode.Oblique);
        camera.OrthographicSize = Range(2, 200);
        var target = new Target { AllowScale = Chance(0.7), Place = Place(50) };
        var grid = Chance(0.6) ? new ViewportGridSettings { SectionSize = OneOf(1, 10, Range(0.1f, 5), 0), Position = Vector(-20, 20), Rotation = Chance(0.5) ? Vector3.Zero : Vector(-180, 180) } : null;
        var gizmos = New(camera);
        (gizmos.Target, gizmos.SnapGrid) = (target, grid);
        gizmos.CameraPosition = target.Place.Position + Vector3.Normalize(Vector(-1, 1)) * Range(3, 60);
        var start = Words(target.Place);

        // What is pointed at is what the last frame drew, so let it draw first
        Hold(false, false);
        var nowhere = new Ray(new Vector3(0, 1e6f, 0), Vector3.UnitY);
        gizmos.Update(nowhere, true);
        gizmos.Update(nowhere, true);

        var frames = new List<object>();
        var aim = Vector3.Zero;
        var (held, ctrl) = (false, false);
        for (var i = 0; i < 40; i++)
        {
            var world = gizmos.TranslationGizmo.X_Arrow_Proxy.World;
            if (!gizmos.IsMouseBusy())
            {
                // Mostly at a handle
                var (_, proxy) = OneOf(Proxies(gizmos).Where(proxy => proxy.Proxy.Visible).DefaultIfEmpty(Proxies(gizmos)[0]).ToArray());
                var points = Get<List<Vector3>>(Get<IDbgPrim>(proxy, "_debugPrimitive"), "Tris");
                aim = Vector3.Transform(points[_random.Next(points.Count)] + Vector(-0.15f, 0.15f), world);
                held = Chance(0.5);
            }
            else
            {
                aim += Vector(-1, 1) * Range(0, 3);
                held = Chance(0.85);
            }
            ctrl = Chance(0.2) ? !ctrl : ctrl;
            var (canStart, isActive) = (Chance(0.9), Chance(0.95));
            var from = gizmos.CameraPosition + (camera.ViewMode == ViewMode.Perspective ? Vector3.Zero : Vector(-1, 1));
            var ray = new Ray(from, Vector3.Normalize(aim - from) * OneOf(1, 1, 2));
            Hold(held, ctrl);
            target.Told = null;
            gizmos.Update(ray, canStart, isActive);
            var shown = Proxies(gizmos).Where(proxy => proxy.Proxy.Visible).ToArray();
            frames.Add(new
            {
                Ray = Words(ray.Origin.X, ray.Origin.Y, ray.Origin.Z, ray.Direction.X, ray.Direction.Y, ray.Direction.Z), Held = held, Ctrl = ctrl, CanStart = canStart, IsActive = isActive,
                Shown = shown.Length == 0 ? null : shown[0].Name.Split(' ')[0], World = shown.Length == 0 ? null : Words(shown[0].Proxy.World),
                Hovered = shown.Where(proxy => proxy.Proxy.RenderSelectionOutline).Select(proxy => proxy.Name.Split(' ')[1]).SingleOrDefault(),
                IsDragging = gizmos.IsMouseBusy(),
                Told = target.Told is { } told ? new { From = Words(told.From), To = Words(told.To), Mode = told.Mode.ToString(), told.IsOver } : null
            });
        }
        return new
        {
            Mode = (int)settings.Viewport_Gizmo_Mode, Size = settings.Viewport_Gizmo_Size_Distance_Scale, Step = settings.Viewport_Gizmo_Snap_Rotation_Step,
            Fov = settings.Viewport_Camera_FOV, View = camera.ViewMode.ToString(), Height = camera.OrthographicSize, Camera = Words(gizmos.CameraPosition),
            Place = start, CanBeScaled = target.AllowScale, Grid = grid, Frames = frames
        };
    }

    private sealed class FakeEntity : MsbEntity, ISelectable
    {
        private FakeEntity() : base(null, null, null, default) { }
        public Transform Place;
        public override bool HasTransform => true;
        public override Transform GetRootLocalTransform() => Place;
        void ISelectable.OnSelected() { }
        void ISelectable.OnDeselected() { }
    }

    private object Selection()
    {
        var settings = CFG.Current.Viewport;
        settings.Viewport_Gizmo_Origin = OneOf(GizmoState.GizmosOrigin.World, GizmoState.GizmosOrigin.BoundingBox, GizmoState.GizmosOrigin.Parent);
        settings.Viewport_Gizmo_Space = OneOf(GizmoState.GizmosSpace.World, GizmoState.GizmosSpace.Local);
        var viewport = Blank<VulkanViewport>();
        Set(viewport, "ViewportSelection", new ViewportSelection());
        var all = Enumerable.Range(0, _random.Next(1, 9)).Select(_ => Blank<FakeEntity>()).ToArray();
        var middles = new List<uint[]>();
        foreach (var (number, entity) in all.Index())
        {
            entity.Place = Place(100);
            entity.Parent = number > 0 && Chance(0.6) ? all[_random.Next(number)] : null;
            middles.Add(null);
            if (Chance(0.6))
            {
                var mesh = new DebugPrimitiveRenderableProxy(_scene.OpaqueRenderables, new DbgPrimWireBox(Transform.Default, -Vector3.One, Vector3.One, Color.White), autoregister: false) { World = Matrix4x4.CreateTranslation(Vector(-100, 100)) };
                GC.SuppressFinalize(mesh);
                Set(entity, "_renderSceneMesh", mesh);
                middles[number] = Words(mesh.GetBounds().GetCenter());
            }
        }
        var selected = Enumerable.Range(0, all.Length).OrderBy(_ => _random.Next()).Take(_random.Next(0, all.Length + 1)).ToArray();
        foreach (var number in selected)
            viewport.ViewportSelection.AddSelection(all[number]);
        var target = new SelectionGizmoTarget(viewport);
        var moved = (List<Entity>)typeof(SelectionGizmoTarget).GetMethod("GetMovedSelection", Hidden)!.Invoke(target, null)!;
        return new
        {
            Origin = (int)settings.Viewport_Gizmo_Origin, Space = (int)settings.Viewport_Gizmo_Space,
            Objects = all.Select((entity, number) => new { Place = Words(entity.Place), Middle = middles[number], Parent = entity.Parent == null ? -1 : Array.IndexOf(all, entity.Parent) }),
            Selected = selected, Moved = moved.Select(entity => Array.IndexOf(all, entity)),
            Handles = target.HasTarget ? Words(target.GetTransform()) : null, Own = target.HasTarget ? Words(target.GetSelectionTransform(false)) : null
        };
    }

    private object Tool()
    {
        const ViewportGridEditor editor = ViewportGridEditor.Map;
        ViewportGridMovement.Stop(editor);
        ViewportGridConfig.SetCurrentGrid(editor, ViewportGridType.Primary);
        CFG.Current.MapEditor.MapEditor_Grids = new ViewportGridSet();
        var tool = new ViewportGridTool(editor, () => null);
        var target = new ViewportGridGizmoTarget(editor);
        void Call(string name, params object[] arguments) => typeof(ViewportGridTool).GetMethod(name, Hidden)!.Invoke(tool, arguments);
        var steps = new List<object>();
        for (var i = 0; i < 30; i++)
        {
            var (what, kind, to) = (OneOf("select", "show", "hide", "move", "move", "translate", "rotate", "scale", "reset position", "reset rotation"), (ViewportGridType)_random.Next(3), Place(50));
            switch (what)
            {
                case "select": Call("SetCurrentGrid", kind); break;
                case "show": Call("SetGridVisibility", kind, true); break;
                case "hide": Call("SetGridVisibility", kind, false); break;
                case "move": tool.ToggleGridMovement(); break;
                case "translate": target.Preview(Transform.Default, to, GizmoState.GizmosMode.Translate); break;
                case "rotate": target.Commit(Transform.Default, to, GizmoState.GizmosMode.Rotate); break;
                case "scale": target.Preview(Transform.Default, to, GizmoState.GizmosMode.Scale); break;
                case "reset position": tool.ResetGridPosition(); break;
                case "reset rotation": tool.ResetGridRotation(); break;
            }
            steps.Add(new
            {
                What = what, Kind = (int)kind, To = Words(to), Current = (int)ViewportGridConfig.GetCurrentGrid(editor), IsMoving = ViewportGridMovement.GetMovingGrid(editor) != null,
                Place = target.HasTarget ? Words(target.GetTransform()) : null,
                Grids = Enum.GetValues<ViewportGridType>().Select(type => ViewportGridConfig.Get(editor, type)).Select(grid => new { grid.Display, Position = Words(grid.Position), Rotation = Words(grid.Rotation) }).ToArray()
            });
        }
        return steps;
    }

    private object Grid()
    {
        var settings = CFG.Current.Viewport;
        settings.Viewport_Grid_Opacity = Range(-0.2f, 1.2f);
        settings.Viewport_Grid_Hidden_Opacity = OneOf(0, Range(0, 1.2f));
        settings.Viewport_Grid_Major_Line_Interval = OneOf(0, 10, -4, 70000);
        settings.Viewport_Grid_Fade_Distance = OneOf(2000, -5, Range(0, 500));
        settings.Viewport_Grid_Display_Axis_Lines = Chance(0.5);
        settings.Viewport_Grid_Line_Width = Range(0, 9);
        var grid = new ViewportGridSettings
        {
            Display = Chance(0.9), Size = OneOf(1000, 0, _random.Next(1, 60)), SectionSize = OneOf(10, 1, 0, Range(0.01f, 20)), Color = Vector(-0.1f, 1.1f),
            Position = Vector(-50, 50), Rotation = Chance(0.4) ? Vector3.Zero : Vector(-180, 180), FollowCamera = Chance(0.6)
        };
        var camera = Vector(-300, 300);
        var focused = Chance(0.9);
        var drawn = new ViewportGrid(_scene.OpaqueRenderables);
        drawn.Update(focused, grid, camera);
        object Look(string name)
        {
            var proxy = Get<DebugPrimitiveRenderableProxy>(drawn, name);
            return proxy.Visible ? new
            {
                Color = Rgba(proxy.BaseColor), World = Words(proxy.World), Cells = proxy.GridCells, Fade = proxy.GridFadeDistance, AxisLines = proxy.GridAxisLines,
                Major = proxy.GridMajorInterval, Offset = new[] { proxy.GridOffset.X, proxy.GridOffset.Y }, Width = proxy.GridLineWidth,
                OnlyHidden = proxy.RenderOccludedOnly, IsBefore = proxy.RenderTranslucent && proxy.RenderBeforeTranslucents, proxy.Pickable
            } : null;
        }
        return new
        {
            Opacity = settings.Viewport_Grid_Opacity, HiddenOpacity = settings.Viewport_Grid_Hidden_Opacity, Major = settings.Viewport_Grid_Major_Line_Interval,
            Fade = settings.Viewport_Grid_Fade_Distance, AxisLines = settings.Viewport_Grid_Display_Axis_Lines, Width = settings.Viewport_Grid_Line_Width,
            Grid = grid, Camera = Words(camera), Focused = focused, Seen = Look("Grid"), Hidden = Look("HiddenGrid")
        };
    }
}
