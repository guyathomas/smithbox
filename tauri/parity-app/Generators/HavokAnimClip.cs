using System.Globalization;
using System.Numerics;
using Havok;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Renderer;
using StudioCore.Utilities;
using Ops = StudioCore.Utilities.EditableClipOperations;

namespace Smithbox.Parity.HavokAnimClip;

/// <summary>
/// Random edits of made-up clips, one a line of steps.txt: the edit, the clip, its arguments, and what came of it. Each edit that gives a clip adds
/// it to the list that later ones choose from. The numbers of all clips and answers are in clips.bin, in the order of the lines.
/// </summary>
public sealed class HavokAnimClip : IFixtureGenerator
{
    /// <summary>With more of them it is a longer search.</summary>
    private static readonly int Steps = int.Parse(Environment.GetEnvironmentVariable("CLIP_STEPS") ?? "360");

    private static readonly int Seed = int.Parse(Environment.GetEnvironmentVariable("CLIP_SEED") ?? "1");

    public string Crate => "sb-clip";

    private readonly Random _random = new(Seed);
    private readonly List<byte> _numbers = [];
    private readonly List<string> _lines = [];
    private readonly List<(EditableClip Clip, int Skeleton)> _clips = [];
    private HavokSkeletonData[] _skeletons;

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        HavokProfile.ResourceFolder = Path.GetFullPath(Path.Join(fixtures.Directory, "../../../../../src/Havok/Havok.Core/Res"));

        _skeletons =
        [
            // Spine comes before its parent
            Skeleton(("Master", -1), ("Spine", 2), ("Pelvis", 0), ("L_UpperArm", 1), ("L_Forearm", 3), ("L_Hand", 4), ("R_UpperArm", 1),
                ("R_Forearm", 6), ("R_Hand", 7), ("L_Thigh", 2), ("L_Calf", 9), ("L_Foot", 10), ("Weapon", -1)),
            Skeleton(("Bip01", -1), ("Bip01 Pelvis", 0), ("bip01_spine", 1), ("Spine1", 2), ("Bip01 L UpperArm", 3), ("L Forearm", 4), ("Hand_L", 5),
                ("right upperarm", 3), ("R.Forearm", 7), ("WEAPON", 0), ("Left-Thigh", 1), ("Calf_L", 10), ("Extra", 11)),
        ];
        foreach (var skeleton in _skeletons) Add(skeleton);

        // One with all tracks, one of the other skeleton, one that lacks some, an additive one, and one of two frames
        Base(0, 12, Range(13), 2, true);
        Base(1, 9, Range(13), 1, false);
        Base(0, 14, [2, 0, 1, 3, 4, 5, -1, 9, 10, 11, 7, 90, 7], 0, true);
        Base(0, 7, [], 1, true, HavokBlendMode.AdditiveParentSpace);
        Base(0, 2, Range(13), 2, false);
        _lines.Add("");

        for (var i = 0; i < Steps; i++) Step();

        _lines.Add("");
        Names();
        Times();
        Turns();
        fixtures.Bytes("editable/steps.txt", System.Text.Encoding.UTF8.GetBytes(string.Join('\n', _lines) + "\n"));
        fixtures.Bytes("editable/clips.bin", _numbers.ToArray());
        Files(fixtures);
    }

    #region Numbers

    private static short[] Range(int count) => Enumerable.Range(0, count).Select(i => (short)i).ToArray();

    private float Float(float size = 1) => (float)(_random.NextDouble() * 2 - 1) * size;

    private Vector3 Vector(float size = 1) => new(Float(size), Float(size), Float(size));

    private Quaternion Rotation(float size = 1) => Quaternion.Normalize(new Quaternion(Float(size), Float(size), Float(size), 1 - size * 0.5f + Float(0.5f)));

    private bool OneIn(int count) => _random.Next(count) == 0;

    private void Add(params float[] values)
    {
        foreach (var value in values) _numbers.AddRange(BitConverter.GetBytes(value));
    }

    private void Add(Vector3 v) => Add(v.X, v.Y, v.Z);

    private void Add(Vector4 v) => Add(v.X, v.Y, v.Z, v.W);

    private void Add(Quaternion q) => Add(q.X, q.Y, q.Z, q.W);

    private void Add(HavokTransformData t)
    {
        Add(t.Translation);
        Add(t.Rotation);
        Add(t.Scale);
    }

    private void Add((Vector3 Position, Quaternion Rotation, Vector3 Scale)[] pose)
    {
        foreach (var (position, rotation, scale) in pose) Add(new HavokTransformData { Translation = position, Rotation = rotation, Scale = scale });
    }

    private void Add(HavokSkeletonData skeleton)
    {
        _lines.Add($"skeleton {string.Join(' ', skeleton.FloatSlots.Length)}\t" + string.Join('\t', skeleton.Names.Zip(skeleton.Parents, (n, p) => $"{n}/{p}")));
        foreach (var pose in skeleton.ReferencePose) Add(pose);
        Add(skeleton.ReferenceFloats);
    }

    /// <summary>What a clip is, with its numbers.</summary>
    private string Of(EditableClip c)
    {
        foreach (var frame in c.Frames)
            foreach (var transform in frame) Add(transform);
        foreach (var floats in c.Floats) Add(floats);
        foreach (var sample in c.RootMotion ?? []) Add(sample);
        Add(c.FrameDuration);
        Add(c.Up);
        Add(c.Forward);
        var layers = c.Layers.Select(l =>
        {
            Add(l.Weight);
            var keys = l.Keys.OrderBy(k => k.Key).Select(k => $"{k.Key}:" + string.Join(',', k.Value.Select(key =>
            {
                Add(key.Rotation);
                Add(key.Translation);
                return $"{key.Frame}{key.Ease?.ToString()[..1]}";
            })));
            return $"{l.Name}{(l.Mute ? "!" : "")}{(l.Solo ? "+" : "")}[{(l.Mask == null ? "all" : string.Join(',', l.Mask.OrderBy(m => m)))}]{string.Join(';', keys)}";
        });
        return $"{c.FrameCount}/{c.TrackCount}/{c.FloatTrackCount}/{(c.RootMotion == null ? "still" : "moves")}/{c.BlendMode}/{c.OffsetEase}/{c.ActiveLayer}/"
            + $"{string.Join(',', c.TrackToBone)}/{string.Join(',', c.FloatTrackToSlot)}/{string.Join('|', layers)}";
    }

    #endregion

    #region Clips

    private HavokSkeletonData Skeleton(params (string Name, int Parent)[] bones) => new()
    {
        Name = "body", Names = bones.Select(b => b.Name).ToArray(), Parents = bones.Select(b => (short)b.Parent).ToArray(),
        ReferencePose = bones.Select((_, i) => new HavokTransformData
        {
            Translation = Vector(0.3f) + new Vector3(0, i == 0 ? 0 : 0.6f, 0), Rotation = Rotation(0.5f), Scale = OneIn(5) ? Vector3.One + Vector(0.4f) : Vector3.One
        }).ToArray(),
        FloatSlots = ["A", "B"], ReferenceFloats = [0.75f, -2]
    };

    private void Base(int skeleton, int frames, short[] tracks, int floats, bool moves, HavokBlendMode mode = HavokBlendMode.Normal)
    {
        var count = tracks.Length == 0 ? 5 : tracks.Length;
        var bones = _skeletons[skeleton];
        var speed = Enumerable.Range(0, count).Select(_ => (Axis: Vector3.Normalize(Vector()), Angle: Float(0.4f), Move: Vector(0.05f))).ToArray();
        var clip = new EditableClip
        {
            TrackCount = count, FloatTrackCount = floats, BlendMode = mode, TrackToBone = tracks, FloatTrackToSlot = floats == 2 ? [1, 0] : [],
            FrameDuration = skeleton == 0 ? 1f / 30 : 1f / 60,
            Frames = Enumerable.Range(0, frames).Select(f => Enumerable.Range(0, count).Select(t =>
            {
                var bone = tracks.Length == 0 ? t : tracks[t];
                var rest = bone >= 0 && bone < bones.BoneCount ? bones.ReferencePose[bone] : new HavokTransformData { Rotation = Quaternion.Identity, Scale = Vector3.One };
                var turn = Quaternion.CreateFromAxisAngle(speed[t].Axis, speed[t].Angle * f);
                return new HavokTransformData
                {
                    Translation = rest.Translation + speed[t].Move * f + Vector(0.01f), Rotation = Quaternion.Normalize(turn * rest.Rotation) * (OneIn(6) ? -1 : 1),
                    Scale = OneIn(9) ? rest.Scale * 1.1f : rest.Scale
                };
            }).ToArray()).ToArray(),
            Floats = Enumerable.Range(0, frames).Select(_ => Enumerable.Range(0, floats).Select(_ => Float()).ToArray()).ToArray()
        };
        if (moves)
        {
            var (move, turn) = (Vector(0.1f), Float(0.7f));
            clip.RootMotion = Enumerable.Range(0, frames).Select(f => new Vector4(move * f + (f == 0 ? Vector3.Zero : Vector(0.02f)), turn * f)).ToArray();
            if (skeleton == 0 && frames == 14) (clip.Up, clip.Forward) = (new Vector4(0.1f, 2, 0, 0), new Vector4(0, 0, -3, 0));
        }

        _clips.Add((clip, skeleton));
        _lines.Add($"clip {skeleton}\t{Of(clip)}");
    }

    #endregion

    #region Edits

    private static string Text(object value) => value switch
    {
        null => "-",
        bool b => b ? "1" : "0",
        float f => f.ToString("R", CultureInfo.InvariantCulture),
        Vector3 v => $"{Text(v.X)},{Text(v.Y)},{Text(v.Z)}",
        Quaternion q => $"{Text(q.X)},{Text(q.Y)},{Text(q.Z)},{Text(q.W)}",
        int[] list => string.Join(',', list),
        _ => value.ToString()
    };

    private void Step()
    {
        // The first ones come up more often, as what comes later has gone through a lot already
        var index = OneIn(3) ? _random.Next(_clips.Count) : _random.Next(Math.Min(_clips.Count, 12));
        var (clip, skeletonIndex) = _clips[index];
        var skeleton = _skeletons[skeletonIndex];
        var end = clip.FrameCount - 1;

        int Frame() => _random.Next(clip.FrameCount);
        float Time() => OneIn(4) ? Frame() : (float)(_random.NextDouble() * (end + 2) - 1);
        int Track() => OneIn(4) ? EditableClip.RootTrack : _random.Next(clip.TrackCount);
        int Bone() => _random.Next(skeleton.BoneCount);
        int Layer() => _random.Next(clip.Layers.Count);
        BoneOffsetEase? Ease() => OneIn(3) ? null : (BoneOffsetEase)_random.Next(3);

        void Line(string name, object[] args, string result) => _lines.Add($"{name} {index} {string.Join(' ', args.Select(Text))}\t{result}");

        // The result is only kept if it isn't too long
        void Edit(string name, object[] args, Func<EditableClip> make, Func<string> more = null)
        {
            EditableClip result;
            try
            {
                result = make();
            }
            catch (Exception e) when (e is ArgumentException or InvalidOperationException)
            {
                Line(name, args, "fails");
                return;
            }

            if (result == null)
            {
                Line(name, args, "nothing");
                return;
            }

            if (result.FrameCount > 40) return;
            Line(name, args, Of(result) + (more == null ? "" : "\t" + more()));
            _clips.Add((result, skeletonIndex));
        }

        void Range_(string name, object[] args, Func<Ops.RangeResult> make)
        {
            Ops.RangeResult result = null;
            Edit(name, args, () => (result = make()).Clip, () => $"{result.Events.ToCommand()} {result.MergedKeys} {result.DroppedKeys}");
        }

        switch (_random.Next(44))
        {
            case 0 or 1 or 2 or 3 or 4:
            {
                var (track, key) = (Track(), new BoneOffsetKey(OneIn(9) ? end + 3 : Frame(), Rotation(0.6f), Vector(0.3f), Ease()));
                Edit("with_key", [track, key.Frame, key.Rotation, key.Translation, key.Ease], () => clip.WithKey(track, key));
                break;
            }
            case 5:
            {
                var track = clip.Offsets.Count > 0 ? clip.Offsets.Keys.Order().First() : Track();
                var frame = clip.Offsets.TryGetValue(track, out var keys) ? keys[_random.Next(keys.Count)].Frame : Frame();
                if (OneIn(2)) Edit("without_key", [track, frame], () => clip.WithoutKey(track, frame));
                else
                {
                    var ease = Ease();
                    Edit("with_key_ease", [track, frame, ease], () => clip.WithKeyEase([(track, frame), (track, 99)], ease));
                }
                break;
            }
            case 6:
            {
                int? track = OneIn(3) ? null : Track();
                Edit("without_keys", [track], () => clip.WithoutOffsets(track));
                break;
            }
            case 7:
                var clipEase = (BoneOffsetEase)_random.Next(3);
                Edit("with_ease", [clipEase], () => clip.WithEase(clipEase));
                break;
            case 8 or 9:
                Edit("with_new_layer", [], () => clip.WithNewLayer("New"));
                break;
            case 10:
            {
                var layer = Layer();
                if (OneIn(2)) Edit("with_duplicated_layer", [layer], () => clip.WithDuplicatedLayer(layer, "Copy"));
                else Edit("without_layer", [layer], () => clip.WithoutLayer(layer));
                break;
            }
            case 11:
            {
                var (layer, to) = (Layer(), Layer());
                Edit("with_layer_moved", [layer, to], () => clip.WithLayerMoved(layer, to - layer));
                break;
            }
            case 12 or 13:
            {
                var (layer, weight, mute, solo) = (Layer(), OneIn(3) ? 1 : Float(1.5f), OneIn(6), OneIn(6));
                var mask = OneIn(3) ? new[] { Track(), Track(), Track(), Track() }.Distinct().Order().ToArray() : null;
                Edit("with_layer", [layer, weight, mute, solo, mask], () => clip.WithLayer(layer, l => (l.Weight, l.Mute, l.Solo, l.Mask) = (weight, mute, solo, mask?.ToHashSet())));
                break;
            }
            case 14:
            {
                var layer = Layer();
                Edit("with_active_layer", [layer], () => clip.WithActiveLayer(layer));
                break;
            }
            case 15:
                Edit("baked", [], () => clip.Baked());
                break;
            case 16:
                Edit("baked_root", [], () => clip.BakedRoot());
                break;
            case 17:
            {
                Vector3? position = OneIn(3) ? null : Vector();
                float? turn = OneIn(3) ? null : Float(5);
                var frame = OneIn(9) ? end + 2 : Frame();
                Edit("keyed_root", [frame, position, turn], () => clip.KeyedRoot(frame, position, turn));
                break;
            }
            case 18 or 19:
            {
                var track = _random.Next(clip.TrackCount);
                var bone = clip.BoneOf(track);
                if (bone < 0 || bone >= skeleton.BoneCount) return;
                Vector3? position = OneIn(3) ? null : Vector();
                Quaternion? rotation = OneIn(3) ? null : Rotation();
                var frame = Frame();
                Edit("keyed_to_model_pose", [bone, track, frame, position, rotation], () => clip.KeyedToModelPose(skeleton, bone, track, frame, position, rotation));
                break;
            }
            case 20:
            {
                var (first, last) = (Frame(), Frame());
                Edit("trimmed", [first, last], () => Ops.Trim(clip, first, last));
                break;
            }
            case 21:
            {
                var speed = Float(3);
                if (OneIn(2)) Edit("at_speed", [speed], () => Ops.Speed(clip, speed));
                else
                {
                    var count = _random.Next(1, 20);
                    Edit("retimed", [count], () => Ops.Retime(clip, count));
                }
                break;
            }
            case 22:
                Edit("reversed", [], () => Ops.Reverse(clip));
                break;
            case 23 or 24:
            {
                var (first, last, length) = (Frame(), Frame(), _random.Next(0, 12));
                Range_("with_range_retimed", [first, last, length], () => Ops.RetimeRange(clip, first, last, length));
                break;
            }
            case 25:
            {
                var (at, count) = (Frame(), _random.Next(0, 6));
                Range_("with_frame_held", [at, count], () => Ops.HoldFrames(clip, at, count));
                break;
            }
            case 26 or 27:
            {
                var first = Frame();
                var last = OneIn(5) ? Frame() : first + _random.Next(3);
                Range_("without_frames", [first, last], () => Ops.RemoveFrames(clip, first, last));
                break;
            }
            case 28:
            {
                var (ground, vertical, turn) = (Float(2), Float(2), Float(2));
                Edit("with_scaled_root_motion", [ground, vertical, turn], () => Ops.ScaleRootMotion(clip, ground, vertical, turn));
                break;
            }
            case 29 or 30:
            {
                var (vertical, turn) = (OneIn(2), !OneIn(3));
                var sources = Ops.RootMotionSourceBones(clip, skeleton);
                var bone = OneIn(6) || sources.Count == 0 ? Bone() : sources[_random.Next(sources.Count)];
                Edit("with_root_motion_of_bone", [bone, vertical, turn], () => Ops.AddRootMotionFromBone(clip, skeleton, bone, vertical, turn));
                break;
            }
            case 31:
            {
                var (forward, sideways, upward, turn, ease) = (Float(3), Float(3), Float(3), Float(400), (BoneOffsetEase)_random.Next(3));
                Edit("with_root_path", [forward, sideways, upward, turn, ease], () => Ops.AddRootMotionPath(clip, forward, sideways, upward, turn, ease));
                break;
            }
            case 32 or 33:
            {
                var tracks = OneIn(2) ? null : new[] { _random.Next(clip.TrackCount), 99 };
                var (first, last, radius, root) = (Frame(), Frame(), _random.Next(0, 6), OneIn(2));
                Ops.SmoothResult result = null;
                Edit("smoothed", [tracks, first, last, radius, root], () => (result = Ops.Smooth(clip, tracks, first, last, radius, root)).Clip, () =>
                {
                    Add(result.LargestTurn, result.LargestMove);
                    return "";
                });
                break;
            }
            case 34:
            {
                var (other, blend) = (_random.Next(_clips.Count), _random.Next(0, 7));
                Edit("spliced", [other, blend], () => Ops.Splice(clip, _clips[other].Clip, blend));
                break;
            }
            case 35:
                Edit("mirrored", [], () => Ops.Mirror(clip, skeleton));
                break;
            case 36:
            {
                var (from, to) = (OneIn(3) ? Bone() : 4, OneIn(3) ? Bone() : 7);
                Edit("with_mirrored_keys", [from, to], () => Ops.MirrorKeys(clip, skeleton, from, to));
                break;
            }
            case 37 or 38:
            {
                var limb = LimbIk.ChainOf(clip, skeleton, OneIn(4) ? Bone() : OneIn(2) ? 5 : 11);
                if (limb is not { } chain) return;
                var (keep, frame, target) = (OneIn(2), Frame(), Vector(OneIn(4) ? 0.1f : 3));
                if (OneIn(2)) Edit("keyed_reach", [chain.End, frame, target, keep], () => LimbIk.KeyedReach(clip, skeleton, chain, frame, target, keep));
                else
                {
                    int[] ranges = [Frame(), Frame()];
                    Array.Sort(ranges);
                    if (ranges[1] < end - 2) ranges = [.. ranges, ranges[1] + 2, end];
                    var blend = _random.Next(0, 4);
                    Edit("planted_at_all", [chain.End, ranges, blend, keep],
                        () => LimbIk.PlantAll(clip, skeleton, chain, ranges.Chunk(2).Select(r => (r[0], r[1])).ToList(), blend, keep));
                }
                break;
            }
            case 39 or 40:
            {
                var (bone, other, first, last, blend) = (OneIn(3) ? Bone() : OneIn(2) ? 5 : 11, Bone(), Frame(), Frame(), _random.Next(0, 4));
                ClipConstraints.Result result = null;
                if (OneIn(2))
                {
                    var (reference, keep) = (Frame(), OneIn(2));
                    Edit("child_of", [bone, other, reference, first, last, blend, keep],
                        () => (result = ClipConstraints.ChildOf(clip, skeleton, bone, other, reference, first, last, blend, keep, "Tied")).Clip, () => $"{result.Layer} {result.Frames}");
                }
                else
                {
                    var offset = Vector();
                    if (OneIn(3)) other = -1;
                    Edit("aim", [bone, other, offset, first, last, blend],
                        () => (result = ClipConstraints.Aim(clip, skeleton, bone, other, offset, first, last, blend, "Aims")).Clip, () => $"{result.Layer} {result.Frames}");
                }
                break;
            }
            case 41:
            {
                var other = 1 - skeletonIndex;
                var template = _random.Next(_clips.Count);
                if (_clips[template].Skeleton != other) return;
                var settings = new RetargetSettings { Scale = 1 + Float(0.5f), RootMotion = OneIn(2), MasterOffset = OneIn(2) ? Vector() : Vector3.Zero, LevelFirstFrame = OneIn(2) };
                EditableClip result = null;
                Edit("retarget", [template, settings.Scale, settings.RootMotion, settings.MasterOffset, settings.LevelFirstFrame], () =>
                {
                    var map = SkeletonRetarget.AutoMap(skeleton, _skeletons[other]);
                    return result = SkeletonRetarget.Retarget(clip, skeleton, _skeletons[other], map, _clips[template].Clip, settings);
                });
                if (result is { FrameCount: <= 40 }) _clips[^1] = (result, other);
                break;
            }
            default:
                Ask(index, clip, skeleton, Time(), Frame(), Track(), Bone());
                break;
        }
    }

    /// <summary>What changes nothing.</summary>
    private void Ask(int index, EditableClip clip, HavokSkeletonData skeleton, float time, int frame, int track, int bone)
    {
        Add(clip.Sample(Math.Max(track, 0), time));
        if (clip.FloatTrackCount > 0) Add(clip.SampleFloat(0, time));
        for (var i = 0; i < clip.Layers.Count; i++)
        {
            Add(clip.LayerWeight(i, track));
            Add(clip.LayerOffsetAt(i, track, time).Rotation);
            Add(clip.LayerOffsetAt(i, track, time).Translation);
        }
        Add(clip.CompositeOffset(track, time).Rotation);
        Add(clip.CompositeOffset(track, time).Translation);
        Add(clip.RootSampleAt(time));
        var root = clip.RootMatrix(time);
        for (var i = 0; i < 16; i++) Add(root[i / 4, i % 4]);
        Add(clip.ModelPose(skeleton, time));
        Add(Ops.LargestRotationStep(clip), clip.Duration);
        Add(ClipConstraints.AimAxis(clip, skeleton, bone, -1, Vector3.One, frame));

        var played = clip.ToPlaybackClip(skeleton);
        Add(played.Duration, played.FrameDuration);
        for (var b = 0; b < skeleton.BoneCount; b++)
            if (played.BoneToTrack[b] >= 0 && played.Sample(played.BoneToTrack[b], time) is var t)
                Add(new HavokTransformData { Translation = t.Translation, Rotation = t.Rotation, Scale = t.Scale });
        var (height, speed) = (Float() + 1, Float(3) + 3);
        var contacts = LimbIk.FindContacts(clip, skeleton, bone, height, speed, 2);
        _lines.Add($"ask {index} {Text(time)} {frame} {track} {bone} {Text(height)} {Text(speed)}\t{string.Join(',', Ops.RootMotionSourceBones(clip, skeleton))}"
            + $"\t{string.Join(',', Ops.MirrorUnpairedBones(clip, skeleton))}\t{string.Join(',', contacts.Select(c => $"{c.First}-{c.Last}"))}\t{(played.RootMotion == null ? "still" : "moves")}");
    }

    #endregion

    #region Others

    private void Names()
    {
        foreach (var name in new[]
        {
            "L_Hand", "R_Hand", "l_x", "r_x", "Hand_L", "Hand_R", "LeftHand", "HandRight", "Head", "L", "L_", "_L", "Bip01 L Thigh", "BIP0012_Spine1", "bip01", "Right.Toe-0", "a b_c-d.e", " left foot ",
            "Leg left", "L.R", "left", "x_y_R", "Bip01L_Hand", "Ärm_L"
        }) _lines.Add($"name {name}\t{Ops.MirrorBoneName(name)}\t{SkeletonRetarget.NameKey(name)}");

        foreach (var (source, target) in new[] { (0, 1), (1, 0), (0, 0) })
            foreach (var manual in new[]
            {
                new Dictionary<string, string>(), new() { ["Spine1"] = "", ["bip01_spine"] = "Spine", ["Extra"] = "weapon", ["R_UpperArm"] = "Extra", ["Pelvis"] = "gone" },
                new() { ["R_Hand"] = "Hand_L", ["L_UpperArm"] = "", ["Hand_L"] = "R_Hand", ["Calf_L"] = "L_Foot" }
            })
            {
                var map = SkeletonRetarget.AutoMap(_skeletons[source], _skeletons[target], manual);
                Add(SkeletonRetarget.AutoScale(_skeletons[source], _skeletons[target], map));
                var template = _clips.FindIndex(2, c => c.Skeleton == target);
                _lines.Add($"map {source} {target} {template}\t{string.Join(';', manual.Select(m => $"{m.Key}={m.Value}"))}\t{string.Join(',', map.SourceOf)}\t{string.Join(',', map.Kind)}"
                    + $"\t{string.Join(',', SkeletonRetarget.UntrackedMatches(map, _clips[template].Clip, _skeletons[target].BoneCount))}"
                    + $"\t{string.Join(',', SkeletonRetarget.MasterBones(_clips[template].Clip, _skeletons[target]))}");
            }
    }

    private void Times()
    {
        TimeMap[] kept = [TimeMap.Identity, TimeMap.Affine(2.5f, -0.3f), null];
        foreach (var text in new[]
        {
            "0:0;1:1", "0:0;0.5:0.25;2:3", "2:3;0:0;0.5:0.25", "0:0", "", "0:0;1:-1", "0:1;0.0000001:5;1:2", "a:1;2:3", "0:1:2;3:4", "1:1;;2:2;", "0:0;1:1;2:2.000001", " 0 : 1 ;1e1:+3", "0:0;1,5:2",
            "-1:0;3:0.1;4:9"
        })
        {
            var map = TimeMap.Parse(text);
            if (map == null)
            {
                _lines.Add($"times {text}\tnothing");
                continue;
            }

            foreach (var time in new[] { -1, 0, 0.3f, 0.5f, 1.75f, 9 }) Add(map.Map(time), map.Unmap(time));
            kept[2] = map;
            var then = kept.Select(k => map.Then(k).ToCommand() + " " + k.Then(map).ToCommand());
            var affine = map.IsAffine(out var scale, out var offset) ? $"{Text(scale)} {Text(offset)}" : "bent";
            _lines.Add($"times {text}\t{map.ToCommand()}\t{(map.IsIdentity ? 1 : 0)}\t{affine}\t{string.Join(' ', then)}");
        }
    }

    private void Turns()
    {
        Vector3[] all = [Vector3.UnitX, Vector3.UnitY, -Vector3.UnitX * 3, new(1, 1e-4f, 0), new(-1, 1e-4f, 0), Vector3.Zero, new(0.2f, -0.7f, 2), new(-0.2f, 0.7f, -2)];
        foreach (var from in all)
            foreach (var to in all)
            {
                var turn = LimbIk.Between(from, to);
                Add(turn);
                Add(EditableClip.TwistAngle(turn, Vector3.UnitY));
                _lines.Add($"turn {Text(from)} {Text(to)}");
            }
    }

    /// <summary>The clips of renderer-animation-data, read, and written again with an edit.</summary>
    private void Files(Fixtures fixtures)
    {
        _numbers.Clear();
        _lines.Clear();
        var folder = Path.Join(fixtures.Directory, "../../../sb-resources/tests/fixtures/animation_data/clips");
        foreach (var path in Directory.GetFiles(folder, "*.hkx.dcx").Order(StringComparer.Ordinal))
        {
            var name = Path.GetFileName(path)[..^".hkx.dcx".Length];
            var game = Enum.Parse<ProjectType>(name.Split('_')[0], true);
            var data = File.ReadAllBytes(path);
            var skeleton = HavokAnimationReader.ReadSkeleton(game, data, null);
            var clip = EditableClip.Read(game, data, null, skeleton);
            _lines.Add($"{name}\t{(clip == null ? "nothing" : Of(clip))}");
            if (clip == null) continue;

            var edited = Ops.Retime(clip, clip.FrameCount + 2).WithKey(0, new BoneOffsetKey(1, Quaternion.Normalize(new Quaternion(0.1f, 0, 0, 1)), Vector3.UnitX));
            foreach (var format in Enum.GetValues<HavokClipFormat>())
            {
                try
                {
                    var written = edited.Write(game, data, null, out var result, format);
                    var hash = 0xcbf29ce484222325;
                    foreach (var b in written) hash = (hash ^ b) * 0x100000001b3;
                    _lines.Add($"write {format}\t{result.Format}\t{written.Length}\t{hash:x16}");
                }
                catch (Exception e)
                {
                    _lines.Add($"write {format}\tfails\t{e.GetType().Name}");
                }
            }
        }
        fixtures.Bytes("editable/files.txt", System.Text.Encoding.UTF8.GetBytes(string.Join('\n', _lines) + "\n"));
        fixtures.Bytes("editable/files.bin", _numbers.ToArray());
    }

    #endregion
}
