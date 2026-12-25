using System.Globalization;
using System.Numerics;
using System.Text;
using Havok;
using SoulsFormats;
using static SoulsFormats.FLVER;
using StudioCore.Renderer;
using StudioCore.Utilities;
using StudioCore.Utilities.Fbx;
using StudioCore.Utilities.Interchange;

namespace Smithbox.Parity.HavokAnimFbx;

/// <summary>
/// Made-up clips written to FBX files and read from them again, one step a line of steps.txt: what is done, its arguments, and what came of it.
/// The numbers of all clips, skeletons and meshes are in numbers.bin, in the order of the lines.
/// </summary>
public sealed class HavokAnimFbx : IFixtureGenerator
{
    public string Crate => "ed-animation";

    private readonly Random _random = new(7);
    private readonly List<byte> _numbers = [];
    private readonly List<string> _lines = [];
    private readonly List<HavokSkeletonData> _skeletons = [];
    private readonly List<(EditableClip Clip, int Skeleton)> _clips = [];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;

        // Spine comes before its parent. The second one has bones below scaled ones, and the third one is of another character
        (string, int)[] body = [("Master", -1), ("Spine", 2), ("Pelvis", 0), ("L_Hand", 1), ("R Hand", 1), ("Weapon", -1)];
        Skeleton(false, body);
        Skeleton(true, body);
        Skeleton(false, ("Bip01", -1), ("Bip01 Pelvis", 0), ("bip01_spine", 1), ("Hand_L", 2), ("Weapon", 0), ("Tip_end", 3), ("Extra", 2));

        Clip(0, 6, Range(6), 2, true);
        Clip(0, 4, [2, 0, 1, -1, 90], 0, false);
        Clip(0, 5, Range(6), 1, true, HavokBlendMode.AdditiveChildSpace);
        Clip(0, 3, [], 1, false, HavokBlendMode.AdditiveParentSpace);
        Clip(1, 5, Range(6), 2, true);
        Clip(2, 4, Range(7), 1, true);
        Clip(2, 1, [0, 1, 2], 0, false);

        for (var s = 0; s < _skeletons.Count; s++) Joints(s);
        for (var c = 0; c < _clips.Count; c++) Export(c);
        for (var i = 0; i < 90; i++) Import();
        for (var c = 0; c < _clips.Count; c++) Own(c, c % 2 == 0 ? InterchangeHandedness.FlipX : InterchangeHandedness.FlipZ);
        for (var i = 0; i < 45; i++) Retarget();
        foreach (var version in new[] { 0x2000C, 0x20014, 0x2001A }) Meshes(fixtures, version);

        fixtures.Bytes("fbx/steps.txt", Encoding.UTF8.GetBytes(string.Join('\n', _lines) + "\n"));
        fixtures.Bytes("fbx/numbers.bin", _numbers.ToArray());
    }

    #region Numbers

    private static short[] Range(int count) => Enumerable.Range(0, count).Select(i => (short)i).ToArray();

    private float Float(float size = 1) => (float)(_random.NextDouble() * 2 - 1) * size;

    private Vector3 Vector(float size = 1) => new(Float(size), Float(size), Float(size));

    private Quaternion Rotation(float size = 1) => Quaternion.Normalize(new Quaternion(Float(size), Float(size), Float(size), 1 - size * 0.5f + Float(0.5f)));

    private bool OneIn(int count) => _random.Next(count) == 0;

    private T Any<T>(params T[] values) => values[_random.Next(values.Length)];

    private void Add(params float[] values)
    {
        foreach (var value in values) _numbers.AddRange(BitConverter.GetBytes(value));
    }

    private void Add(Vector3 v) => Add(v.X, v.Y, v.Z);

    private void Add(Vector4 v) => Add(v.X, v.Y, v.Z, v.W);

    private void Add(Vector3 translation, Quaternion rotation, Vector3 scale)
    {
        Add(translation);
        Add(rotation.X, rotation.Y, rotation.Z, rotation.W);
        Add(scale);
    }

    private void Add(HavokTransformData t) => Add(t.Translation, t.Rotation, t.Scale);

    private void Add(InterchangeTransform t) => Add(t.Translation, t.Rotation, t.Scale);

    #endregion

    #region Clips

    private string Of(HavokSkeletonData skeleton)
    {
        foreach (var pose in skeleton.ReferencePose) Add(pose);
        Add(skeleton.ReferenceFloats);
        return $"{string.Join(',', skeleton.FloatSlots)}\t" + string.Join('\t', skeleton.Names.Zip(skeleton.Parents, (n, p) => $"{n}/{p}"));
    }

    private string Of(EditableClip c)
    {
        foreach (var frame in c.Frames)
            foreach (var transform in frame) Add(transform);
        foreach (var floats in c.Floats) Add(floats);
        foreach (var sample in c.RootMotion ?? []) Add(sample);
        Add(c.FrameDuration);
        Add(c.Up);
        Add(c.Forward);
        return $"{c.FrameCount}/{c.TrackCount}/{c.FloatTrackCount}/{(c.RootMotion == null ? "still" : "moves")}/{c.BlendMode}/"
            + $"{string.Join(',', c.TrackToBone)}/{string.Join(',', c.FloatTrackToSlot)}";
    }

    private void Skeleton(bool isScaled, params (string Name, int Parent)[] bones)
    {
        var skeleton = new HavokSkeletonData
        {
            Name = "body", Names = bones.Select(b => b.Name).ToArray(), Parents = bones.Select(b => (short)b.Parent).ToArray(),
            ReferencePose = bones.Select((_, i) => new HavokTransformData
            {
                Translation = Vector(0.3f) + new Vector3(0, i == 0 ? 0 : 0.6f, 0), Rotation = Rotation(0.5f),
                Scale = isScaled && i is 0 or 2 ? Vector3.One + Vector(0.4f) : Vector3.One
            }).ToArray(),
            FloatSlots = ["Blink", "Mouth"], ReferenceFloats = [0.75f, -2]
        };
        _skeletons.Add(skeleton);
        _lines.Add($"skeleton\t{Of(skeleton)}");
    }

    private void Clip(int skeleton, int frames, short[] tracks, int floats, bool moves, HavokBlendMode mode = HavokBlendMode.Normal)
    {
        var bones = _skeletons[skeleton];
        var count = tracks.Length == 0 ? 5 : tracks.Length;
        var clip = new EditableClip
        {
            TrackCount = count, FloatTrackCount = floats, BlendMode = mode, TrackToBone = tracks, FloatTrackToSlot = floats == 2 ? [1, 0] : [],
            FrameDuration = skeleton == 2 ? 1f / 60 : 1f / 30, Frames = new HavokTransformData[frames][],
            Floats = Enumerable.Range(0, frames).Select(_ => Enumerable.Range(0, floats).Select(_ => Float()).ToArray()).ToArray()
        };
        for (var f = 0; f < frames; f++)
        {
            clip.Frames[f] = Enumerable.Range(0, count).Select(t =>
            {
                var bone = tracks.Length == 0 ? t : tracks[t];
                var rest = bone >= 0 && bone < bones.BoneCount ? bones.ReferencePose[bone] : new HavokTransformData { Rotation = Quaternion.Identity, Scale = Vector3.One };
                // The third track stands still
                return t == 2 ? rest : new HavokTransformData
                {
                    Translation = rest.Translation + Vector(0.1f), Rotation = Quaternion.Normalize(Rotation(0.6f) * rest.Rotation),
                    Scale = OneIn(9) ? rest.Scale * 1.1f : rest.Scale
                };
            }).ToArray();
        }

        if (moves)
        {
            var (move, turn) = (Vector(0.1f), Float(0.7f));
            clip.RootMotion = Enumerable.Range(0, frames).Select(f => new Vector4(move * f, turn * f)).ToArray();
        }

        _clips.Add((clip, skeleton));
        _lines.Add($"clip {skeleton}\t{Of(clip)}");
    }

    #endregion

    #region Steps

    private void Joints(int index)
    {
        var skeleton = HavokInterchange.Skeleton(_skeletons[index]);
        foreach (var joint in skeleton.Joints) Add(joint.Rest);
        _lines.Add($"joints {index}\t{skeleton.Name}\t" + string.Join('\t', skeleton.Joints.Select(j => $"{j.Name}/{j.Parent}")));
    }

    private InterchangeClip Exported(int index, List<string> notes) =>
        HavokInterchange.Clip(_clips[index].Clip, _skeletons[_clips[index].Skeleton], $"clip{index}", notes);

    private void Export(int index)
    {
        List<string> notes = [];
        var clip = Exported(index, notes);
        foreach (var track in clip.Tracks)
            foreach (var transform in track ?? []) Add(transform);
        foreach (var transform in clip.RootMotion ?? []) Add(transform);
        foreach (var (_, values) in clip.Floats) Add(values);
        Add((float)clip.FrameRate);
        _lines.Add($"export {index}\t{clip.Name}\t{clip.FrameCount}\t{string.Join(',', clip.Tracks.Select(t => t == null ? "-" : "x"))}\t{clip.RootMotion != null}\t"
            + $"{string.Join(',', clip.Floats.Keys)}\t{clip.Comment}\t{string.Join("; ", notes)}");
    }

    private FbxImportedTake Take(int source, InterchangeHandedness handedness, bool hasNode, string node, float duration)
    {
        var settings = new FbxExportSettings { Handedness = handedness, RootMotionNode = hasNode };
        var document = FbxAnimationExport.Build(HavokInterchange.Skeleton(_skeletons[_clips[source].Skeleton]), Exported(source, []), settings, out _);
        var scene = FbxScene.Read(FbxDocument.Read(document.Write()));
        return FbxAnimationImport.Sample(scene, new FbxImportSettings { Handedness = handedness, FrameRate = 1.0 / duration, RootMotionNode = node });
    }

    private static string Of(HavokInterchange.ImportReport r) =>
        $"{r.Tracks} {r.Matched} {r.MatchedStill} {r.FileJointsUnused} {r.Frames} {r.RootMotionFromFile} {r.FloatTracksFromFile} [{r.RootMotionFromBone}]\t"
        + $"{string.Join(',', r.Unmatched)}\t{string.Join("; ", r.Notes)}";

    private void Step(string name, Func<HavokInterchange.ImportReport, EditableClip> make)
    {
        var report = new HavokInterchange.ImportReport();
        try
        {
            var clip = make(report);
            _lines.Add($"{name}\t{Of(report)}\t{Of(clip)}");
        }
        catch (Exception)
        {
            _lines.Add($"{name}\tfails");
        }
    }

    private void Import()
    {
        var (source, template) = (_random.Next(_clips.Count), OneIn(4) ? _random.Next(_clips.Count) : _random.Next(5));
        var (handedness, hasNode) = (Any(InterchangeHandedness.FlipZ, InterchangeHandedness.FlipX), !OneIn(3));
        var (motion, missing) = (Any(Enum.GetValues<ImportRootMotion>()), Any(Enum.GetValues<ImportMissingBones>()));
        var bone = motion == ImportRootMotion.FromBone ? Any(null, "Pelvis", "Master", "Nobody") : null;
        var node = motion == ImportRootMotion.FromBone ? "" : FbxAnimationExport.RootMotionNodeName;
        var (clip, skeleton) = _clips[template];
        Step($"import {source} {template} {handedness} {(hasNode ? "node" : "no-node")} {motion} {missing} {bone ?? "-"}", report =>
            HavokInterchange.FromImport(clip, _skeletons[skeleton], Take(source, handedness, hasNode, node, clip.FrameDuration), motion, missing, report, bone));
    }

    private void Own(int source, InterchangeHandedness handedness)
    {
        var (skeleton, clip) = HavokInterchange.SourceFromImport(Take(source, handedness, true, FbxAnimationExport.RootMotionNodeName, 1f / 30))!.Value;
        _lines.Add($"own {source} {handedness}\t{Of(skeleton)}\t{Of(clip)}");
    }

    private void Retarget()
    {
        var (source, template) = (_random.Next(_clips.Count), _random.Next(_clips.Count));
        var (handedness, hasNode) = (Any(InterchangeHandedness.FlipZ, InterchangeHandedness.FlipX), !OneIn(3));
        var motion = Any(Enum.GetValues<ImportRootMotion>());
        var bone = motion == ImportRootMotion.FromBone ? Any(null, "Pelvis", "Bip01") : null;
        var node = motion == ImportRootMotion.FromBone ? "" : FbxAnimationExport.RootMotionNodeName;
        var (clip, skeleton) = _clips[template];
        var level = OneIn(3);
        Step($"retarget {source} {template} {handedness} {(hasNode ? "node" : "no-node")} {motion} {level} {bone ?? "-"}", report =>
        {
            var target = _skeletons[skeleton];
            var (own, ownClip) = HavokInterchange.SourceFromImport(Take(source, handedness, hasNode, node, clip.FrameDuration))!.Value;
            var map = SkeletonRetarget.AutoMap(own, target, new Dictionary<string, string>());
            var settings = new RetargetSettings { Scale = SkeletonRetarget.AutoScale(own, target, map), MasterOffset = new Vector3(0, 0.25f, 0), LevelFirstFrame = level };
            return HavokInterchange.RetargetImport(clip, target, own, ownClip, map, settings, motion, report, bone);
        });
    }

    #endregion

    #region Meshes

    private static FLVER.LayoutMember Member(LayoutType type, LayoutSemantic semantic) => new(type, semantic, 0, 0);

    private void Meshes(Fixtures fixtures, int version)
    {
        FLVER.Node Node(string name, short parent) => new()
        {
            Name = name, ParentIndex = parent, Translation = Vector(), Rotation = Vector(2e-4f), Scale = OneIn(3) ? Vector3.One : Vector3.One + Vector(0.3f)
        };
        FLVER.Vertex Vertex()
        {
            var vertex = new FLVER.Vertex { Position = Vector(2), Normal = OneIn(5) ? Vector3.Zero : Vector3.Normalize(Vector()), NormalW = _random.Next(9) };
            for (var i = 0; i < 4; i++)
            {
                vertex.BoneIndices[i] = _random.Next(6);
                vertex.BoneWeights[i] = OneIn(3) ? 0 : _random.Next(255) / 255f;
            }

            vertex.UVs.Add(new Vector3(_random.Next(64) / 64f, _random.Next(64) / 64f, 0));
            return vertex;
        }

        var model = new FLVER2
        {
            Header = new() { Version = version, Unicode = true },
            Nodes = [Node("Master", -1), Node("Pelvis", 0), Node("Cloth", 1), Node("Spine", 1), Node("Alone", -1), Node("Tassel", 2), Node("L_Hand", 3), Node("Pelvis", 0)],
            Materials = [new() { Name = "Skin", MTD = "a.mtd" }, new() { Name = "Cloth", MTD = "b.mtd" }],
            BufferLayouts =
            [
                [
                    Member(LayoutType.Float3, LayoutSemantic.Position), Member(LayoutType.Float4, LayoutSemantic.Normal), Member(LayoutType.UByte4, LayoutSemantic.BoneIndices),
                    Member(LayoutType.UByte4Norm, LayoutSemantic.BoneWeights), Member(LayoutType.Float2, LayoutSemantic.UV)
                ],
                [Member(LayoutType.Float3, LayoutSemantic.Position), Member(LayoutType.Float4, LayoutSemantic.Normal)],
                [Member(LayoutType.Float3, LayoutSemantic.Position), Member(LayoutType.Float3, LayoutSemantic.Normal), Member(LayoutType.Float2, LayoutSemantic.UV)]
            ],
            Skeletons = version >= 0x2001A ? new() : null
        };
        for (var i = 0; i < 6; i++)
        {
            var isStrip = i % 2 == 0;
            FLVER2.FaceSet Faces(FLVER2.FaceSet.FSFlags flags, List<int> indices) => new(flags, isStrip, true, 0, indices);
            List<int> all = isStrip ? [0, 1, 2, 3, 0xFFFF, 4, 5, 0, 0, 1, 2] : [0, 1, 2, 2, 1, 3, 4, 4, 5, 5, 0, 3];
            model.Meshes.Add(new()
            {
                UseBoneWeights = i is 0 or 3, MaterialIndex = i % 3, NodeIndex = i, BoneIndices = [2, 5, 0, 3, 1, 4], BoundingBox = version >= 0x20014 ? new() : null,
                FaceSets = i switch
                {
                    1 => [Faces(FLVER2.FaceSet.FSFlags.LodLevel1, [0, 1, 2]), Faces(FLVER2.FaceSet.FSFlags.None, all)],
                    3 => [Faces(FLVER2.FaceSet.FSFlags.LodLevel2, all), Faces(FLVER2.FaceSet.FSFlags.LodLevel1, [0, 1, 2])],
                    4 => [Faces(FLVER2.FaceSet.FSFlags.None, [0, 0, 0])],
                    _ => [Faces(FLVER2.FaceSet.FSFlags.None, all)]
                },
                VertexBuffers = [new(i is 0 or 3 ? 0 : i == 5 ? 2 : 1)], Vertices = Enumerable.Range(0, 6).Select(_ => Vertex()).ToList()
            });
        }

        var file = model.Write();
        fixtures.Bytes($"fbx/model_{version:x}.flver", file);
        var report = new FlverInterchange.Report();
        var meshes = FlverInterchange.Meshes(FLVER2.Read(file), "c0000", _skeletons[0], report);
        foreach (var mesh in meshes)
        {
            for (var v = 0; v < mesh.VertexCount; v++)
            {
                Add(mesh.Positions[v]);
                Add(mesh.Normals[v]);
                Add(mesh.Weights[(4 * v)..(4 * v + 4)]);
                if (mesh.UVs != null) Add(mesh.UVs[v].X, mesh.UVs[v].Y);
            }

            foreach (var bind in mesh.JointBind.Where(b => b != null).Select(b => b!.Value))
                for (var i = 0; i < 16; i++) Add(bind[i / 4, i % 4]);
        }

        Add(report.WorstBindGap);
        _lines.Add($"mesh {version:x}\t{string.Join(',', report.NodesNotInSkeleton)}\t" + string.Join('\t', meshes.Select(m =>
            $"{m.Name}/{m.Material}/{m.VertexCount}/{m.UVs != null}/{string.Join(',', m.Triangles)}/{string.Join(',', m.Joints)}/{string.Join(',', m.JointBind.Select(b => b != null ? 1 : 0))}")));
    }

    #endregion
}
