using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using Hexa.NET.ImGui;
using Microsoft.Extensions.Logging;
using Silk.NET.Core.Contexts;
using Silk.NET.SDL;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MapEditor;
using StudioCore.Editors.ModelEditor;
using StudioCore.Editors.Viewport;
using StudioCore.Interface;
using StudioCore.Keybinds;
using StudioCore.Renderer;
using Veldrid;
using Veldrid.Utilities;
using Rectangle = Veldrid.Rectangle;

namespace Smithbox.Parity.RendererUndoSelectionFixtures;

/// <summary>
/// Selecting with clicks and boxes, and the undo history of the editors with a viewport, run through the classes of the
/// application on a viewport without a window or a GPU. crates/sb-viewport/tests/undo_selection does the same in Rust.
/// </summary>
public sealed class RendererUndoSelection : IFixtureGenerator
{
    public string Crate => "sb-viewport";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CFG.Current = new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(b => { });
        LoadTexts();
        DefaultBindings.Set();
        NoSdl.Install();
        FakeWindow.Create();

        fixtures.Bytes("undo_selection/boxes.bin", Boxes.Write());
        fixtures.Bytes("undo_selection/sessions.jsonl", Sessions.Write());
        fixtures.Bytes("undo_selection/undo.jsonl", UndoSessions.Write());
        fixtures.Json("undo_selection/quirks.json", Quirks.Write());
    }

    private static void LoadTexts()
    {
        var root = typeof(RendererUndoSelection).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        LOC.Setup();
        LOC.Load();
    }

    private static readonly JsonSerializerOptions Compact = new()
    {
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingDefault, IncludeFields = true, Converters = { new JsonStringEnumConverter() },
    };

    public static byte[] Lines(IEnumerable<object> lines) => Encoding.UTF8.GetBytes(string.Concat(lines.Select(l => JsonSerializer.Serialize(l, Compact) + "\n")));
}

/// <summary>Private members, by name</summary>
public static class Hidden
{
    private const BindingFlags Any = BindingFlags.Instance | BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;

    private static FieldInfo Field(object owner, string name)
        => owner.GetType().GetField(name, Any) ?? owner.GetType().GetField($"<{name}>k__BackingField", Any) ?? throw new MissingFieldException(name);

    public static T Get<T>(this object owner, string name) => (T)Field(owner, name).GetValue(owner);

    public static void Set(this object owner, string name, object value) => Field(owner, name).SetValue(owner, value);

    public static T Call<T>(this object owner, string name, params object[] arguments) => (T)owner.GetType().GetMethod(name, Any).Invoke(owner, arguments);

    /// <summary>An object whose constructor would need a GPU</summary>
    public static T Bare<T>()
    {
        var made = (T)RuntimeHelpers.GetUninitializedObject(typeof(T));
        GC.SuppressFinalize(made);
        return made;
    }
}

/// <summary>ImGui without anything that shows it. It says where the window is and takes what is drawn</summary>
public static class FakeWindow
{
    public static unsafe void Create()
    {
        ImGui.SetCurrentContext(ImGui.CreateContext());
        var io = ImGui.GetIO();
        io.IniFilename = null;
        io.DisplaySize = new Vector2(1920, 1080);
        io.DeltaTime = 1 / 60f;
        io.Fonts.AddFontDefault();
        byte* pixels;
        int width, height;
        io.Fonts.GetTexDataAsRGBA32(&pixels, &width, &height);
    }

    /// <summary>Runs something inside of a window and gives the corners and colours of what it drew</summary>
    public static List<(Vector2 At, uint Color)> Run(Rectangle rect, Action content)
    {
        ImGui.NewFrame();
        ImGui.SetNextWindowPos(new Vector2(rect.X, rect.Y));
        ImGui.SetNextWindowSize(new Vector2(rect.Width, rect.Height));
        ImGui.Begin("viewport", ImGuiWindowFlags.NoDecoration | ImGuiWindowFlags.NoMove | ImGuiWindowFlags.NoSavedSettings | ImGuiWindowFlags.NoBackground);
        if (ImGui.GetWindowPos() != new Vector2(rect.X, rect.Y) || ImGui.GetWindowSize() != new Vector2(rect.Width, rect.Height))
            throw new InvalidOperationException("The window isn't where it should be.");
        var list = ImGui.GetWindowDrawList();
        var before = list.VtxBuffer.Size;
        content();
        var drawn = Enumerable.Range(before, list.VtxBuffer.Size - before).Select(i => (list.VtxBuffer[i].Pos, list.VtxBuffer[i].Col)).ToList();
        ImGui.End();
        ImGui.EndFrame();
        return drawn;
    }
}

/// <summary>An object that can be selected, and remembers whether it looks selected</summary>
public interface IFake : ISelectable
{
    int Id { get; set; }
    bool IsLit { get; set; }
}

public sealed class FakeMsbEntity : MsbEntity, IFake
{
    private FakeMsbEntity() : base(null, null, null, default) { }
    public int Id { get; set; }
    public bool IsLit { get; set; }
    void ISelectable.OnSelected() => IsLit = true;
    void ISelectable.OnDeselected() => IsLit = false;
}

public sealed class FakeModelEntity : ModelEntity, IFake
{
    private FakeModelEntity() : base(null) { }
    public int Id { get; set; }
    public bool IsLit { get; set; }
    void ISelectable.OnSelected() => IsLit = true;
    void ISelectable.OnDeselected() => IsLit = false;
}

public sealed class FakeTimeActEntity : TimeActModelEntity, IFake
{
    private FakeTimeActEntity() : base(null) { }
    public int Id { get; set; }
    public bool IsLit { get; set; }
    void ISelectable.OnSelected() => IsLit = true;
    void ISelectable.OnDeselected() => IsLit = false;
}

/// <summary>A viewport with the parts that selecting uses</summary>
public sealed class FakeViewport
{
    public readonly VulkanViewport Viewport = Hidden.Bare<VulkanViewport>();
    public readonly Gizmos Gizmos = Hidden.Bare<Gizmos>();
    public readonly SceneRenderPipeline Pipeline = Hidden.Bare<SceneRenderPipeline>();
    public readonly SceneRenderer.RenderQueue Scene = Hidden.Bare<SceneRenderer.RenderQueue>(), Overlays = Hidden.Bare<SceneRenderer.RenderQueue>();
    public readonly RenderScene RenderScene = Hidden.Bare<RenderScene>();
    public readonly Rectangle Rect;
    public readonly ViewportCamera Camera;

    public FakeViewport(Rectangle rect)
    {
        Rect = rect;
        var device = Hidden.Bare<GraphicsDevice>();
        typeof(GraphicsDevice).GetField("_standardClipYDirection", BindingFlags.Instance | BindingFlags.NonPublic).SetValue(device, true);
        Viewport.Device = device;
        Viewport.Set("Width", rect.Width);
        Viewport.Set("Height", rect.Height);
        Viewport.X = rect.X;
        Viewport.Y = rect.Y;
        Camera = new ViewportCamera(Viewport, rect);
        Viewport.Set("ViewportCamera", Camera);
        RenderScene.Set("OpaqueRenderables", Hidden.Bare<MeshRenderables>());
        RenderScene.Set("OverlayRenderables", Hidden.Bare<MeshRenderables>());
        Pipeline.Set("Scene", RenderScene);
        Pipeline.Set("_renderQueue", Scene);
        Pipeline.Set("_overlayQueue", Overlays);
        Viewport.Gizmos = Gizmos;
        Viewport.RenderScene = RenderScene;
        Viewport.ViewPipeline = Pipeline;
        Viewport.ViewportSelection = new ViewportSelection();
        Viewport.ClickSelection = new ClickSelection(Viewport);
        Viewport.BoxSelection = new BoxSelection(Viewport);
        Fill([], []);
    }

    public ViewportSelection Selection => Viewport.ViewportSelection;
    public ClickSelection Clicks => Viewport.ClickSelection;
    public BoxSelection Box => Viewport.BoxSelection;

    public void Look(ViewMode mode, Vector3 position, Vector3 euler, float orthographicSize = 20)
    {
        Camera.SetProjectionType(mode);
        Camera.CameraTransform.Position = position;
        Camera.CameraTransform.EulerRotation = euler;
        CFG.Current.Viewport.Viewport_DefaultOrthographicSize = orthographicSize;
        Camera.OrthographicSize = orthographicSize;
        Camera.UpdateProjectionMatrix(false);
    }

    public Matrix4x4 View => Camera.CameraTransform.CameraViewMatrixLH;

    /// <summary>The objects by their id: those of the scene, then those of the overlays</summary>
    public void Fill(IReadOnlyList<SceneObject> scene, IReadOnlyList<SceneObject> overlays)
    {
        void Put(MeshRenderables target, IReadOnlyList<SceneObject> objects)
        {
            target.cBounds = objects.Select(o => o.Bounds).ToArray();
            target.cVisible = objects.Select(o => new VisibleValidComponent { _visible = o.State != SlotState.Hidden, _valid = o.State != SlotState.Freed }).ToArray();
            target.cSelectables = objects.Select(o => o.State == SlotState.NotSelectable ? null : new WeakReference<ISelectable>(o.Entity)).ToArray();
        }
        Put(RenderScene.OpaqueRenderables, scene);
        Put(RenderScene.OverlayRenderables, overlays);
    }

    public int[] Selected() => Selection.GetSelection().Cast<IFake>().Select(e => e.Id).Order().ToArray();
}

public enum SlotState { Shown, Hidden, Freed, NotSelectable }

public sealed record SceneObject(BoundingBox Bounds, IFake Entity, SlotState State, string Kind);

/// <summary>A file of 32-bit words</summary>
public sealed class Words
{
    private readonly List<uint> _words = [];

    public void Add(params object[] values)
    {
        foreach (var value in values)
        {
            switch (value)
            {
                case float v: _words.Add(BitConverter.SingleToUInt32Bits(v)); break;
                case int v: _words.Add((uint)v); break;
                case uint v: _words.Add(v); break;
                case bool v: _words.Add(v ? 1u : 0u); break;
                case Vector3 v: Add(v.X, v.Y, v.Z); break;
                case Matrix4x4 v:
                    for (var i = 0; i < 16; i++)
                        Add(v[i / 4, i % 4]);
                    break;
                default: throw new ArgumentException($"{value?.GetType()} has no form here.");
            }
        }
    }

    public byte[] ToArray() => _words.SelectMany(BitConverter.GetBytes).ToArray();
}

/// <summary>
/// IsObjectInSelectionBox, for cameras of every kind: the matrices, the boxes of 32 objects, then selection boxes, each with
/// a word that has a bit for every object it touches
/// </summary>
public static class Boxes
{
    private const int Views = 36, Objects = 32, Areas = 40;

    private static Random _random;

    private static float Next(float range) => (float)(_random.NextDouble() * 2 - 1) * range;

    private static Vector3 NextVector(float range) => new(Next(range), Next(range), Next(range));

    public static byte[] Write()
    {
        _random = new Random(20261223);
        var words = new Words();
        words.Add(Views, Objects, Areas);
        for (var view = 0; view < Views; view++)
            OneView(words, view);
        CFG.Current = new CFG();
        return words.ToArray();
    }

    private static void OneView(Words words, int number)
    {
        CFG.Current = new CFG();
        var viewport = new FakeViewport(new Rectangle(0, 0, _random.Next(200, 2000), _random.Next(150, 1200)));
        var mode = (ViewMode)(number % 3);
        viewport.Camera.SliceEnabled = number % 4 == 3;
        viewport.Look(mode, NextVector(20), new Vector3(Next(1.5f), Next(3.1f), 0), 5 + (float)_random.NextDouble() * 60);
        words.Add((int)mode, viewport.Camera.IsSlicing, viewport.Rect.Width, viewport.Rect.Height, viewport.View, viewport.Camera.ProjectionMatrix);

        var bounds = Enumerable.Range(0, Objects).Select(i => Bounds(viewport, i)).ToArray();
        foreach (var box in bounds)
            words.Add(box.Min, box.Max);

        for (var i = 0; i < Areas; i++)
        {
            var area = Area(viewport, bounds, i);
            uint found = 0;
            for (var o = 0; o < Objects; o++)
                if (viewport.Box.Call<bool>("IsObjectInSelectionBox", bounds[o], area.X, area.Y, area.Z, area.W))
                    found |= 1u << o;
            words.Add(area.X, area.Y, area.Z, area.W, found);
        }
    }

    private static BoundingBox Bounds(FakeViewport viewport, int number)
    {
        // Most in front of the camera, some around it, some huge or broken
        var ahead = Vector3.Transform(Vector3.UnitZ, viewport.Camera.CameraTransform.Rotation) * (float)_random.NextDouble() * 60;
        var center = viewport.Camera.CameraTransform.Position + ahead + NextVector(number % 4 == 0 ? 40 : 12);
        var half = new Vector3((float)_random.NextDouble(), (float)_random.NextDouble(), (float)_random.NextDouble()) * (number % 7 == 0 ? 30 : 3);
        return number switch
        {
            // A point
            3 => new BoundingBox(center, center),
            // Around the camera
            5 => new BoundingBox(viewport.Camera.CameraTransform.Position - half, viewport.Camera.CameraTransform.Position + half),
            // Min and max the wrong way round, as Veldrid's empty box
            9 => new BoundingBox(center + half, center - half),
            11 => new BoundingBox(new Vector3(float.NaN), new Vector3(float.NaN)),
            13 => new BoundingBox(center - half, center + half with { Y = float.NaN }),
            17 => new BoundingBox(new Vector3(float.NegativeInfinity), new Vector3(float.PositiveInfinity)),
            19 => new BoundingBox(new Vector3(-3e38f), new Vector3(3e38f)),
            21 => new BoundingBox(new Vector3(-1e30f, 0, 0), new Vector3(1e30f, 1, 1)),
            23 => InFront(viewport, 2),
            25 => InFront(viewport, 3),
            27 => InFront(viewport, 4),
            _ => new BoundingBox(center - half, center + half),
        };
    }

    /// <summary>A box with exactly so many corners in front of a perspective camera, of which one at least is in the image</summary>
    private static BoundingBox InFront(FakeViewport viewport, int count)
    {
        for (;;)
        {
            var center = viewport.Camera.CameraTransform.Position + NextVector(4);
            var half = new Vector3((float)_random.NextDouble(), (float)_random.NextDouble(), (float)_random.NextDouble()) * 6;
            var box = new BoundingBox(center - half, center + half);
            var inFront = Corners(box).Select(c => (At: viewport.Viewport.WorldToScreen(c, out var isInFront), IsInFront: isInFront)).Where(c => c.IsInFront).ToList();
            if (viewport.Camera.ViewMode != ViewMode.Perspective || inFront.Count == count && inFront.Any(c => c.At.X >= 0))
                return box;
        }
    }

    /// <summary>Left, top, right and bottom. Many end exactly at, or just before, the corner of an object on the screen</summary>
    private static Vector4 Area(FakeViewport viewport, BoundingBox[] bounds, int number)
    {
        float width = viewport.Rect.Width, height = viewport.Rect.Height;
        if (number == 0)
            return new Vector4(0, 0, width, height);
        if (number == 1)
            return new Vector4(-50, -40, width + 300, height + 200);
        // Beside the image
        if (number == 2)
            return new Vector4(-90, 0, -5, height);
        if (number == 3)
            return new Vector4(width + 5, 0, width + 500, height);
        if (number == 4)
            return new Vector4(0, -90, width, -5);
        if (number == 5)
            return new Vector4(0, height + 5, width, height + 500);
        var a = new Vector2((float)_random.NextDouble() * width, (float)_random.NextDouble() * height);
        var b = new Vector2((float)_random.NextDouble() * width, (float)_random.NextDouble() * height);
        if (number % 2 == 0)
            b = a + new Vector2(Next(60), Next(60));
        var (min, max) = (Vector2.Min(a, b), Vector2.Max(a, b));
        if (number % 2 == 0 || number < 10)
            return new Vector4(min.X, min.Y, max.X, max.Y);

        // Touching an object
        for (var tries = 0; tries < 200; tries++)
        {
            var box = bounds[_random.Next(Objects)];
            var corners = Corners(box).Select(c => viewport.Viewport.WorldToScreen(c, out var inFront) is var at && inFront ? at : new Vector2(float.NaN)).ToArray();
            if (corners.Any(c => !float.IsFinite(c.X) || c.X < 0 || c.Y < 0 || c.X > width || c.Y > height))
                continue;
            var left = corners.Min(c => c.X);
            var top = corners.Min(c => c.Y);
            var right = corners.Max(c => c.X);
            var bottom = corners.Max(c => c.Y);
            var miss = _random.Next(2) == 0;
            return _random.Next(4) switch
            {
                0 => new Vector4(left - 20, top, miss ? MathF.BitDecrement(left) : left, bottom),
                1 => new Vector4(miss ? MathF.BitIncrement(right) : right, top, right + 20, bottom),
                2 => new Vector4(left, top - 20, right, miss ? MathF.BitDecrement(top) : top),
                _ => new Vector4(left, miss ? MathF.BitIncrement(bottom) : bottom, right, bottom + 20),
            };
        }
        return new Vector4(min.X, min.Y, max.X, max.Y);
    }

    private static IEnumerable<Vector3> Corners(BoundingBox box)
        => Enumerable.Range(0, 8).Select(i => new Vector3((i & 1) == 0 ? box.Min.X : box.Max.X, (i & 2) == 0 ? box.Min.Y : box.Max.Y, (i & 4) == 0 ? box.Min.Z : box.Max.Z));
}

/// <summary>
/// People selecting things: random clicks and boxes with random modifiers, while menus open, gizmos are dragged and
/// answers of the renderer come late. A line for each session with the viewport and its objects, then one for each frame:
/// what happened, and what C# made of it. What has the value of the frame before, or none, isn't there.
/// </summary>
public sealed class Sessions
{
    private const int Frames = 550;

    private static readonly Key[] CtrlKeys = [Key.ControlLeft, Key.ControlRight], ShiftKeys = [Key.ShiftLeft, Key.ShiftRight], AltKeys = [Key.AltLeft, Key.AltRight];

    private readonly Random _random;
    private readonly Style _style;
    private readonly List<object> _lines;
    private readonly HashSet<Key> _keys = [];
    private readonly HashSet<MouseButton> _buttons = [];
    private readonly Queue<Step> _steps = [];
    private FakeViewport _viewport;
    private List<SceneObject> _scene, _overlays;
    private Vector2 _pointer;

    /// <summary>A session. Chances are for each thing that the user does, in percent</summary>
    private sealed record Style(string Editor, EditorFocusContext Focus, ViewMode Mode, int Boxes, int Ctrl, int Shift, int OverlaysOnly = 0,
        bool OtherKeys = false, int Slice = 0, int Noise = 0);

    /// <summary>What the user does in a frame. The keys and buttons that aren't named stay as they are</summary>
    private sealed record Step(Vector2? To = null, Key[] Down = null, Key[] Up = null, MouseButton? Press = null, MouseButton? Release = null);

    public sealed class Frame
    {
        /// <summary>Milliseconds since the frame before</summary>
        public int Dt;
        /// <summary>If it moved</summary>
        public float[] Pointer;
        /// <summary>Each key as its number times 2, plus 1 when it went down. Buttons have 65536 more</summary>
        public int[] Changes;
        /// <summary>A gizmo is dragged</summary>
        public bool Busy;
        /// <summary>Another window has the focus, or the maps are loading</summary>
        public bool Locked;
        /// <summary>The settings: box selection, then map piece, asset, enemy, player, collision, region, light</summary>
        public bool[] Switches;
        /// <summary>A menu was used before the viewport had its turn, or a gizmo let go after the box had</summary>
        public bool Menu, Gizmo;
        /// <summary>The renderer answers: the id of an object, or -1</summary>
        public int? Answer;

        // C#
        public string Pick;
        public bool Dragging, Selecting, Paused;
        /// <summary>The corners of the drawn box, from the corner of the viewport</summary>
        public float[] Outline;
        /// <summary>When the selection changed</summary>
        public int[] Selected;
    }

    public static byte[] Write()
    {
        var random = new Random(20261223);
        Style[] styles =
        [
            new("map", EditorFocusContext.MapEditor_Viewport, ViewMode.Perspective, 0, 35, 35),
            new("map", EditorFocusContext.MapEditor_Viewport, ViewMode.Perspective, 70, 10, 25),
            new("map", EditorFocusContext.MapEditor_ContentTree, ViewMode.Orthographic, 50, 20, 20, Noise: 10),
            new("map", EditorFocusContext.MapEditor_Viewport, ViewMode.Orthographic, 60, 15, 15, Slice: 1),
            new("map", EditorFocusContext.MapEditor_Viewport, ViewMode.Oblique, 50, 20, 20, OtherKeys: true),
            new("model", EditorFocusContext.ModelEditor_Viewport, ViewMode.Perspective, 50, 10, 15, OverlaysOnly: 50),
            new("tae", EditorFocusContext.TimeActEditor_Viewport, ViewMode.Orthographic, 50, 10, 15, OverlaysOnly: 50, Noise: 5),
            new("gparam", EditorFocusContext.GparamEditor_Viewport, ViewMode.Perspective, 50, 10, 15, OverlaysOnly: 30),
            new("map", EditorFocusContext.MapEditor_Viewport, ViewMode.Perspective, 45, 25, 25, OverlaysOnly: 15, Noise: 40),
        ];
        var lines = new List<object>();
        foreach (var style in styles)
            new Sessions(random, style, lines).Run();
        FocusManager.Focus = EditorFocusContext.None;
        CFG.Current = new CFG();
        DefaultBindings.Set();
        return RendererUndoSelection.Lines(lines);
    }

    private Sessions(Random random, Style style, List<object> lines) => (_random, _style, _lines) = (random, style, lines);

    private bool Chance(int percent) => _random.Next(100) < percent;

    private float Next(float range) => (float)(_random.NextDouble() * 2 - 1) * range;

    private T Any<T>(params T[] values) => values[_random.Next(values.Length)];

    private Vector2 Somewhere(int beside = 0) => new(
        _random.Next(_viewport.Rect.X - beside, _viewport.Rect.X + _viewport.Rect.Width + beside),
        _random.Next(_viewport.Rect.Y - beside, _viewport.Rect.Y + _viewport.Rect.Height + beside));

    private MouseButton DragButton => _style.OtherKeys ? MouseButton.Right : MouseButton.Left;

    private void Run()
    {
        CFG.Current = new CFG();
        FocusManager.Focus = _style.Focus;
        Bind();
        _viewport = new FakeViewport(new Rectangle(140, 90, 900, 600));
        _viewport.Camera.SliceEnabled = _style.Slice > 0;
        _viewport.Look(_style.Mode, new Vector3(0, 4, -25), new Vector3(0.1f, 0.05f, 0), 30);
        _scene = Objects(70, 1);
        _overlays = Objects(30, 101);
        _viewport.Fill(_scene, _overlays);
        _pointer = Somewhere();

        static float[] View(Matrix4x4 m) => Enumerable.Range(0, 16).Select(i => m[i / 4, i % 4]).ToArray();
        static object Object(SceneObject o) => new
        {
            o.Entity.Id, o.Kind, IsThere = o.State == SlotState.Shown,
            Box = new[] { o.Bounds.Min.X, o.Bounds.Min.Y, o.Bounds.Min.Z, o.Bounds.Max.X, o.Bounds.Max.Y, o.Bounds.Max.Z },
        };
        _lines.Add(new
        {
            _style.Editor, _style.OtherKeys, Frames, Mode = (int)_style.Mode, _viewport.Camera.IsSlicing,
            Rect = new[] { _viewport.Rect.X, _viewport.Rect.Y, _viewport.Rect.Width, _viewport.Rect.Height },
            View = View(_viewport.View), Projection = View(_viewport.Camera.ProjectionMatrix),
            Scene = _scene.Select(Object).ToArray(), Overlays = _overlays.Select(Object).ToArray(),
        });

        var (time, pauseEnd, answerAt) = (0L, 0L, -1);
        var (busyFor, lockedFor) = (0, 0);
        var clicks = _viewport.Clicks;
        var before = _viewport.Selected();
        for (var number = 0; number < Frames; number++)
        {
            var frame = new Frame { Dt = Any(4, 8, 16, 16, 16, 17, 33, 50) };
            time += frame.Dt;
            var pointer = _pointer;
            var snapshot = Act();
            if (number == 0 || pointer != _pointer)
                frame.Pointer = [_pointer.X, _pointer.Y];
            if (snapshot.Keys.Count + snapshot.Buttons.Count > 0)
            {
                frame.Changes = snapshot.Keys.Select(k => (int)k.Key * 2 + (k.Down ? 1 : 0))
                    .Concat(snapshot.Buttons.Select(b => 65536 + (int)b.MouseButton * 2 + (b.Down ? 1 : 0))).ToArray();
            }
            InputManager.Update(null, snapshot, frame.Dt / 1000.0);

            // What stops a box in the middle of a drag is in Quirks: C# and Rust differ there
            var isDragging = _viewport.Box.Get<bool>("_isDragging");
            if (busyFor > 0)
                busyFor--;
            else if (!isDragging && _random.Next(200) == 0)
                busyFor = _random.Next(1, 12);
            frame.Busy = busyFor > 0;
            _viewport.Gizmos.Set("IsTransforming", frame.Busy);
            if (lockedFor > 0)
                lockedFor--;
            else if (_random.Next(250) == 0)
                lockedFor = _random.Next(1, 20);
            frame.Locked = lockedFor > 0;
            if (!isDragging && Chance(3))
                frame.Switches = Switch();

            // The renderer
            if (number == answerAt)
            {
                var hit = Chance(75) ? Any(_scene.Concat(_overlays).ToArray()) : null;
                if (hit is { State: SlotState.NotSelectable })
                    hit = null;
                frame.Answer = hit?.Entity.Id ?? -1;
                _viewport.Pipeline.Set("_pickingEntity", hit == null ? -1 : _overlays.Contains(hit) ? _overlays.IndexOf(hit) | 1 << 30 : _scene.IndexOf(hit));
                _viewport.Pipeline.Set("_pickingEnabled", false);
                _viewport.Pipeline.PickingResultsReady = true;
            }

            // VulkanViewport.Display. Its cooldown goes by the clock: here time only passes between frames
            if (clicks.InCooldown)
                clicks.CooldownTime = time >= pauseEnd ? DateTime.MinValue : DateTime.MaxValue;
            var wasPaused = clicks.InCooldown && time < pauseEnd;
            if (_random.Next(200) == 0 && clicks.InCooldown == wasPaused)
            {
                frame.Menu = true;
                clicks.TriggerCooldown();
                if (!wasPaused)
                    clicks.CooldownTime = DateTime.MaxValue;
            }
            List<(Vector2 At, uint Color)> drawn = FakeWindow.Run(_viewport.Rect, () =>
            {
                clicks.Update();
                _viewport.Box.Update();
            });

            // VulkanViewport.Update
            if (_random.Next(300) == 0)
            {
                frame.Gizmo = true;
                clicks.TriggerCooldown();
            }
            _viewport.Scene.PickingEnabled = _viewport.Overlays.PickingEnabled = false;
            if (!frame.Busy && !_viewport.Box.IsBoxSelecting() && !frame.Locked && _viewport.Viewport.MouseInViewport())
                clicks.HandlePickingRequest();
            if (_viewport.Overlays.PickingEnabled)
            {
                frame.Pick = _viewport.Scene.PickingEnabled ? "All" : "Overlays";
                answerAt = number + _random.Next(1, 7);
            }
            if (clicks.InCooldown && !wasPaused)
                pauseEnd = time + (long)MathF.Round(clicks.CooldownInterval * 1000);

            frame.Paused = clicks.InCooldown;
            frame.Dragging = _viewport.Box.Get<bool>("_isDragging");
            frame.Selecting = _viewport.Box.IsBoxSelecting();
            if (drawn.Count > 0)
                frame.Outline = Drawn(drawn);
            var selected = _viewport.Selected();
            if (!selected.SequenceEqual(before))
                frame.Selected = selected;
            before = selected;
            if (!_scene.Concat(_overlays).Where(o => o.Entity.IsLit).Select(o => o.Entity.Id).Distinct().Order().SequenceEqual(selected))
                throw new InvalidOperationException("Something looks selected that isn't.");
            _lines.Add(frame);
        }
        // Let go of everything
        InputManager.Update(null, new Snapshot { Keys = _keys.Select(k => new KeyEvent(k, false, ModifierKeys.None)).ToList(), Buttons = _buttons.Select(b => new MouseEvent(b, false)).ToList() }, 0);
        InputManager.Update(null, new Snapshot(), 0);
    }

    /// <summary>The last four corners are those of the filling</summary>
    private float[] Drawn(List<(Vector2 At, uint Color)> drawn)
    {
        var corners = drawn.TakeLast(4).Select(v => v.At - new Vector2(_viewport.Rect.X, _viewport.Rect.Y)).ToArray();
        return [corners.Min(c => c.X), corners.Min(c => c.Y), corners.Max(c => c.X), corners.Max(c => c.Y)];
    }

    private void Bind()
    {
        DefaultBindings.Set();
        if (!_style.OtherKeys)
            return;
        InputManager._mouseBindings.Entries[MousebindID.MapEditor_Box_Drag_Start] = [new() { Key = MouseButton.Right, Shift = true }, new() { Key = MouseButton.Button1 }];
        InputManager._mouseBindings.Entries[MousebindID.MapEditor_Box_Drag_End] = [new() { Key = MouseButton.Right }, new() { Key = MouseButton.Button2, Ctrl = true }];
        InputManager._mouseBindings.Entries[MousebindID.Viewport_Picking_Action] = [new() { Key = MouseButton.Left }, new() { Key = MouseButton.Middle, Alt = true }];
    }

    private bool[] Switch()
    {
        var settings = CFG.Current.Viewport;
        settings.Viewport_Enable_Box_Selection = Chance(90);
        settings.Viewport_Enable_Box_Selection_MapPiece = Chance(60);
        settings.Viewport_Enable_Box_Selection_Asset = Chance(60);
        settings.Viewport_Enable_Box_Selection_Enemy = Chance(60);
        settings.Viewport_Enable_Box_Selection_Player = Chance(60);
        settings.Viewport_Enable_Box_Selection_Collision = Chance(60);
        settings.Viewport_Enable_Box_Selection_Region = Chance(60);
        settings.Viewport_Enable_Box_Selection_Light = Chance(60);
        return
        [
            settings.Viewport_Enable_Box_Selection, settings.Viewport_Enable_Box_Selection_MapPiece, settings.Viewport_Enable_Box_Selection_Asset,
            settings.Viewport_Enable_Box_Selection_Enemy, settings.Viewport_Enable_Box_Selection_Player, settings.Viewport_Enable_Box_Selection_Collision,
            settings.Viewport_Enable_Box_Selection_Region, settings.Viewport_Enable_Box_Selection_Light,
        ];
    }

    private static readonly (string Kind, Type Type)[] MapObjects =
    [
        ("MapPiece", typeof(MSBE.Part.MapPiece)), ("MapPiece", typeof(MSB2.Part.MapPiece)), ("Asset", typeof(MSBE.Part.Asset)),
        ("Asset", typeof(MSBE.Part.DummyAsset)), ("Asset", typeof(MSB_DB_NT.Part.PrefabAsset)), ("Asset", typeof(MSB1.Part.Object)),
        ("Enemy", typeof(MSBE.Part.Enemy)), ("Enemy", typeof(MSB3.Part.DummyEnemy)), ("Player", typeof(MSBE.Part.Player)),
        ("Collision", typeof(MSBE.Part.Collision)), ("Collision", typeof(MSBS.Part.ConnectCollision)), ("Region", typeof(MSBE.Region.Other)),
        ("Region", typeof(MSB1.Region)), ("Light", typeof(BTL.Light)), ("Other", typeof(MSB1.Part.Navmesh)), ("Other", typeof(MSBE.Event.Treasure)),
    ];

    private List<SceneObject> Objects(int count, int firstId)
    {
        var objects = new List<SceneObject>();
        for (var i = 0; i < count; i++)
        {
            string kind;
            IFake entity;
            if (_style.Editor == "map")
            {
                (kind, var type) = Any(MapObjects);
                entity = Hidden.Bare<FakeMsbEntity>();
                ((Entity)entity).WrappedObject = RuntimeHelpers.GetUninitializedObject(type);
            }
            else
            {
                var isMesh = Chance(40);
                kind = isMesh ? "Mesh" : "Other";
                entity = _style.Editor == "tae" ? Hidden.Bare<FakeTimeActEntity>() : Hidden.Bare<FakeModelEntity>();
                ((Entity)entity).WrappedObject = isMesh ? new FLVER2.Mesh() : Any<object>(new FLVER.Dummy(), new FLVER.Node(), new FLVER0.Mesh());
            }
            entity.Id = firstId + i;
            // Some objects have a second mesh
            if (objects.Count > 0 && Chance(10))
                (entity, kind) = (objects[^1].Entity, objects[^1].Kind);
            var center = new Vector3(Next(16), Next(10), Next(16));
            var half = new Vector3(0.2f + (float)_random.NextDouble() * 2, 0.2f + (float)_random.NextDouble() * 2, 0.2f + (float)_random.NextDouble() * 2);
            objects.Add(new SceneObject(new BoundingBox(center - half, center + half), entity,
                Chance(85) ? SlotState.Shown : Any(SlotState.Hidden, SlotState.Freed, SlotState.NotSelectable), kind));
        }
        return objects;
    }

    /// <summary>The input of the next frame</summary>
    private Snapshot Act()
    {
        if (_steps.Count == 0)
            Plan();
        var step = _steps.Dequeue();
        var snapshot = new Snapshot();
        void Hold(Key key, bool down)
        {
            if (down ? _keys.Add(key) : _keys.Remove(key))
                snapshot.Keys.Add(new KeyEvent(key, down, ModifierKeys.None));
        }
        void Button(MouseButton button, bool down)
        {
            if (down ? _buttons.Add(button) : _buttons.Remove(button))
                snapshot.Buttons.Add(new MouseEvent(button, down));
        }
        foreach (var key in step.Up ?? [])
            Hold(key, false);
        foreach (var key in step.Down ?? [])
            Hold(key, true);
        if (step.Release is { } release)
            Button(release, false);
        if (step.Press is { } press)
            Button(press, true);
        if (Chance(_style.Noise))
        {
            if (Chance(50))
                Button((MouseButton)_random.Next(5), Chance(50));
            else
                Hold(Any(CtrlKeys.Concat(ShiftKeys).Concat(AltKeys).Append(Key.Z).ToArray()), Chance(40));
        }
        _pointer = step.To ?? _pointer;
        snapshot.MousePosition = _pointer;
        return snapshot;
    }

    private void Wait(int frames)
    {
        for (var i = 0; i < frames; i++)
            _steps.Enqueue(new Step());
    }

    private void Plan()
    {
        var modifiers = new List<Key>();
        if (Chance(_style.Ctrl))
            modifiers.Add(Any(CtrlKeys));
        if (Chance(_style.Shift))
            modifiers.Add(Any(ShiftKeys));
        if (Chance(_style.OverlaysOnly))
            modifiers.AddRange([Any(CtrlKeys), Key.Z]);
        if (Chance(_style.Boxes))
            PlanBox(modifiers);
        else
            PlanClick(modifiers);
        Wait(Any(0, 1, 3, 8, 14));
    }

    private void PlanClick(List<Key> modifiers)
    {
        // The keys that count are those that are held when the answer comes
        var hold = Chance(70);
        var button = _style.OtherKeys && Chance(40) ? MouseButton.Middle : MouseButton.Left;
        _steps.Enqueue(new Step(To: Somewhere(20), Down: modifiers.ToArray()));
        _steps.Enqueue(new Step(Press: button));
        Wait(Any(0, 1, 4));
        _steps.Enqueue(new Step(Release: button, Up: hold ? [] : modifiers.ToArray()));
        Wait(hold ? 8 : _random.Next(8));
        _steps.Enqueue(new Step(Up: modifiers.ToArray()));
    }

    private void PlanBox(List<Key> modifiers)
    {
        var trigger = _style.OtherKeys ? Any(ShiftKeys) : Any(AltKeys);
        // Of the other bindings, the first side button begins a box that only the second one ends
        var isSide = _style.OtherKeys && Chance(40);
        var from = Somewhere(Chance(15) ? 40 : 0);
        _steps.Enqueue(new Step(To: from, Down: [trigger, .. modifiers]));
        _steps.Enqueue(new Step(Press: isSide ? MouseButton.Button1 : DragButton));
        if (Chance(25))
        {
            // As far as a click may move, which is 5 pixels, or just further
            _steps.Enqueue(new Step(To: from + Any(new Vector2(3, 4), new Vector2(-5, 0), new Vector2(4, 4), new Vector2(0, 5.5f), new Vector2(2, -1), new Vector2(3, 4.01f))));
        }
        else
        {
            // Now and then over the edge of the viewport
            var to = Chance(50) ? from + new Vector2(Next(250), Next(250)) : Somewhere(120);
            var count = _random.Next(1, 8);
            for (var i = 1; i <= count; i++)
                _steps.Enqueue(new Step(To: Vector2.Lerp(from, to, i / (float)count)));
        }
        // Without its key the box stays as it is
        if (Chance(40))
        {
            _steps.Enqueue(new Step(Up: [trigger]));
            _steps.Enqueue(new Step(To: Somewhere()));
        }
        Wait(Any(0, 0, 2));
        if (isSide)
        {
            _steps.Enqueue(new Step(To: Somewhere(), Release: MouseButton.Button1));
            _steps.Enqueue(new Step(Press: MouseButton.Button2));
        }
        _steps.Enqueue(new Step(To: _random.Next(2) == 0 ? Somewhere() : null, Release: isSide ? MouseButton.Button2 : DragButton));
        _steps.Enqueue(new Step(Up: [trigger, .. modifiers]));
    }
}

/// <summary>The keys and buttons that changed in a frame</summary>
public sealed class Snapshot : InputSnapshot
{
    public List<KeyEvent> Keys { get; init; } = [];
    public List<MouseEvent> Buttons { get; init; } = [];

    public IReadOnlyList<KeyEvent> KeyEvents => Keys;
    public IReadOnlyList<MouseEvent> MouseEvents => Buttons;
    public IReadOnlyList<char> KeyCharPresses => [];
    public bool IsMouseDown(MouseButton button) => throw new NotSupportedException();
    public Vector2 MousePosition { get; set; }
    public float WheelDelta { get; set; }
}

/// <summary>
/// Random work with a ViewportActionManager over maps whose objects are numbers: a line for each thing that was done, with
/// the history and the numbers afterwards.
/// </summary>
public static class UndoSessions
{
    private const int Sessions = 6, Steps = 100;

    private static readonly string[] Maps = ["m10_00_00_00", "m11_00_00_00", "m12_00_00_00"];
    private const int ObjectsPerMap = 3;

    private static Random _random;
    private static int[] _values;
    private static int _names;

    /// <summary>An action: a name and what it sets, or a compound with a label or without, and its children</summary>
    public sealed class Spec
    {
        public string Name, Label;
        /// <summary>Pairs of an object and its new value</summary>
        public int[][] Sets;
        /// <summary>It doesn't say which maps it changed</summary>
        public bool Vague;
        public Spec[] Children;
    }

    public sealed class Line
    {
        public string Do;
        public Spec Action;
        /// <summary>The number of a step from the next one on, or of a map</summary>
        public int Index;

        // C#
        public string[] Undo, Redo;
        public int[] Values;
        /// <summary>For each map how many steps touch it</summary>
        public int[] Touching;
        public bool CanUndo, CanRedo;
    }

    /// <summary>
    /// Sets some numbers. Like some actions of the Map Editor it only knows its whole name once it ran. Like PropChangeAction it reads the
    /// old values when it is made. So the order in which a compound undoes its children makes no difference: here it is the first one
    /// first, in Rust the last one
    /// </summary>
    private sealed class SetValues(Spec spec) : ViewportAction, IMapHistoryItem
    {
        private readonly int[] _old = spec.Sets.Select(set => _values[set[0]]).ToArray();
        private bool _ran;

        public string Describe() => _ran ? spec.Name + " (done)" : spec.Name;

        public override ActionEvent Execute(bool isRedo = false)
        {
            foreach (var set in spec.Sets)
                _values[set[0]] = set[1];
            _ran = true;
            return Changed();
        }

        public override ActionEvent Undo()
        {
            for (var i = _old.Length - 1; i >= 0; i--)
                _values[spec.Sets[i][0]] = _old[i];
            return Changed();
        }

        private ActionEvent Changed()
        {
            if (!spec.Vague)
                foreach (var set in spec.Sets)
                    ViewportActionManager.RecordScope(Maps[set[0] / ObjectsPerMap]);
            return ActionEvent.NoEvent;
        }
    }

    public static ViewportAction Build(Spec spec) => spec switch
    {
        null => null,
        { Children: null } => new SetValues(spec),
        _ => new ViewportCompoundAction(spec.Children.Select(Build).ToList()) { Label = spec.Label },
    };

    public static byte[] Write()
    {
        _random = new Random(20261223);
        var lines = new List<object>();
        for (var session = 0; session < Sessions; session++)
            Session(lines);
        return RendererUndoSelection.Lines(lines);
    }

    private static Spec Set(bool canBeVague = true) => new()
    {
        Name = $"step {++_names}",
        Sets = Enumerable.Range(0, _random.Next(1, 4)).Select(_ => new[] { _random.Next(Maps.Length * ObjectsPerMap), _random.Next(1000) }).ToArray(),
        Vague = canBeVague && _random.Next(12) == 0,
    };

    private static Spec Compound(int depth)
    {
        var children = Enumerable.Range(0, _random.Next(1, 5)).Select(_ => _random.Next(5) switch
        {
            0 => null,
            1 when depth == 0 => Compound(1),
            _ => Set(),
        }).ToList();
        // One without any children is in Quirks
        children.Add(Set());
        return new Spec { Label = _random.Next(3) == 0 ? $"label {++_names}" : null, Children = children.ToArray() };
    }

    private static void Session(List<object> lines)
    {
        _values = new int[Maps.Length * ObjectsPerMap];
        var manager = new ViewportActionManager();
        var isLocked = false;
        manager.EditLockReason = () => isLocked ? "loading" : null;
        ViewportActionHistory taken = null;
        for (var step = 0; step < Steps; step++)
        {
            var line = new Line { Do = Choose(isLocked, taken != null) };
            switch (line.Do)
            {
                case "execute":
                    line.Action = _random.Next(5) < 2 ? Set() : Compound(0);
                    manager.ExecuteAction(Build(line.Action));
                    break;
                case "applied":
                    line.Action = Set(false);
                    manager.ExecuteAppliedAction(Build(line.Action));
                    break;
                case "undo": manager.UndoAction(); break;
                case "redo": manager.RedoAction(); break;
                case "undo all": manager.UndoAllAction(); break;
                case "undo to":
                    var undo = manager.GetUndoActions();
                    if (undo.Count == 0)
                        continue;
                    line.Index = _random.Next(Math.Min(undo.Count, 5));
                    manager.UndoTo(undo[line.Index]);
                    break;
                case "redo to":
                    var redo = manager.GetRedoActions();
                    if (redo.Count == 0)
                        continue;
                    line.Index = _random.Next(redo.Count);
                    manager.RedoTo(redo[line.Index]);
                    break;
                case "drop":
                    line.Index = _random.Next(Maps.Length);
                    manager.RemoveActionsTouching(Maps[line.Index]);
                    break;
                case "keep":
                    line.Index = _random.Next(Maps.Length);
                    manager.KeepOnlyActionsTouching(Maps[line.Index]);
                    break;
                case "take": taken = manager.TakeHistory(); break;
                case "restore":
                    manager.RestoreHistory(taken);
                    taken = null;
                    break;
                case "clear": manager.Clear(); break;
                case "lock": isLocked = !isLocked; break;
            }
            line.Undo = manager.GetUndoActions().Select(MapHistory.Describe).ToArray();
            line.Redo = manager.GetRedoActions().Select(MapHistory.Describe).ToArray();
            line.Values = _values.ToArray();
            line.Touching = Maps.Select(manager.CountActionsTouching).ToArray();
            line.CanUndo = manager.CanUndo();
            line.CanRedo = manager.CanRedo();
            lines.Add(line);
        }
        lines.Add(new Line { Do = "end" });
    }

    private static string Choose(bool isLocked, bool hasTaken) => _random.Next(100) switch
    {
        < 30 when isLocked => "lock",
        < 40 => "execute",
        < 43 => "applied",
        < 62 => "undo",
        < 75 => "redo",
        < 80 => "undo to",
        < 85 => "redo to",
        < 86 => "undo all",
        // Steps that are set aside while a map is dropped are lost in Rust
        < 88 => hasTaken ? "restore" : "drop",
        < 89 => "keep",
        < 93 => hasTaken ? "restore" : "take",
        < 94 => "clear",
        _ => "lock",
    };
}

/// <summary>What C# does where Rust does something else on purpose. The tests check that it is still so</summary>
public static class Quirks
{
    public static object Write()
    {
        CFG.Current = new CFG();
        DefaultBindings.Set();
        FocusManager.Focus = EditorFocusContext.MapEditor_Viewport;
        var result = new
        {
            ClickAfterGizmo = ClickAfterGizmo(), BoxAfterGizmo = BoxAfterGizmo(), LostPause = LostPause(), WindowOffset = WindowOffset(),
            EmptyCompound = EmptyCompound(), FailedCompound = FailedCompound(), SameValue = SameValue(), AttachBone = AttachBone(), Colors = Colors(),
            Cooldown = new ClickSelection(null).CooldownInterval,
        };
        FocusManager.Focus = EditorFocusContext.None;
        return result;
    }

    private static readonly Rectangle Rect = new(100, 50, 800, 600);

    private static void Input(Vector2 pointer, Key[] keys = null, MouseEvent? button = null)
    {
        var down = InputManager.Current.GetDownKeys().ToHashSet();
        InputManager.Update(null, new Snapshot
        {
            MousePosition = pointer,
            Keys = down.Except(keys ?? []).Select(k => new KeyEvent(k, false, ModifierKeys.None)).Concat((keys ?? []).Except(down).Select(k => new KeyEvent(k, true, ModifierKeys.None))).ToList(),
            Buttons = button is { } b ? [b] : [],
        }, 0.016);
    }

    /// <summary>The order in a frame: the box, the gizmo, the clicks. True if the renderer was asked</summary>
    private static bool Frame(FakeViewport viewport, bool isBusyAfter)
    {
        viewport.Overlays.PickingEnabled = false;
        viewport.Pipeline.Set("_pickingEnabled", false);
        FakeWindow.Run(viewport.Rect, () =>
        {
            viewport.Clicks.Update();
            viewport.Box.Update();
        });
        viewport.Gizmos.Set("IsTransforming", isBusyAfter);
        if (!isBusyAfter && !viewport.Box.IsBoxSelecting())
            viewport.Clicks.HandlePickingRequest();
        return viewport.Overlays.PickingEnabled;
    }

    private static readonly MouseEvent Press = new(MouseButton.Left, true), Release = new(MouseButton.Left, false);

    /// <summary>Drags a gizmo while Alt is held</summary>
    private static FakeViewport AfterGizmo()
    {
        var viewport = new FakeViewport(Rect);
        Input(new Vector2(300, 300), [Key.AltLeft], Press);
        Frame(viewport, true);
        Input(new Vector2(340, 300), [Key.AltLeft]);
        Frame(viewport, true);
        Input(new Vector2(340, 300), [Key.AltLeft], Release);
        Frame(viewport, false);
        Input(new Vector2(340, 300));
        Frame(viewport, false);
        return viewport;
    }

    /// <summary>Whether the first click after that, and the second, ask the renderer</summary>
    private static bool[] ClickAfterGizmo()
    {
        var viewport = AfterGizmo();
        var asked = new List<bool>();
        for (var i = 0; i < 2; i++)
        {
            viewport.Clicks.InCooldown = false;
            Input(new Vector2(600, 400), null, Press);
            Frame(viewport, false);
            Input(new Vector2(600, 400), null, Release);
            asked.Add(Frame(viewport, false));
        }
        return asked.ToArray();
    }

    /// <summary>Where a box starts that is drawn after that from (600, 400), from the corner of the viewport</summary>
    private static float[] BoxAfterGizmo()
    {
        var viewport = AfterGizmo();
        Input(new Vector2(600, 400), [Key.AltLeft], Press);
        Frame(viewport, false);
        Input(new Vector2(650, 450), [Key.AltLeft]);
        Frame(viewport, false);
        var start = viewport.Box.Get<Vector2>("_dragStart");
        Input(new Vector2(650, 450), null, Release);
        Frame(viewport, false);
        Input(Vector2.Zero);
        return [start.X - Rect.X, start.Y - Rect.Y];
    }

    /// <summary>Whether a pause holds that a menu asks for after the last one ended, but before the viewport's next frame</summary>
    private static bool LostPause()
    {
        var viewport = new FakeViewport(Rect);
        viewport.Clicks.TriggerCooldown();
        viewport.Clicks.CooldownTime = DateTime.MinValue;
        viewport.Clicks.TriggerCooldown();
        viewport.Clicks.Update();
        return viewport.Clicks.InCooldown;
    }

    /// <summary>
    /// The image begins 3 pixels below the top of its window (VulkanViewport.Display), but a box counts from the window's.
    /// How far the upper end of a box may be below the lowest point of an object, on the screen, so that it is still
    /// selected
    /// </summary>
    private static int WindowOffset()
    {
        var below = 0;
        for (var distance = -10; distance <= 10; distance++)
        {
            var image = new Rectangle(Rect.X, Rect.Y + 3, Rect.Width, Rect.Height - 3);
            var viewport = new FakeViewport(image);
            viewport.Look(ViewMode.Orthographic, new Vector3(0, 0, -50), Vector3.Zero, image.Height / 10f);
            var entity = Hidden.Bare<FakeMsbEntity>();
            entity.WrappedObject = new MSBE.Part.MapPiece();
            viewport.Fill([new SceneObject(new BoundingBox(new Vector3(-1), new Vector3(1)), entity, SlotState.Shown, "MapPiece")], []);
            var lowest = image.Y + (int)MathF.Round(viewport.Viewport.WorldToScreen(new Vector3(0, -1, 0), out _).Y);
            var from = new Vector2(480, lowest + distance);
            foreach (var (pointer, keys, button) in new (Vector2, Key[], MouseEvent?)[]
                { (from, [Key.AltLeft], Press), (from + new Vector2(50, 50), [Key.AltLeft], null), (from + new Vector2(50, 50), [Key.AltLeft], Release), (from, null, null) })
            {
                Input(pointer, keys, button);
                FakeWindow.Run(Rect, viewport.Box.Update);
            }
            if (viewport.Selection.IsSelection())
                below = distance;
        }
        return below;
    }

    private static readonly Dictionary<string, int> Data = [];

    private sealed class Put(string name, bool fails) : ViewportAction, IMapHistoryItem
    {
        public string Describe() => name;

        public override ActionEvent Execute(bool isRedo = false)
        {
            if (fails)
                throw new InvalidOperationException();
            Data[name] = 1;
            return ActionEvent.NoEvent;
        }

        public override ActionEvent Undo()
        {
            Data.Remove(name);
            return ActionEvent.NoEvent;
        }
    }

    /// <summary>The steps to undo and to redo after a compound without children</summary>
    private static object EmptyCompound()
    {
        var manager = new ViewportActionManager();
        manager.ExecuteAction(new Put("a", false));
        manager.UndoAction();
        manager.ExecuteAction(new ViewportCompoundAction([null]));
        return new { Undo = manager.GetUndoActions().Select(MapHistory.Describe), Redo = manager.GetRedoActions().Select(MapHistory.Describe) };
    }

    /// <summary>What is left of a compound whose second action fails, and the steps to undo</summary>
    private static object FailedCompound()
    {
        Data.Clear();
        var manager = new ViewportActionManager();
        try
        {
            manager.ExecuteAction(new ViewportCompoundAction([new Put("a", false), new Put("b", true)]));
        }
        catch (InvalidOperationException) { }
        return new { Left = Data.Keys.ToArray(), Undo = manager.GetUndoActions().Select(MapHistory.Describe) };
    }

    /// <summary>
    /// An entity ID of 1 that becomes 2 and then 3 in one step, with the action of the Map Editor: after the step, after its undo and
    /// after its redo
    /// </summary>
    private static uint[] SameValue()
    {
        var part = new MSBE.Part.MapPiece { EntityID = 1 };
        ViewportAction Change(uint id) => new PropChangeAction(null, typeof(MSBE.Part).GetProperty("EntityID"), part, id);
        var manager = new ViewportActionManager();
        manager.ExecuteAction(new ViewportCompoundAction([Change(2), Change(3)]));
        var done = part.EntityID;
        manager.UndoAction();
        var undone = part.EntityID;
        manager.RedoAction();
        return [done, undone, part.EntityID];
    }

    /// <summary>
    /// What the Model Editor does to give a dummy the values it has in the game: it has no attach bone there, and doesn't follow one. The
    /// second action also changes what the first one did, and remembers that when it runs. The bone and whether the dummy follows it:
    /// before the step, after it and after its undo
    /// </summary>
    private static object[][] AttachBone()
    {
        var dummy = new FLVER.Dummy { AttachBoneIndex = 5, FollowAttachBone = true };
        var container = Hidden.Bare<ModelContainer>();
        container.Objects = [];
        var entity = new ModelEntity(null, container, dummy);
        ViewportAction Change(string name, object value) => new ModelPropertyChangeAction(null, typeof(FLVER.Dummy).GetProperty(name), [entity], value);
        object[] Values() => [dummy.AttachBoneIndex, dummy.FollowAttachBone];
        var before = Values();
        var manager = new ViewportActionManager();
        manager.ExecuteAction(new ViewportCompoundAction([Change("FollowAttachBone", false), Change("AttachBoneIndex", (short)-1)]));
        var done = Values();
        manager.UndoAction();
        return [before, done, Values()];
    }

    /// <summary>The colours of the box as red, green, blue and alpha from 0 to 255: the line, then the filling. Then the width of the line</summary>
    private static object Colors()
    {
        var viewport = new FakeViewport(Rect);
        Input(new Vector2(300, 300), [Key.AltLeft], Press);
        FakeWindow.Run(Rect, viewport.Box.Update);
        Input(new Vector2(400, 380), [Key.AltLeft]);
        var drawn = FakeWindow.Run(Rect, viewport.Box.Update);
        Input(new Vector2(400, 380), null, Release);
        FakeWindow.Run(Rect, viewport.Box.Update);
        Input(Vector2.Zero);
        static int[] Parts(uint color) => [(int)(color & 255), (int)(color >> 8 & 255), (int)(color >> 16 & 255), (int)(color >> 24)];
        var line = drawn.SkipLast(4).ToList();
        // ImGui draws a line with a texture that has a pixel more on each side
        var edges = line.Select(v => v.At.X).Distinct().Order().ToArray();
        return new
        {
            Line = line.Select(v => v.Color).Distinct().Select(Parts).ToArray(), Filling = drawn.TakeLast(4).Select(v => v.Color).Distinct().Select(Parts).ToArray(),
            LineWidth = (int)MathF.Round(edges[1] - edges[0]) - 2,
        };
    }
}

/// <summary>The keys and buttons that a new user has. Making the defaults only adds them to those that are there</summary>
public static class DefaultBindings
{
    public static void Set()
    {
        InputManager._bindings.Entries.Clear();
        InputManager._defaultBindings.Entries.Clear();
        InputManager._mouseBindings.Entries.Clear();
        InputManager._defaultMouseBindings.Entries.Clear();
        DefaultKeyBindings.CreateDefaultBindings();
        DefaultMouseBindings.CreateDefaultBindings();
    }
}

/// <summary>The camera wants SDL when it is made, but nothing here calls it</summary>
public sealed class NoSdl : INativeContext
{
    public static void Install() => typeof(SdlProvider).GetProperty("SDL").SetValue(null, new Lazy<Sdl>(new Sdl(new NoSdl())));

    public nint GetProcAddress(string proc, int? slot = null) => throw new NotSupportedException(proc);

    public bool TryGetProcAddress(string proc, out nint address, int? slot = null)
    {
        address = 0;
        return false;
    }

    public void Dispose() { }
}
