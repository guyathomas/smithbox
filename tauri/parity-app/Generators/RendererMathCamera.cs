using System.Drawing;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using Silk.NET.Core.Contexts;
using Silk.NET.SDL;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MapEditor;
using StudioCore.Editors.Viewport;
using StudioCore.Keybinds;
using StudioCore.Renderer;
using Veldrid;
using Veldrid.Sdl2;
using Veldrid.Utilities;
using Rectangle = Veldrid.Rectangle;

namespace Smithbox.Parity.RendererMathCameraFixtures;

/// <summary>
/// The maths of the renderer and the viewport, and whole sessions with the camera. The files are lists of 32-bit words:
/// the inputs of a case, then what C# makes of them. crates/sb-viewport/tests/math_camera reads them in the same order.
/// </summary>
public sealed class RendererMathCamera : IFixtureGenerator
{
    public string Crate => "sb-viewport";

    private const BindingFlags Any = BindingFlags.Instance | BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;

    private static readonly GraphicsDevice Device = CreateDevice();

    private Random _random;
    private Words _words;

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CFG.Current = new CFG();
        FakeSdl.Install();
        DefaultKeyBindings.CreateDefaultBindings();
        DefaultMouseBindings.CreateDefaultBindings();

        void Write(string name, Action generate)
        {
            _random = new Random(20261223);
            _words = new Words();
            generate();
            fixtures.Bytes($"math_camera/{name}.bin", _words.ToArray());
        }

        fixtures.Json("math_camera/names.json", new
        {
            ViewModes = Names<ViewMode>(), PresetViews = Names<ViewportPresetView>(), RenderFilters = Names<RenderFilter>(),
            ObliquePresets = Enum.GetNames<ViewportCamera.ObliquePreset>(), ModelMarkers = Enum.GetNames<ModelMarkerType>(),
            ResourceTypes = Enum.GetValues<ResourceType>().Select(v => new { Name = v.ToString(), Value = (int)v }),
            FullScreenQuad = ViewportUtils.GetFullScreenQuadVerts(Device),
        });
        Write("transforms", Transforms);
        Write("boxes", Boxes);
        Write("rays", Rays);
        Write("projections", Projections);
        Write("colors", Colors);
        Write("draw_groups", DrawGroups);
        Write("map_boxes", MapBoxes);
        Write("views", Views);
        Write("input", Input);
        Write("sessions", () => new Sessions(_random, _words).Write());
    }

    private static object[] Names<T>() where T : struct, Enum => Enum.GetValues<T>().Select(v => (object)new
    {
        Name = v.ToString(), Value = Convert.ToInt32(v),
        Title = typeof(T).GetField(v.ToString()).GetCustomAttribute<System.ComponentModel.DataAnnotations.DisplayAttribute>().Name,
    }).ToArray();

    /// <summary>A device that can only be asked about its clip space, which has Y up as on every current driver</summary>
    private static GraphicsDevice CreateDevice()
    {
        var device = (GraphicsDevice)RuntimeHelpers.GetUninitializedObject(typeof(GraphicsDevice));
        typeof(GraphicsDevice).GetField("_standardClipYDirection", Any).SetValue(device, true);
        return device;
    }

    /// <summary>A viewport without a window or a GPU, and its camera</summary>
    public static (VulkanViewport Viewport, ViewportCamera Camera) CreateViewport(Rectangle rect)
    {
        var viewport = (VulkanViewport)RuntimeHelpers.GetUninitializedObject(typeof(VulkanViewport));
        viewport.Device = Device;
        Resize(viewport, rect);
        var camera = new ViewportCamera(viewport, rect);
        typeof(VulkanViewport).GetField("<ViewportCamera>k__BackingField", Any).SetValue(viewport, camera);
        return (viewport, camera);
    }

    /// <summary>What VulkanViewport.ResizeViewport does, which also asks the device</summary>
    public static void Resize(VulkanViewport viewport, Rectangle rect)
    {
        typeof(VulkanViewport).GetProperty("Width").SetValue(viewport, rect.Width);
        typeof(VulkanViewport).GetProperty("Height").SetValue(viewport, rect.Height);
        viewport.X = rect.X;
        viewport.Y = rect.Y;
        viewport.ViewportCamera?.UpdateBounds(rect);
    }

    private float Next(float range) => (float)(_random.NextDouble() * 2 - 1) * range;

    private float Between(float from, float to) => from + (float)_random.NextDouble() * (to - from);

    private Vector3 NextVector(float range) => new(Next(range), Next(range), Next(range));

    private Quaternion NextRotation() => Quaternion.Normalize(new Quaternion(Next(1), Next(1), Next(1), Next(1)));

    private Matrix4x4 NextMatrix(float range) => new Transform(NextVector(range), NextRotation(),
        new Vector3(Between(0.2f, 3), Between(0.2f, 3), Between(0.2f, 3))).WorldMatrix;

    /// <summary>Whole numbers, so that sides and corners often meet exactly</summary>
    private Vector3 NextWhole() => new(_random.Next(-2, 3), _random.Next(-2, 3), _random.Next(-2, 3));

    private BoundingBox NextBox(float range, float size)
    {
        var center = NextVector(range);
        var half = Vector3.Abs(NextVector(size));
        return new BoundingBox(center - half, center + half);
    }

    private void Transforms()
    {
        const float quarter = MathF.PI / 2;
        Vector3[] angles =
        [
            Vector3.Zero, new(0, 0, quarter), new(0, 0, -quarter), new(0.3f, 1.2f, quarter), new(0.3f, 1.2f, -quarter),
            new(quarter, 0, 0), new(-quarter, 0.5f, 0), new(0, MathF.PI, 0), new(0, -MathF.PI, 0), new(MathF.PI, 0, 0),
            new(0.2f, 0.4f, 1.5706f), new(7, -9, 4), new(1e-7f, 0, -1e-7f),
        ];

        for (var i = 0; i < 80; i++)
        {
            var euler = i < angles.Length ? angles[i] : NextVector(MathF.PI);
            var rotation = i < angles.Length ? Transform.EulerToQuaternion(euler) : i % 5 == 0
                ? new Quaternion(Next(1), Next(1), Next(1), Next(1)) : NextRotation();
            var position = NextVector(i % 3 == 0 ? 2000 : 5);
            var scale = i % 4 == 0 ? NextVector(3) : Vector3.One;
            var offset = NextVector(4);
            var matrix = NextMatrix(10);

            _words.Add(position, rotation, scale, euler, offset, matrix);

            _words.Add(Transform.EulerToQuaternion(euler), Transform.EulerToQuaternionXZY(euler), Transform.QuaternionToEuler(rotation));
            var transform = new Transform(position, rotation, scale);
            _words.Add(transform.EulerRotationXZY, transform.RotationMatrix, transform.WorldMatrix, transform.CameraViewMatrixLH);
            _words.Add(MathUtils.LookRotation(euler, offset));

            var moved = transform + offset;
            var turned = transform + new Transform(offset, euler, scale);
            _words.Add(moved.Position, moved.Rotation, moved.Scale, turned.Position, turned.Rotation, turned.Scale);

            var placed = new Transform(matrix);
            _words.Add(placed.WorldMatrix, placed.CameraViewMatrixLH, placed.Position, placed.Rotation, placed.Scale);
        }

        // Half a turn, which is 180 and never -180 degrees
        Quaternion[] halfTurns = [new(1, 0, 0, 0), new(0, 1, 0, 0), new(0, 0, 1, 0)];
        foreach (var turn in halfTurns)
            _words.Add(turn, Transform.QuaternionToEuler(turn));
        foreach (var turn in halfTurns)
        {
            var matrix = new Matrix4x4(2 * turn.X - 1, 0, 0, 0, 0, 2 * turn.Y - 1, 0, 0, 0, 0, 2 * turn.Z - 1, 0, 0, 0, 0, 1);
            _words.Add(matrix, EulerUtils.MatrixToEulerXZY(matrix));
        }

        // Where X and Y turn about the same axis
        foreach (var m12 in new[] { 1f, -1f, 0.9999999f, -0.9999999f, 0.99999f, 1.0001f, float.NaN })
        {
            var matrix = new Matrix4x4(0, m12, 0, 0, -0.6f, 0, 0.8f, 0, 0.8f, 0, 0.6f, 0, 0, 0, 0, 1);
            _words.Add(matrix, EulerUtils.MatrixToEulerXZY(matrix));
        }
    }

    private void Boxes()
    {
        float[] special = [0f, -0f, float.NaN, float.PositiveInfinity, float.NegativeInfinity, 1e30f];
        var frustum = new BoundingFrustum(ViewportUtils.CreateOrthographic(Device, true, 2, 2, -1, 1));
        for (var i = 0; i < 200; i++)
        {
            var isWhole = i >= 100;
            var a = isWhole ? new BoundingBox(NextWhole(), NextWhole()) : NextBox(5, i % 7 == 0 ? 0 : 3);
            var b = isWhole ? new BoundingBox(NextWhole(), NextWhole())
                : i % 5 == 0 ? new BoundingBox(new Vector3(a.Max.X, a.Min.Y, a.Min.Z), a.Max + Vector3.One) : NextBox(5, 3);
            if (i % 20 == 19)
                b.Min.Y = float.NaN;
            var matrix = NextMatrix(5);
            var gap = isWhole ? i % 3 : i % 2 == 0 ? 0.01f : 1;

            var points = new Vector3[5];
            for (var p = 0; p < points.Length; p++)
            {
                points[p] = isWhole ? NextWhole() : NextVector(10);
                if (i % 4 == 0 && _random.Next(3) == 0)
                    points[p][_random.Next(3)] = special[_random.Next(special.Length)];
            }

            _words.Add(a, b, matrix, gap);
            foreach (var point in points)
                _words.Add(point);

            _words.Add(a.GetCenter(), a.GetVolume(), BoundingBox.GetOverlapingVolume(a, b), BoundingBox.Transform(a, matrix),
                BoundingBox.Combine(a, b), a.Intersects(b), StudioMath.BoundsIntersect(a.Max, a.Min, b.Max, b.Min, gap),
                BoundingBox.CreateFromVertices(points), frustum.Contains(ref b) != ContainmentType.Disjoint);
        }
    }

    private void Rays()
    {
        for (var i = 0; i < 240; i++)
        {
            var target = NextVector(3);
            var origin = i % 6 == 0 ? target : NextVector(12);
            var direction = i % 5 == 0 ? NextVector(1) : (i % 10 == 1 ? -1 : 1) * (target - origin + NextVector(1.5f));
            if (i % 3 == 0)
                direction = Vector3.Normalize(direction);

            // Along an axis, and along a side of the box
            if (i % 8 == 7)
                direction = new Vector3[] { Vector3.UnitX, -Vector3.UnitY, new(0, -0f, 1) }[_random.Next(3)];

            var half = Vector3.Abs(NextVector(3));
            var box = new BoundingBox(target - half, target + half);
            if (i % 16 == 15)
                origin.X = box.Min.X;

            var radius = Between(0.1f, 4);
            var normal = i % 9 == 0 ? new Vector3(-direction.Y, direction.X, 0) : NextVector(1);
            var v1 = target + NextVector(6);
            var v2 = target + NextVector(6);
            var v3 = i % 11 == 0 ? v2 : target + NextVector(6);
            Test(origin, direction, box, target, radius, normal, v1, v2, v3);
        }

        for (var i = 0; i < 400; i++)
        {
            var direction = Vector3.Zero;
            while (direction == Vector3.Zero)
                direction = NextWhole();
            var origin = NextWhole();
            // Triangles that are almost too small, and ones that almost touch the origin
            var size = i % 4 == 0 ? 0.0005f : 1;
            if (i % 4 == 0)
                origin = -direction;
            if (i % 4 == 1)
                origin -= direction * 6e-7f;
            Test(origin, direction, new BoundingBox(NextWhole(), NextWhole()), NextWhole(), _random.Next(4), NextWhole(), NextWhole() * size,
                NextWhole() * size, NextWhole() * size);
        }

        void Test(Vector3 origin, Vector3 direction, BoundingBox box, Vector3 target, float radius, Vector3 normal, Vector3 v1, Vector3 v2, Vector3 v3)
        {
            _words.Add(origin, direction, box, target, radius, normal, v1, v2, v3);
            var ray = new Ray(origin, direction);
            var hit = ViewportUtils.RayBoxIntersection(ref ray, ref box, out var distance);
            _words.Add(hit, distance, ray.Intersects(box));
            hit = ViewportUtils.RaySphereIntersection(ref ray, target, radius, out distance);
            _words.Add(hit, distance);
            hit = ViewportUtils.RayPlaneIntersection(origin, direction, target, normal, out distance);
            _words.Add(hit, distance);
            hit = ray.Intersects(ref v1, ref v2, ref v3, out distance);
            _words.Add(hit, distance);
        }
    }

    private void Projections()
    {
        (float Fov, float Aspect, float Near, float Far)[] odd =
        [
            (0, 1, 0.1f, 100), (-1, 1, 0.1f, 100), (MathF.PI, 1, 0.1f, 100), (3.1415925f, 1, 0.1f, 100), (1, 1, 0, 100),
            (1, 1, 0.1f, 0), (1, 1, 0.1f, float.PositiveInfinity), (1, 1, float.PositiveInfinity, 5), (1, 0, 1, 5), (1, 1, 5, 5),
        ];
        for (var i = 0; i < 60; i++)
        {
            var (fov, aspect, near, far) = i < odd.Length ? odd[i]
                : (Between(0.05f, 3), Between(0.2f, 4), Between(0.001f, 2), Between(3, 20000));
            var size = i < odd.Length ? i - 3 : Between(0.1f, 500);
            var orthographicNear = i < odd.Length ? near : Next(5000);
            var (angle, scaling, focus) = (Next(3), Between(0, 2), Next(50));
            var matrix = NextMatrix(10);
            if (i % 4 == 0)
                (matrix.M14, matrix.M24, matrix.M34) = (Next(1), Next(1), Next(1));

            _words.Add(fov, aspect, near, far, size, orthographicNear, angle, scaling, focus, matrix);
            _words.Add(ViewportUtils.CreatePerspective(Device, true, fov, aspect, near, far));
            _words.Add(ViewportUtils.CreateOrthographic(Device, true, size * aspect, size, orthographicNear, far));
            _words.Add(ViewportUtils.CreateOblique(Device, true, size * aspect, size, orthographicNear, far, angle, scaling, focus));
            ViewportUtils.ExtractScale(matrix, out var scale, out var rest);
            _words.Add(scale, rest);
        }
    }

    private void Colors()
    {
        for (var i = 0; i < 100; i++)
        {
            var color = new Vector3(Between(0, 1), Between(0, 1), Between(0, 1));
            var bytes = System.Drawing.Color.FromArgb(_random.Next(256), _random.Next(256), _random.Next(256), _random.Next(256));
            var alpha = i % 5 == 0 ? i : Between(0, 100);
            if (i < 3)
                color = new Vector3(i * 0.5f);

            _words.Add(color, bytes.ToArgb(), alpha);
            _words.Add(ColorHelper.GetTransparencyColor(color, alpha).ToArgb(), ColorHelper.GetTransparencyColor(bytes, alpha).ToArgb());
        }
    }

    private void DrawGroups()
    {
        uint[] NextGroups(bool canBeEmpty)
        {
            var groups = new uint[_random.Next(canBeEmpty ? 0 : 1, 4)];
            for (var i = 0; i < groups.Length; i++)
                groups[i] = _random.Next(2) == 0 ? 0 : 1u << _random.Next(6);
            return groups;
        }

        void AddGroups(uint[] groups)
        {
            _words.Add(groups?.Length ?? -1);
            foreach (var word in groups ?? [])
                _words.Add((int)word);
        }

        // Maps stand for what C# uses as a scope
        var maps = Enumerable.Range(0, 4).Select(i => (object)$"map {i}").ToArray();
        for (var i = 0; i < 40; i++)
        {
            var scene = i % 8 == 0 ? new DrawGroup() : new DrawGroup(NextGroups(true));
            AddGroups(scene.RenderGroups);

            var overrides = i % 4 == 0 ? 0 : _random.Next(1, 4);
            _words.Add(overrides);
            if (overrides > 0)
                scene.ScopeOverrides = new();
            for (var map = 0; map < overrides; map++)
            {
                var mask = new DrawGroup(NextGroups(true)) { HidesAllWhenEmpty = _random.Next(2) == 0 };
                if (_random.Next(2) == 0)
                    mask.CharacterGroups = NextGroups(true);
                scene.ScopeOverrides[maps[map]] = mask;

                AddGroups(mask.RenderGroups);
                AddGroups(mask.CharacterGroups);
                _words.Add(mask.HidesAllWhenEmpty, mask.IsSwitchedOff);
            }

            for (var o = 0; o < 24; o++)
            {
                var item = o % 8 == 0 ? new DrawGroup() : new DrawGroup(NextGroups(true));
                var map = _random.Next(-1, 4);
                item.Scope = map < 0 ? null : maps[map];
                item.ZeroGroupsHidden = _random.Next(2) == 0;
                item.IsCharacter = _random.Next(2) == 0;

                AddGroups(item.RenderGroups);
                _words.Add(map, item.ZeroGroupsHidden, item.IsCharacter, item.IsInDisplayGroup(scene));
            }
        }
    }

    private void MapBoxes()
    {
        for (var i = 0; i < 48; i++)
        {
            var (width, height, depth) = (Between(0, 12), Between(0, 12), Between(0, 12));
            MSB.Shape shape = (i % 8) switch
            {
                0 => new MSB.Shape.Point(),
                1 => new MSB.Shape.Circle(width),
                2 => new MSB.Shape.Sphere(width),
                3 => new MSB.Shape.Cylinder(width, height),
                4 => new MSB.Shape.Rectangle(width, depth),
                5 => new MSB.Shape.Box(width, depth, height),
                6 => new MSB.Shape.Composite(),
                _ => null,
            };
            var drawn = (i / 8) switch
            {
                0 => NextBox(20, 4),
                1 => NextBox(20, 0.5f),
                2 => new BoundingBox(NextVector(5), new Vector3(float.NaN)),
                3 => new BoundingBox(Vector3.One, -Vector3.One),
                4 => new BoundingBox(Vector3.Zero, new Vector3(3, 0, 5)),
                _ => new BoundingBox(),
            };
            var framing = NextBox(3, 1);
            var position = NextVector(30);
            var parent = NextMatrix(100);

            // The property that sets the mesh also registers it with the renderer
            Entity Create(object item)
            {
                var entity = new Entity(null, null, item) { Parent = i % 16 == 15 ? null : new Parent(parent) };
                typeof(Entity).GetField("_renderSceneMesh", Any).SetValue(entity, new Proxy(drawn, framing));
                return entity;
            }
            var region = Create(new Region { Shape = shape, Position = position });
            var light = Create(new BTL.Light { Position = position, Radius = width });

            _words.Add(drawn, framing, position, i % 8, width, height, depth, region.Parent == null ? Matrix4x4.Identity : parent);
            _words.Add(BoundingBoxHelper.GetDerivedBoundingBox(region), BoundingBoxHelper.GetDerivedBoundingBox(light));
        }
    }

    private sealed class Region : IMsbRegion
    {
        public string Name { get; set; }
        public MSB.Shape Shape { get; set; }
        public Vector3 Position { get; set; }
        public Vector3 Rotation { get; set; }
        public IMsbRegion DeepCopy() => this;
    }

    private sealed class Parent(Matrix4x4 world) : Entity(null)
    {
        public override Matrix4x4 GetWorldMatrix() => world;
    }

    private sealed class Proxy(BoundingBox bounds, BoundingBox framing) : RenderableProxy
    {
        public override bool RenderSelectionOutline { get; set; }
        public override Matrix4x4 World { get; set; }
        public override bool Visible { get; set; }
        public override RenderFilter DrawFilter { get; set; }
        public override DrawGroup DrawGroups { get; set; }
        public override void ConstructRenderables(GraphicsDevice gd, CommandList cl, SceneRenderPipeline sp) { }
        public override void DestroyRenderables() { }
        public override void UpdateRenderables(GraphicsDevice gd, CommandList cl, SceneRenderPipeline sp) { }
        public override void SetSelectable(ISelectable sel) { }
        public override BoundingBox GetBounds() => bounds;
        public override BoundingBox GetFramingBounds() => framing;
        public override BoundingBox GetLocalBounds() => bounds;
    }

    private void Views()
    {
        var boxes = Enumerable.Range(0, 64).Select(i => NextBox(60, i % 3 == 0 ? 20 : 2)).ToArray();
        boxes[9].Max.X = float.NaN;
        foreach (var box in boxes)
            _words.Add(box);

        for (var i = 0; i < 60; i++)
        {
            var settings = (CFG.Current = new CFG()).Viewport;
            settings.Viewport_Camera_FOV = i % 10 == 9 ? 0.002f : Between(20, 120);
            settings.Viewport_Perspective_Near_Clip = Between(0.01f, 2);
            settings.Viewport_Perspective_Far_Clip = Between(20, 4000);
            settings.Viewport_Orthographic_Near_Clip = i % 4 == 1 ? Between(-10, 0) : Between(-3000, 0);
            settings.Viewport_Orthographic_Far_Clip = i % 4 == 1 ? Between(2, 20) : Between(10, 3000);

            var rect = new Rectangle(_random.Next(-50, 300), i % 3 == 0 ? 0 : _random.Next(-50, 300), _random.Next(1, 2000), _random.Next(1, 1200));
            var (viewport, camera) = CreateViewport(rect);
            camera.ViewMode = (ViewMode)(i % 3);
            camera.CameraTransform.Position = NextVector(20);
            // At times both forward and up are nearest to Y, or forward is as close to X as to Y
            camera.CameraTransform.Rotation = (i % 12) switch
            {
                2 or 8 => Transform.EulerToQuaternion(new Vector3(0.75f, 0.8f, 0)),
                5 => new Quaternion(0.5f, -0.5f, 0, MathF.Sqrt(0.5f)),
                _ => NextRotation(),
            };
            camera.OrthographicSize = Between(0.1f, 80);
            camera.FocusDistance = Between(-5, 40);
            camera.SliceEnabled = i % 2 == 0;
            camera.SliceHalfDepth = Between(0.05f, 20);
            camera.ObliqueAngle = Next(180);
            camera.ObliqueScaling = Between(0, 1);
            camera.FovOverrideDegrees = i % 4 == 0 ? Between(10, 100) : null;
            // One that can't be inverted as well
            camera.Shake = i % 5 == 0 ? NextMatrix(1) : i == 1 ? default : Matrix4x4.Identity;

            _words.Add(settings.Viewport_Camera_FOV, settings.Viewport_Perspective_Near_Clip, settings.Viewport_Perspective_Far_Clip,
                settings.Viewport_Orthographic_Near_Clip, settings.Viewport_Orthographic_Far_Clip);
            _words.Add(rect.X, rect.Y, rect.Width, rect.Height, i % 3, camera.CameraTransform.Position, camera.CameraTransform.Rotation);
            _words.Add(camera.OrthographicSize, camera.FocusDistance, camera.SliceEnabled, camera.SliceHalfDepth, camera.ObliqueAngle,
                camera.ObliqueScaling, camera.FovOverrideDegrees ?? 0, camera.Shake);

            camera.UpdateProjectionMatrix(true);
            _words.Add(camera.IsSlicing, Vector3.Transform(Vector3.UnitZ, camera.CameraTransform.RotationMatrix),
                camera.CameraTransform.CameraViewMatrixLH, camera.DrawnViewMatrix, camera.ProjectionMatrix);
            for (var b = 0; b < 64; b += 32)
            {
                var shown = 0;
                for (var bit = 0; bit < 32; bit++)
                    shown |= camera.Frustum.Contains(ref boxes[b + bit]) == ContainmentType.Disjoint ? 0 : 1 << bit;
                _words.Add(shown);
            }

            // The last ones are straight ahead: too close, before the near clip distance, and behind the far one
            float[] ahead = [0.0005f, settings.Viewport_Perspective_Near_Clip * 0.8f, settings.Viewport_Perspective_Far_Clip * 1.1f];
            for (var p = 0; p < 13; p++)
            {
                var point = p is >= 6 and < 10 ? NextVector(40) : camera.CameraTransform.Position + Vector3.Transform(
                    p < 6 ? new Vector3(Next(8), Next(8), Between(0, 25)) : new Vector3(0, 0, ahead[p - 10]), camera.CameraTransform.Rotation);
                var screen = viewport.WorldToScreen(point, out var inFront);
                _words.Add(point, screen, inFront);
            }

            for (var p = 0; p < 6; p++)
            {
                var screen = p == 0 ? Vector2.Zero : new Vector2(Between(-20, rect.Width + 20), Between(-20, rect.Height + 20));
                var ray = viewport.GetRay(screen.X, screen.Y);
                _words.Add(screen, ray.Origin, ray.Direction);
            }

            for (var p = 0; p < 4; p++)
            {
                object[] picked = [viewport, new Vector2(Between(0, rect.Width), Between(0, rect.Height)), Between(0.01f, 1), null];
                if (!(bool)typeof(MapRulerTool).GetMethod("Unproject", Any).Invoke(null, picked))
                    throw new InvalidDataException("There is no point at this depth.");
                _words.Add(picked[1], picked[2], picked[3]);
            }

            for (var p = 0; p < 4; p++)
            {
                // Around the corners, where rounding decides
                var pointer = new Vector2(rect.X + (p % 2 == 0 ? 0 : rect.Width), rect.Y + (p / 2 == 0 ? 0 : rect.Height));
                pointer += new Vector2(Next(1.5f), Next(1.5f));
                InputManager.Update(null, new Snapshot { MousePosition = pointer }, 0);
                _words.Add(pointer, viewport.MouseInViewport());
            }

            void Framed() => _words.Add(camera.CameraTransform.Position, camera.FocusDistance, camera.OrthographicSize);

            var framed = NextBox(100, i % 7 == 0 ? 0 : 10);
            // At times so far away that an orthographic view reaches its largest size
            var (offset, distance) = (NextVector(3), i % 10 == 4 ? 60000 : Between(0, 10));
            _words.Add(framed, offset, distance);
            viewport.FrameBox(framed, offset, distance);
            Framed();
            viewport.FitBox(framed);
            Framed();
            viewport.FramePosition(offset, distance);
            Framed();

            settings.Viewport_Oblique_Snap_To_Axis = false;
            camera.FocusDistance = (i % 5) switch { 0 => -distance, 1 => 0, _ => distance };
            camera.SetProjectionType((ViewMode)((i + 1) % 3));
            Framed();
            camera.SnapToNearestAxis();
            Framed();
            _words.Add(camera.CameraTransform.Rotation);

            // Only going to an oblique view turns the camera, not being in one
            settings.Viewport_Oblique_Snap_To_Axis = true;
            var slanted = NextRotation();
            _words.Add(slanted);
            for (var turn = 0; turn < 2; turn++)
            {
                camera.CameraTransform.Rotation = slanted;
                camera.SetProjectionType(ViewMode.Oblique);
                _words.Add(camera.CameraTransform.Rotation);
            }
        }
    }

    /// <summary>The questions about keybinds, with bindings of its own</summary>
    private void Input()
    {
        KeybindID[] actions = [KeybindID.MoveForward, KeybindID.MoveLeft, KeybindID.Reset, KeybindID.Frame, KeybindID.Viewport_View_Top,
            KeybindID.Viewport_View_Bottom];
        InputManager.KeyBinding Key(Key key, bool ctrl = false, bool shift = false, bool alt = false) => new() { Key = key, Ctrl = ctrl, Shift = shift, Alt = alt };
        List<InputManager.KeyBinding>[] bindings =
        [
            [Key(Veldrid.Key.W)], [Key(Veldrid.Key.A, ctrl: true), Key(Veldrid.Key.Left)], [Key(Veldrid.Key.W, shift: true, alt: true)], [],
            [Key(Veldrid.Key.Unknown)], [Key(Veldrid.Key.ShiftLeft), Key(Veldrid.Key.A)],
        ];
        MousebindID[] mouseActions = [MousebindID.Viewport_Enable_Viewport_Movement, MousebindID.Viewport_Picking_Action];
        InputManager.MouseBinding Mouse(MouseButton key, bool ctrl = false) => new() { Key = key, Ctrl = ctrl };
        List<InputManager.MouseBinding>[] mouseBindings = [[Mouse(MouseButton.Right), Mouse(MouseButton.Left, true)], [Mouse(MouseButton.None)]];

        var saved = actions.Select(a => InputManager._bindings.Entries[a]).ToArray();
        var savedMouse = mouseActions.Select(a => InputManager._mouseBindings.Entries[a]).ToArray();
        void Bind(List<InputManager.KeyBinding>[] keys, List<InputManager.MouseBinding>[] mouse)
        {
            for (var i = 0; i < actions.Length; i++)
                InputManager._bindings.Entries[actions[i]] = keys[i];
            for (var i = 0; i < mouseActions.Length; i++)
                InputManager._mouseBindings.Entries[mouseActions[i]] = mouse[i];
        }
        Bind(bindings, mouseBindings);

        Key[] keys = [Veldrid.Key.W, Veldrid.Key.A, Veldrid.Key.Left, Veldrid.Key.ShiftLeft, Veldrid.Key.ShiftRight, Veldrid.Key.ControlLeft,
            Veldrid.Key.ControlRight, Veldrid.Key.AltLeft, Veldrid.Key.AltRight];
        var snapshot = new Snapshot();
        for (var frame = 0; frame < 400; frame++)
        {
            snapshot.Keys.Clear();
            snapshot.Buttons.Clear();
            for (var i = _random.Next(4); i > 0; i--)
                snapshot.Keys.Add(new KeyEvent(keys[_random.Next(keys.Length)], _random.Next(2) == 0, ModifierKeys.None));
            if (_random.Next(3) == 0)
                snapshot.Buttons.Add(new MouseEvent((MouseButton)_random.Next(3), _random.Next(2) == 0));
            InputManager.Update(null, snapshot, 0.01);

            var rules = frame / 100;
            InputManager.ExclusiveActions = rules == 1 ? new HashSet<KeybindID> { actions[0], actions[2] } : null;
            InputManager.BlockedActions = rules == 2 ? new HashSet<KeybindID> { actions[0], actions[5] } : null;

            var answers = 0;
            void Answer(bool value) => answers = answers << 1 | (value ? 1 : 0);
            foreach (var action in actions)
            {
                Answer(InputManager.IsDown(action));
                Answer(InputManager.IsPressed(action));
                Answer(InputManager.IsReleased(action));
            }
            foreach (var action in mouseActions)
            {
                Answer(InputManager.IsMouseDown(action));
                Answer(InputManager.IsMousePressed(action));
                Answer(InputManager.IsMouseReleased(action));
            }
            Answer(InputManager.HasCtrlDown());
            Answer(InputManager.HasShiftDown());
            Answer(InputManager.HasAltDown());
            Answer(InputManager.IsKeyPressed(Veldrid.Key.A));
            Answer(InputManager.IsMouseDown(MouseButton.Middle));
            Answer(InputManager.IsMousePressed(MouseButton.Middle));

            snapshot.Write(_words);
            _words.Add(answers);
        }

        InputManager.ExclusiveActions = null;
        InputManager.BlockedActions = null;
        Bind(saved, savedMouse);
        Release();
    }

    /// <summary>Lets go of every key and button, for what comes next</summary>
    public static void Release()
    {
        var snapshot = new Snapshot();
        snapshot.Keys.AddRange(InputManager.Current.GetDownKeys().Select(k => new KeyEvent(k, false, ModifierKeys.None)));
        snapshot.Buttons.AddRange(InputManager.MouseCurrent.GetDownButtons().Select(b => new MouseEvent(b, false)));
        InputManager.Update(null, snapshot, 0);
        InputManager.Update(null, new Snapshot(), 0);
    }
}

/// <summary>A file of 32-bit words</summary>
public sealed class Words
{
    private readonly List<uint> _words = [];

    public int Count => _words.Count;

    public void Add(params object[] values)
    {
        foreach (var value in values)
        {
            switch (value)
            {
                case float v: AddFloat(v); break;
                case int v: _words.Add((uint)v); break;
                case bool v: _words.Add(v ? 1u : 0u); break;
                case Vector2 v: AddFloat(v.X); AddFloat(v.Y); break;
                case Vector3 v: AddFloat(v.X); AddFloat(v.Y); AddFloat(v.Z); break;
                case Quaternion v: AddFloat(v.X); AddFloat(v.Y); AddFloat(v.Z); AddFloat(v.W); break;
                case BoundingBox v: Add(v.Min, v.Max); break;
                case Matrix4x4 v:
                    for (var i = 0; i < 16; i++)
                        AddFloat(v[i / 4, i % 4]);
                    break;
                default: throw new ArgumentException($"{value?.GetType()} has no form here.");
            }
        }
    }

    private void AddFloat(float value) => _words.Add(BitConverter.SingleToUInt32Bits(value));

    /// <summary>Only the words that changed since the last time: a mask for each 32, then those words</summary>
    public void AddChanges(Words now, ref Words before)
    {
        var old = before?._words ?? [];
        for (var start = 0; start < now.Count; start += 32)
        {
            var changed = Enumerable.Range(start, Math.Min(32, now.Count - start))
                .Where(i => (i < old.Count ? old[i] : 0) != now._words[i]).ToList();
            _words.Add(changed.Aggregate(0u, (mask, i) => mask | 1u << (i - start)));
            _words.AddRange(changed.Select(i => now._words[i]));
        }
        before = now;
    }

    public void Append(Words other) => _words.AddRange(other._words);

    public byte[] ToArray() => _words.SelectMany(BitConverter.GetBytes).ToArray();
}

/// <summary>The keys and buttons that changed in a frame</summary>
public sealed class Snapshot : InputSnapshot
{
    public List<KeyEvent> Keys { get; } = [];
    public List<MouseEvent> Buttons { get; } = [];

    public IReadOnlyList<KeyEvent> KeyEvents => Keys;
    public IReadOnlyList<MouseEvent> MouseEvents => Buttons;
    public IReadOnlyList<char> KeyCharPresses => [];
    public bool IsMouseDown(MouseButton button) => throw new NotSupportedException();
    public Vector2 MousePosition { get; set; }
    public float WheelDelta { get; set; }

    /// <summary>How many, then each as its number times 2, plus 1 when it went down. Buttons have 65536 more</summary>
    public void Write(Words words)
    {
        words.Add(Keys.Count + Buttons.Count);
        foreach (var key in Keys)
            words.Add((int)key.Key * 2 + (key.Down ? 1 : 0));
        foreach (var button in Buttons)
            words.Add(65536 + (int)button.MouseButton * 2 + (button.Down ? 1 : 0));
    }
}

/// <summary>Stands in for SDL, and remembers what the camera asked it for</summary>
public sealed unsafe class FakeSdl : INativeContext
{
    public static bool IsCursorHidden, IsGrabbed, IsRelative;
    public static (int X, int Y) Warped;

    public static void Install()
    {
        typeof(SdlProvider).GetProperty("SDL").SetValue(null, new Lazy<Sdl>(new Sdl(new FakeSdl())));
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int ShowCursor(int show)
    {
        IsCursorHidden = show == 0;
        return show;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void SetWindowGrab(void* window, int grab) => IsGrabbed = grab != 0;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int SetRelativeMouseMode(int relative)
    {
        IsRelative = relative != 0;
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void WarpMouseInWindow(void* window, int x, int y) => Warped = (x, y);

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int SetHint(byte* name, byte* value) => 1;

    public nint GetProcAddress(string proc, int? slot = null)
        => TryGetProcAddress(proc, out var address, slot) ? address : throw new NotSupportedException(proc);

    public bool TryGetProcAddress(string proc, out nint address, int? slot = null)
    {
        address = proc switch
        {
            "SDL_ShowCursor" => (nint)(delegate* unmanaged[Cdecl]<int, int>)&ShowCursor,
            "SDL_SetWindowGrab" => (nint)(delegate* unmanaged[Cdecl]<void*, int, void>)&SetWindowGrab,
            "SDL_SetRelativeMouseMode" => (nint)(delegate* unmanaged[Cdecl]<int, int>)&SetRelativeMouseMode,
            "SDL_WarpMouseInWindow" => (nint)(delegate* unmanaged[Cdecl]<void*, int, int, void>)&WarpMouseInWindow,
            "SDL_SetHint" => (nint)(delegate* unmanaged[Cdecl]<byte*, byte*, int>)&SetHint,
            _ => 0,
        };
        return address != 0;
    }

    public void Dispose() { }
}

/// <summary>
/// People at work with the camera: random keys, buttons, wheel and mouse, menu commands and resizes, run through the
/// camera of the application. After every frame comes its whole state, as far as it changed.
/// </summary>
public sealed class Sessions(Random random, Words words)
{
    private const int Frames = 360;

    private static readonly Key[] Moves = [Key.W, Key.S, Key.A, Key.D, Key.Q, Key.E];
    private static readonly Key[] Modifiers = [Key.ShiftLeft, Key.ControlLeft, Key.AltLeft, Key.ShiftRight, Key.AltRight];
    private static readonly Key[] Views = [Key.Keypad7, Key.Keypad1, Key.Keypad3, Key.Keypad9, Key.Keypad5, Key.Keypad0];

    private readonly HashSet<Key> _keys = [];
    private readonly HashSet<MouseButton> _buttons = [];
    private readonly Snapshot _snapshot = new();
    private Rectangle _rect;
    private VulkanViewport _viewport;
    private ViewportCamera _camera;
    private Vector2 _press;

    /// <summary>What a session does: chances for each frame, in percent</summary>
    private sealed record Style(ViewMode Start, MouseButton[] Buttons, int View, int Wheel, int Modifier, int Command, bool Slice = false,
        bool Custom = false, int Reset = 1, int MoreButtons = 1, bool Small = false, bool OnlyAxes = false);

    public void Write()
    {
        Style[] styles =
        [
            new(ViewMode.Perspective, [MouseButton.Right], 0, 8, 4, 0),
            new(ViewMode.Orthographic, [MouseButton.Middle, MouseButton.Left], 0, 12, 4, 0),
            new(ViewMode.Oblique, [MouseButton.Middle, MouseButton.Right], 1, 15, 12, 0, Slice: true),
            new(ViewMode.Perspective, [MouseButton.Right, MouseButton.Middle], 10, 5, 5, 0, OnlyAxes: true),
            new(ViewMode.Perspective, [MouseButton.Right, MouseButton.Middle, MouseButton.Button1], 2, 8, 6, 15),
            new(ViewMode.Orthographic, [MouseButton.Right, MouseButton.Middle], 6, 10, 10, 10, Slice: true, Custom: true),
            new(ViewMode.Perspective, Enum.GetValues<MouseButton>().Where(b => (int)b < 5).ToArray(), 8, 15, 15, 8, Slice: true, Reset: 10, MoreButtons: 20),
            new(ViewMode.Oblique, [MouseButton.Right, MouseButton.Middle, MouseButton.Button2], 5, 10, 8, 10, Custom: true),
            new(ViewMode.Orthographic, [MouseButton.Right, MouseButton.Middle], 2, 25, 20, 0, Slice: true, Small: true),
        ];
        words.Add(styles.Length, Frames);
        foreach (var style in styles)
            Session(style);
    }

    private float Between(float from, float to) => MathF.Round(from + (float)random.NextDouble() * (to - from), 2);

    private bool Chance(int percent) => random.Next(100) < percent;

    private Vector3 NextVector(float range) => new(Between(-range, range), Between(-range, range), Between(-range, range));

    private void Session(Style style)
    {
        RendererMathCamera.Release();
        FakeSdl.IsCursorHidden = FakeSdl.IsGrabbed = FakeSdl.IsRelative = false;
        _press = Vector2.Zero;
        _keys.Clear();
        _buttons.Clear();
        _rect = new Rectangle(120, 80, 1280, 720);

        var settings = (CFG.Current = new CFG()).Viewport;
        if (style.Custom)
        {
            settings.Viewport_Camera_FOV = Between(20, 110);
            settings.Viewport_Camera_Sensitivity = Between(0.001f, 0.1f);
            settings.Viewport_Camera_MoveSpeed_Slow = Between(0, 3);
            settings.Viewport_Camera_MoveSpeed_Normal = Between(3, 30);
            settings.Viewport_Camera_MoveSpeed_Fast = Between(30, 300);
            settings.Viewport_DefaultOrthographicSize = Between(1, 50);
            settings.Viewport_DefaultObliqueAngle = Between(-180, 180);
            settings.Viewport_DefaultObliqueScaling = Between(0, 1);
            settings.Viewport_MousePan_Sensitivity = Between(5, 50);
            settings.Viewport_Slice_Half_Depth = Between(0.1f, 20);
            settings.Viewport_Orthographic_Near_Clip = Between(-3000, 0);
            settings.Viewport_Orthographic_Far_Clip = Between(10, 3000);
            settings.Viewport_Orthographic_Zoom_To_Cursor = false;
            settings.Viewport_Preset_View_Switch_To_Orthographic = false;
            settings.Viewport_Oblique_Snap_To_Axis = false;
        }
        if (style.Small)
        {
            // Close to the smallest that the camera allows
            settings.Viewport_DefaultOrthographicSize = 0.2f;
            settings.Viewport_Slice_Half_Depth = 0.06f;
        }
        words.Add(settings.Viewport_Camera_FOV, settings.Viewport_Camera_Sensitivity, settings.Viewport_Camera_MoveSpeed_Slow,
            settings.Viewport_Camera_MoveSpeed_Normal, settings.Viewport_Camera_MoveSpeed_Fast, settings.Viewport_DefaultOrthographicSize,
            settings.Viewport_DefaultObliqueAngle, settings.Viewport_DefaultObliqueScaling, settings.Viewport_MousePan_Sensitivity,
            settings.Viewport_Slice_Half_Depth, settings.Viewport_Orthographic_Near_Clip, settings.Viewport_Orthographic_Far_Clip,
            settings.Viewport_Orthographic_Zoom_To_Cursor, settings.Viewport_Preset_View_Switch_To_Orthographic,
            settings.Viewport_Oblique_Snap_To_Axis, _rect.X, _rect.Y, _rect.Width, _rect.Height);

        (_viewport, _camera) = RendererMathCamera.CreateViewport(_rect);
        var window = (Sdl2Window)RuntimeHelpers.GetUninitializedObject(typeof(Sdl2Window));
        var windowMotion = typeof(Sdl2Window).GetField("_currentMouseDelta", BindingFlags.Instance | BindingFlags.NonPublic);

        _camera.SetProjectionType(style.Start);
        _camera.SliceEnabled = style.Slice;
        words.Add((int)style.Start, style.Slice);

        Words inputBefore = null, stateBefore = null, matricesBefore = null;
        var pointer = new Vector2(700, 400);
        for (var frame = 0; frame < Frames; frame++)
        {
            var commands = new Words();
            var count = 0;
            while (Chance(style.Command))
            {
                Command(settings, commands);
                count++;
            }
            words.Add(count);
            if (count > 0)
                words.Append(commands);

            var isScripted = style.Reset > 1 && frame >= Frames - 12;
            if (isScripted)
                ResetTwice(frame - (Frames - 12));
            else
                Press(style);
            var motion = Chance(60) ? new Vector2(random.Next(-25, 26), random.Next(-15, 16)) : Vector2.Zero;
            if (!_camera.RightMousePressed)
                pointer += motion;
            // Now and then over the edge of the viewport
            pointer = Vector2.Clamp(pointer, new Vector2(_rect.X - 30, _rect.Y - 30), new Vector2(_rect.X + _rect.Width + 30, _rect.Y + _rect.Height + 30));
            // To the sides, where one pixel decides, and to the middle
            if (Chance(style.Small ? 30 : 3))
                pointer = new Vector2(_rect.X + random.Next(-3, 4) * _rect.Width / 4 + _rect.Width / 2,
                    _rect.Y + random.Next(-3, 4) * _rect.Height / 4 + _rect.Height / 2);

            _snapshot.MousePosition = pointer;
            _snapshot.WheelDelta = Chance(style.Wheel) ? random.Next(4) switch { 0 => 1, 1 => -1, 2 => 2.5f, _ => -0.25f } : 0;
            var dt = Chance(90) ? 1 / 60f : Between(0, 0.3f);

            InputManager.Update(window, _snapshot, dt);
            windowMotion.SetValue(window, motion);

            // The viewport isn't updated while a tool has the mouse
            var isUpdated = isScripted || !Chance(3);
            var isBusy = isUpdated && _camera.UpdateInput(window, dt);

            var input = new Words();
            input.Add(dt, pointer, motion, _snapshot.WheelDelta, isUpdated);
            words.AddChanges(input, ref inputBefore);
            _snapshot.Write(words);

            State(settings, isBusy, ref stateBefore);
            if (frame % 6 == 5)
            {
                _camera.UpdateProjectionMatrix(true);
                var matrices = new Words();
                matrices.Add(_camera.CameraTransform.CameraViewMatrixLH, _camera.ProjectionMatrix);
                words.AddChanges(matrices, ref matricesBefore);
            }
        }
    }

    /// <summary>
    /// The reset key works only while a button is held. When the button goes up right after it, and both come again, the
    /// camera ignores the key once
    /// </summary>
    private void ResetTwice(int step)
    {
        void Turn(bool down, params Key[] keys)
            => _snapshot.Keys.AddRange(keys.Select(k => new KeyEvent(k, down, ModifierKeys.None)));

        _snapshot.Keys.Clear();
        _snapshot.Buttons.Clear();
        if (step == 0)
        {
            Turn(false, [.. _keys]);
            _snapshot.Buttons.AddRange(_buttons.Select(b => new MouseEvent(b, false)));
        }
        if (step is 1 or 5 or 9)
            Turn(true, Key.E, Key.R);
        if (step is 2 or 7)
            Turn(false, Key.R);
        if (step is 1 or 5)
            _snapshot.Buttons.Add(new MouseEvent(MouseButton.Right, true));
        if (step == 2)
            _snapshot.Buttons.Add(new MouseEvent(MouseButton.Right, false));
    }

    /// <summary>Keys and buttons that go down and up, some within one frame</summary>
    private void Press(Style style)
    {
        _snapshot.Keys.Clear();
        _snapshot.Buttons.Clear();

        void Turn(Key key, bool down)
        {
            if (down ? _keys.Add(key) : _keys.Remove(key))
                _snapshot.Keys.Add(new KeyEvent(key, down, ModifierKeys.None));
        }

        foreach (var key in _keys.Where(k => Chance(Views.Contains(k) || k == Key.R ? 50 : 6)).ToList())
            Turn(key, false);
        if (Chance(8))
            Turn(Moves[random.Next(Moves.Length)], true);
        if (Chance(style.Modifier))
            Turn(Modifiers[random.Next(Modifiers.Length)], true);
        // A view along an axis is orthographic, and turning the camera brings the perspective back, unless the mode was changed
        if (Chance(style.View))
            Turn(Views[random.Next(style.OnlyAxes ? 4 : Views.Length)], true);
        if (Chance(style.Reset))
            Turn(Key.R, true);
        if (Chance(style.View / 2))
        {
            // Too quick to be seen
            var key = Views[random.Next(style.OnlyAxes ? 4 : Views.Length)];
            Turn(key, !_keys.Contains(key));
            Turn(key, !_keys.Contains(key));
        }

        foreach (var button in _buttons.Where(_ => Chance(3)).ToList())
        {
            _buttons.Remove(button);
            _snapshot.Buttons.Add(new MouseEvent(button, false));
        }
        if (Chance(_buttons.Count == 0 ? 12 : style.MoreButtons))
        {
            var button = style.Buttons[random.Next(style.Buttons.Length)];
            if (_buttons.Add(button))
                _snapshot.Buttons.Add(new MouseEvent(button, true));
        }
    }

    private void Command(ViewportSettings settings, Words log)
    {
        var kind = random.Next(14);
        log.Add(kind);
        switch (kind)
        {
            case 0:
                _rect = new Rectangle(random.Next(-20, 200), random.Next(-20, 200), Chance(5) ? 0 : random.Next(50, 2500), Chance(5) ? 0 : random.Next(50, 1400));
                // The projection of a viewport without a size is another one here
                if (_rect.Width == 0 || _rect.Height == 0)
                    _rect = new Rectangle(_rect.X, _rect.Y, 1, 1);
                RendererMathCamera.Resize(_viewport, _rect);
                log.Add(_rect.X, _rect.Y, _rect.Width, _rect.Height);
                break;
            case 1:
                settings.Viewport_Camera_FOV = Between(20, 120);
                settings.Viewport_Camera_Sensitivity = Between(0.001f, 0.05f);
                settings.Viewport_Perspective_Near_Clip = Between(0.01f, 2);
                settings.Viewport_Orthographic_Zoom_To_Cursor = Chance(70);
                settings.Viewport_Preset_View_Switch_To_Orthographic = Chance(70);
                settings.Viewport_Oblique_Snap_To_Axis = Chance(70);
                log.Add(settings.Viewport_Camera_FOV, settings.Viewport_Camera_Sensitivity, settings.Viewport_Perspective_Near_Clip,
                    settings.Viewport_Orthographic_Zoom_To_Cursor, settings.Viewport_Preset_View_Switch_To_Orthographic,
                    settings.Viewport_Oblique_Snap_To_Axis);
                break;
            case 2:
                var mode = random.Next(3);
                _camera.SetProjectionType((ViewMode)mode);
                log.Add(mode);
                break;
            case 3:
                var view = random.Next(6);
                _camera.SetPresetView((ViewportPresetView)view);
                log.Add(view);
                break;
            case 4:
                _camera.SnapToNearestAxis();
                break;
            case 5:
                var preset = random.Next(3);
                _camera.ApplyObliquePreset((ViewportCamera.ObliquePreset)preset);
                log.Add(preset);
                break;
            case 6:
                var half = Chance(30) ? 9000 : Between(-1, 30);
                _camera.SetSliceHalfDepth(half);
                log.Add(half);
                break;
            case 7:
                var (min, size, offset, distance) = (NextVector(200), NextVector(20), NextVector(2), Between(0, 10));
                var box = new BoundingBox(min, min + Vector3.Abs(size));
                _viewport.FrameBox(box, offset, distance);
                log.Add(box, offset, distance);
                break;
            case 8:
                var corner = NextVector(200);
                var fitted = new BoundingBox(corner, corner + Vector3.Abs(NextVector(20)));
                _viewport.FitBox(fitted);
                log.Add(fitted);
                break;
            case 9:
                var (position, away) = (NextVector(100), Between(-1, 60));
                _viewport.FramePosition(position, away);
                log.Add(position, away);
                break;
            case 10:
                var isOverridden = Chance(50);
                var fov = Between(10, 100);
                _camera.FovOverrideDegrees = isOverridden ? fov : null;
                log.Add(isOverridden, fov);
                break;
            case 11:
                _camera.MoveSpeedFactor = Between(0.01f, 2);
                log.Add(_camera.MoveSpeedFactor);
                break;
            case 12:
                _camera.SliceEnabled = Chance(50);
                log.Add(_camera.SliceEnabled);
                break;
            case 13:
                _camera.FocusDistance = Between(-10, 40);
                log.Add(_camera.FocusDistance);
                break;
        }
    }

    private void State(ViewportSettings settings, bool isBusy, ref Words before)
    {
        var isTurning = _camera.RightMousePressed;
        if (FakeSdl.IsCursorHidden != isTurning || FakeSdl.IsGrabbed != isTurning || FakeSdl.IsRelative != isTurning)
            throw new InvalidDataException("The pointer isn't captured exactly while the camera is turned.");

        if (!isTurning && _press != Vector2.Zero && FakeSdl.Warped != ((int)_press.X, (int)_press.Y))
            throw new InvalidDataException("The pointer isn't put back where the camera began to turn.");

        _press = isTurning
            ? (Vector2)typeof(ViewportCamera).GetField("MousePressPos", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(_camera)
            : Vector2.Zero;
        var state = new Words();
        state.Add(_camera.CameraTransform.Position, _camera.CameraTransform.Rotation, _camera.OrthographicSize, _camera.FocusDistance,
            _camera.SliceHalfDepth, _camera.ObliqueAngle, _camera.ObliqueScaling, _camera.CameraMoveSpeed_Fast, _camera.CameraMoveSpeed_Normal,
            _camera.CameraMoveSpeed_Slow, settings.Viewport_Slice_Half_Depth, settings.Viewport_DefaultObliqueAngle,
            settings.Viewport_DefaultObliqueScaling, _press);
        state.Add((int)_camera.ViewMode, isBusy, isTurning, _camera.SliceEnabled, _camera.IsSlicing, _viewport.MouseInViewport());
        words.AddChanges(state, ref before);
    }
}
