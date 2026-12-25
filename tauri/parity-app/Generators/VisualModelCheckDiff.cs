using SoulsFormats;
using StudioCore.Editors.ModelEditor;
using System.Collections;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using static SoulsFormats.FLVER;

namespace Smithbox.Parity.VisualModelCheckDiffFixtures;

/// <summary>
/// A small model with random changes: how FlverDiff compares each with the model as it was, and what ModelCheckRules finds in it.
/// The changes are plain: nothing that refers to a moved object is kept right.
/// </summary>
public sealed class VisualModelCheckDiff : IFixtureGenerator
{
    public string Crate => "ed-model";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var models = new List<object>();
        foreach (var version in new[] { 0x2000C, 0x20014, 0x2001A })
        {
            var data = Model(version).Write();
            var cases = new List<object>();
            for (var seed = 0; seed < 50; seed++)
                cases.Add(Case(data, new Random(version + seed)));
            models.Add(new { Model = Convert.ToBase64String(data), Cases = cases });
        }
        fixtures.Json("check_diff.json", models);
    }

    private static object Case(byte[] data, Random random)
    {
        var (vanilla, current) = (FLVER2.Read(data), FLVER2.Read(data));
        var steps = new List<object>();
        for (var count = random.Next(5); count >= 0; count--)
            steps.Add(Change(current, FLVER2.Read(data), random));

        var diff = FlverDiff.Build(current, vanilla);
        var objects = new List<object>();
        foreach (var (list, others) in Lists(current).Zip(Lists(vanilla)))
        {
            foreach (var one in list)
            {
                var pair = diff.Pairs[one];
                objects.Add(new { Pair = pair == null ? -1 : others.IndexOf(pair), Fields = Fields(diff.Compare(one)) });
            }
        }
        var removed = diff.Removed.Select(one =>
        {
            var kind = Lists(vanilla).FindIndex(list => list.Contains(one));
            return new[] { kind, Lists(vanilla)[kind].IndexOf(one) };
        });
        // What the geometry of the game would become, by the bones and layouts it has then
        var geometry = current.Meshes.Select(mesh =>
        {
            var copy = diff.CopyVanillaGeometry(mesh, out var missing);
            return copy == null
                ? missing
                : $"{string.Join(',', copy.BoneIndices)}|{string.Join(',', copy.VertexBuffers.Select(b => b.LayoutIndex))}|"
                  + string.Join(' ', copy.Vertices.Select(v => $"{v.BoneIndices[0]},{v.BoneIndices[1]},{v.BoneIndices[2]},{v.BoneIndices[3]},{v.NormalW}"));
        });
        string[] Check(bool isFlver0) => ModelCheckRules.Run(current, isFlver0)
            .Select(f => $"{f.Severity} {(f.Target is FLVER2.SkeletonSet ? "SkeletonSet" : $"{f.Target?.GetType().Name ?? "Model"} {f.TargetIndex}")}: {f.Kind} {f.Field} {f.Value} {f.Limit} {f.Count}")
            .ToArray();
        return new
        {
            Steps = steps, Objects = objects, Removed = removed.ToArray(), Model = Fields(diff.CompareModel()),
            Geometry = geometry.ToArray(), Check = Check(false), CheckFlver0 = Check(true)
        };
    }

    private static List<IList> Lists(FLVER2 flver) => [flver.Materials, flver.Nodes, flver.Dummies, flver.Meshes];

    // `Dynamic` is `UseBoneWeights` as a number, which the port has once
    private static string[] Fields(List<FlverFieldDiff> fields) => fields
        .Where(field => field.Path != "Dynamic")
        .Select(field => $"{field.Path.Replace("Header.", "")}: {Text(field.Current)} -> {Text(field.Vanilla)}")
        .ToArray();

    private static string Text(object value) => value switch
    {
        null => "none",
        // A summary, or a number in place of a name
        string text => text.StartsWith('#') || text.Contains(" vertices, ") ? text : $"\"{text}\"",
        IList list => $"[{string.Join(", ", list.Cast<object>().Take(8).Select(Text))}{(list.Count > 8 ? $", … ({list.Count})" : "")}]",
        // Several flags have no name in the port
        Node.NodeFlags flags when !Enum.IsDefined(flags) => $"{(int)flags}",
        _ => ModelVanillaCompare.Format(value)
    };

    private static object Change(FLVER2 flver, FLVER2 fresh, Random random)
    {
        var kind = random.Next(4);
        var list = Lists(flver)[kind];
        var index = random.Next(list.Count);
        switch (random.Next(9))
        {
            case 0 when list.Count > 1:
                list.RemoveAt(index);
                return new { Op = "Remove", Kind = kind, Index = index, To = 0, Path = "", Value = (object)0 };
            case 1:
            {
                var to = random.Next(list.Count);
                var one = list[index];
                list.RemoveAt(index);
                list.Insert(to, one);
                return new { Op = "Move", Kind = kind, Index = index, To = to, Path = "", Value = (object)0 };
            }
            case 2:
                // One of the game's, again
                index = random.Next(Lists(fresh)[kind].Count);
                list.Insert(0, Lists(fresh)[kind][index]);
                return new { Op = "Copy", Kind = kind, Index = index, To = 0, Path = "", Value = (object)0 };
            case 3:
            {
                // Vertices, which have no properties
                var mesh = random.Next(flver.Meshes.Count);
                var vertices = flver.Meshes[mesh].Vertices;
                if (vertices.Count == 0)
                    goto default;
                var (at, value) = (random.Next(vertices.Count), Index(random));
                var name = random.Next(3) switch { 0 => "BoneIndex", 1 => "NormalW", _ => "X" };
                switch (name)
                {
                    case "BoneIndex":
                        var bones = vertices[at].BoneIndices;
                        bones[1] = value;
                        vertices[at].BoneIndices = bones;
                        break;
                    case "NormalW": vertices[at].NormalW = value; break;
                    default: vertices[at].Position = vertices[at].Position with { X = value }; break;
                }
                return new { Op = "Vertex", Kind = 3, Index = mesh, To = at, Path = name, Value = (object)value };
            }
            case 4:
            {
                var mesh = random.Next(flver.Meshes.Count);
                var value = Index(random);
                var name = new[] { "NoSkeletons", "SkeletonNode", "SkeletonLink", "NoBuffers", "NoVertices", "ManyBones", "Header" }[random.Next(7)];
                if (flver.Skeletons == null && name.StartsWith("Skeleton"))
                    name = "NoSkeletons";
                switch (name)
                {
                    case "NoSkeletons": flver.Skeletons = null; break;
                    case "SkeletonNode": flver.Skeletons.AllSkeletons[0].NodeIndex = value; break;
                    case "SkeletonLink": flver.Skeletons.BaseSkeleton[1].NextSiblingIndex = (short)value; break;
                    case "NoBuffers": flver.Meshes[mesh].VertexBuffers.Clear(); break;
                    case "NoVertices": flver.Meshes[mesh].Vertices.Clear(); break;
                    case "ManyBones": flver.Meshes[mesh].BoneIndices = [.. Enumerable.Repeat(1, 29)]; break;
                    default: flver.Header.BoundingBoxMin = flver.Header.BoundingBoxMin with { X = value }; break;
                }
                return new { Op = name, Kind = 3, Index = mesh, To = 0, Path = "", Value = (object)value };
            }
            default:
            {
                string[][] paths =
                [
                    ["Name", "MTD", "Textures[0].Path", "GXIndex", "Textures[1].TilingTypeU"],
                    ["Name", "ParentIndex", "FirstChildIndex", "NextSiblingIndex", "PreviousSiblingIndex", "Translation", "Flags"],
                    ["ReferenceID", "ParentBoneIndex", "AttachBoneIndex", "Position", "UseUpwardVector"],
                    ["UseBoneWeights", "MaterialIndex", "NodeIndex", "BoneIndices[1]", "VertexBuffers[0].LayoutIndex", "FaceSets[0].Indices[2]", "FaceSets[0].CullBackfaces"]
                ];
                var path = paths[kind][random.Next(paths[kind].Length)];
                var value = Set(list[index], path, random);
                return new { Op = "Set", Kind = kind, Index = index, To = 0, Path = path, Value = value };
            }
        }
    }

    private static int Index(Random random) => new[] { -1, 0, 1, 2, 3, 4, 5, 6, 7, 40, 200 }[random.Next(11)];

    /// <summary>Gives a field another value, and says which: a number, a text, or the first part of a vector</summary>
    private static object Set(object owner, string path, Random random)
    {
        var steps = path.Split('.');
        foreach (var step in steps[..^1])
            owner = Get(owner, step);
        var (name, item) = Split(steps[^1]);
        var property = owner.GetType().GetProperty(name);
        var number = Index(random);
        if (item >= 0)
        {
            var list = (IList)property.GetValue(owner);
            if (item < list.Count)
                list[item] = number;
            return number;
        }
        switch (property.GetValue(owner))
        {
            case string:
                var text = new[] { "mat_0", "Hand", "Neck", "Master", "" }[random.Next(5)];
                property.SetValue(owner, text);
                return text;
            case Vector3 vector: property.SetValue(owner, vector with { X = number }); return number;
            case bool: property.SetValue(owner, number % 2 == 0); return number % 2 == 0;
            case Enum: number = Math.Abs(number) % 6; property.SetValue(owner, Enum.ToObject(property.PropertyType, number)); return number;
            default: property.SetValue(owner, Convert.ChangeType(number, property.PropertyType)); return number;
        }
    }

    private static object Get(object owner, string step)
    {
        var (name, item) = Split(step);
        var value = owner.GetType().GetProperty(name).GetValue(owner);
        return item < 0 ? value : ((IList)value)[item];
    }

    private static (string, int) Split(string step)
    {
        var parts = step.TrimEnd(']').Split('[');
        return (parts[0], parts.Length > 1 ? int.Parse(parts[1]) : -1);
    }

    private static FLVER2 Model(int version)
    {
        var flver = new FLVER2();
        flver.Header.Version = version;
        foreach (var name in new[] { "mat_0", "mat_1", "mat_0", "mat_2" })
        {
            var material = new FLVER2.Material { Name = name, MTD = $"N:\\{flver.Materials.Count}.mtd", GXIndex = -1 };
            material.Textures.Add(new FLVER2.Texture { ParamName = "g_Diffuse", Path = "a.tif" });
            material.Textures.Add(new FLVER2.Texture { ParamName = "g_Bumpmap", Path = "b.tif" });
            flver.Materials.Add(material);
        }
        // By parent, first child, next and previous
        foreach (var (name, links) in new (string, short[])[]
        {
            ("Master", [-1, 1, 6, -1]), ("Pelvis", [0, 2, 4, -1]), ("Spine", [1, 3, 5, -1]), ("Hand", [2, -1, -1, -1]),
            ("Body", [0, -1, -1, 1]), ("Hand", [1, -1, -1, 2]), ("Unused", [-1, -1, -1, 0])
        })
        {
            flver.Nodes.Add(new Node
            {
                Name = name, ParentIndex = links[0], FirstChildIndex = links[1], NextSiblingIndex = links[2],
                PreviousSiblingIndex = links[3], Translation = new Vector3(flver.Nodes.Count, 0, 0), Scale = Vector3.One
            });
        }
        foreach (var (id, parent, attach) in new (short, short, short)[] { (100, 0, 3), (101, 0, -1), (100, 2, 2), (100, 0, 3), (7, 9, 1) })
        {
            flver.Dummies.Add(new Dummy
            {
                ReferenceID = id, ParentBoneIndex = parent, AttachBoneIndex = attach, Position = new Vector3(id, attach, 0),
                Forward = Vector3.UnitX, Upward = Vector3.UnitY
            });
        }
        LayoutMember[] start = [new(LayoutType.Float3, LayoutSemantic.Position), new(LayoutType.UByte4, LayoutSemantic.Normal)];
        var skinned = new FLVER2.BufferLayout();
        skinned.AddRange(start);
        skinned.Add(new(LayoutType.UByte4, LayoutSemantic.BoneIndices));
        skinned.Add(new(LayoutType.UByte4Norm, LayoutSemantic.BoneWeights));
        var rigid = new FLVER2.BufferLayout();
        rigid.AddRange(start);
        flver.BufferLayouts.AddRange([skinned, rigid]);
        foreach (var (layout, material, node, count) in new[] { (0, 0, 4, 3), (1, 1, 9, 3), (1, 2, 4, 3), (0, 3, 1, 4), (1, 1, 9, 3) })
        {
            var mesh = new FLVER2.Mesh
            {
                UseBoneWeights = layout == 0, MaterialIndex = material, NodeIndex = node, BoneIndices = [1, 2, 3, 6],
                BoundingBox = new FLVER2.Mesh.BoundingBoxes { Min = Vector3.Zero, Max = Vector3.One }
            };
            mesh.VertexBuffers.Add(new FLVER2.VertexBuffer(layout));
            for (var i = 0; i < count; i++)
            {
                var vertex = new Vertex { Position = new Vector3(i, material, 0), Normal = Vector3.UnitZ, NormalW = 3 };
                vertex.BoneIndices = new VertexBoneIndices { [0] = i, [1] = 1, [2] = 0, [3] = 0 };
                vertex.BoneWeights = new VertexBoneWeights { [0] = 0.6f, [1] = 0.4f };
                mesh.Vertices.Add(vertex);
            }
            mesh.FaceSets.Add(new FLVER2.FaceSet { Indices = [.. Enumerable.Range(0, count)] });
            flver.Meshes.Add(mesh);
        }
        flver.Skeletons = new FLVER2.SkeletonSet();
        foreach (var node in new[] { 1, 2, 3 })
            flver.Skeletons.BaseSkeleton.Add(new FLVER2.SkeletonSet.Bone(node) { ParentIndex = (short)(node - 2) });
        flver.Skeletons.AllSkeletons.Add(new FLVER2.SkeletonSet.Bone(5));
        return flver;
    }
}
