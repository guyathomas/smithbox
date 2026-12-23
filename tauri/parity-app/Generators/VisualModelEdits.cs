using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MapEditor;
using StudioCore.Editors.ModelEditor;
using StudioCore.Renderer;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using static SoulsFormats.FLVER;

namespace Smithbox.Parity.VisualModelEditsFixtures;

/// <summary>
/// Small random models, and what the actions of the Model Editor make of them: the references by index
/// (ModelIndexRemapper), moved meshes (MeshTransformAction), and the poses and drags of nodes, dummies and meshes
/// (ModelEntity). Whole models are compared, as lists of numbers; see <see cref="Words"/>.
/// </summary>
public sealed class VisualModelEdits : IFixtureGenerator
{
    public string Crate => "ed-model";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        // Without a constructor it has the OpenGL backend, for which nothing is drawn
        StudioCore.Smithbox.Instance = (StudioCore.Smithbox)RuntimeHelpers.GetUninitializedObject(typeof(StudioCore.Smithbox));

        fixtures.Json("model_edits/remapper.json", Remapper.All());
        fixtures.Json("model_edits/mesh_transform.json", MeshTransform.All());
        fixtures.Json("model_edits/pose.json", Poses.All());
    }
}

/// <summary>A model as a list of 32 bit numbers, in an order the test knows. Names are written as the number in them.</summary>
internal sealed class Words : List<uint>
{
    public Words(FLVER2 flver)
    {
        Add(flver.Header.Version);
        Add(flver.Header.BoundingBoxMin, flver.Header.BoundingBoxMax);

        Add(flver.Materials.Count);
        foreach (var material in flver.Materials)
            AddName(material.Name);

        Add(flver.Nodes.Count);
        foreach (var node in flver.Nodes)
        {
            AddName(node.Name);
            Add(node.ParentIndex, node.FirstChildIndex, node.NextSiblingIndex, node.PreviousSiblingIndex, (int)node.Flags);
            Add(node.Translation, node.Rotation, node.Scale);
        }

        Add(flver.Dummies.Count);
        foreach (var dummy in flver.Dummies)
        {
            Add(dummy.ReferenceID, dummy.ParentBoneIndex, dummy.AttachBoneIndex);
            Add(dummy.Position, dummy.Forward, dummy.Upward);
        }

        Add(flver.BufferLayouts.Count);
        foreach (var layout in flver.BufferLayouts)
        {
            Add(layout.Count);
            foreach (var member in layout)
                Add((int)member.Type, (int)member.Semantic);
        }

        Add(flver.Meshes.Count);
        foreach (var mesh in flver.Meshes)
        {
            Add(mesh.Dynamic, mesh.MaterialIndex, mesh.NodeIndex, mesh.BoneIndices.Count);
            Add(mesh.BoneIndices.ToArray());
            Add(mesh.VertexBuffers.Count);
            Add(mesh.VertexBuffers.Select(b => b.LayoutIndex).ToArray());
            Add(mesh.BoundingBox == null ? 0 : 1);
            if (mesh.BoundingBox != null)
                Add(mesh.BoundingBox.Min, mesh.BoundingBox.Max, mesh.BoundingBox.Unk);
            Add(mesh.Vertices.Count);
            foreach (var vertex in mesh.Vertices)
            {
                Add(vertex.Position, vertex.Normal);
                Add(vertex.NormalW);
                for (var i = 0; i < 4; i++)
                    Add(vertex.BoneIndices[i]);
                for (var i = 0; i < 4; i++)
                    Add(BitConverter.SingleToUInt32Bits(vertex.BoneWeights[i]));
                Add(vertex.Tangents.Count);
                foreach (var tangent in vertex.Tangents.Append(vertex.Bitangent))
                {
                    Add(new Vector3(tangent.X, tangent.Y, tangent.Z));
                    Add(BitConverter.SingleToUInt32Bits(tangent.W));
                }
            }
        }

        Add(flver.Skeletons == null ? 0 : 1);
        foreach (var skeleton in flver.Skeletons == null ? [] : new[] { flver.Skeletons.BaseSkeleton, flver.Skeletons.AllSkeletons })
        {
            Add(skeleton.Count);
            Add(skeleton.Select(b => b.NodeIndex).ToArray());
        }
    }

    private void Add(params int[] values) => AddRange(values.Select(v => (uint)v));

    private void Add(params Vector3[] values) =>
        AddRange(values.SelectMany(v => new[] { v.X, v.Y, v.Z }).Select(BitConverter.SingleToUInt32Bits));

    private void AddName(string name) => Add(name == "" ? -1 : int.Parse(name[4..]));

    public string Text => ToText(this);

    public static string ToText(IEnumerable<uint> words) => Convert.ToBase64String(words.SelectMany(BitConverter.GetBytes).ToArray());

    /// <summary>What turns a list of the same length into this one: a bit for each number that differs, and those numbers.</summary>
    public object ChangesFrom(Words before)
    {
        if (before.Count != Count)
            throw new InvalidOperationException("The models have different shapes");
        var mask = new byte[(Count + 7) / 8];
        var values = new List<uint>();
        for (var i = 0; i < Count; i++)
        {
            if (this[i] == before[i])
                continue;
            mask[i / 8] |= (byte)(1 << (i % 8));
            values.Add(this[i]);
        }
        return new { Mask = Convert.ToBase64String(mask), Values = ToText(values) };
    }

    public void Expect(Words other, string what)
    {
        if (!this.SequenceEqual(other))
            throw new InvalidOperationException($"{what} doesn't give the same model");
    }
}

/// <summary>Random models. All of one seed are the same.</summary>
internal sealed class Models(int seed)
{
    public readonly Random Random = new(seed);

    public int Version = 0x20014;
    public int Nodes = 7;
    public int Meshes = 4;
    public int Vertices = 7;
    /// <summary>Links and indices that are wrong, missing or go round in circles</summary>
    public bool Damaged;
    public bool Rotated;
    /// <summary>Also of zero, but not in turned nodes: what such a node does to those in it is nothing but rounding</summary>
    public bool OddScales;
    public bool OddNumbers;

    public float Number(float size = 5) => (Random.NextSingle() * 2 - 1) * size;

    public Vector3 Vector(float size = 5) => new(Number(size), Number(size), Number(size));

    public Quaternion Turn() => Quaternion.Normalize(new Quaternion(Number(1), Number(1), Number(1), Number(1)));

    private int Pick(params int[] values) => values[Random.Next(values.Length)];

    private int NodeIndex() => Damaged && Random.Next(4) == 0 ? Pick(-2, -1, Nodes, 500, 32767) : Random.Next(-1, Nodes);

    public FLVER2 Build()
    {
        var flver = new FLVER2();
        flver.Header.Version = Version;
        flver.Header.BoundingBoxMin = Vector(3);
        flver.Header.BoundingBoxMax = flver.Header.BoundingBoxMin + new Vector3(4);
        for (var i = 0; i < 4; i++)
            flver.Materials.Add(new FLVER2.Material { Name = $"mat_{i}" });

        for (var i = 0; i < Nodes; i++)
            flver.Nodes.Add(Node(i));
        Link(flver.Nodes);
        if (Damaged)
        {
            for (var i = 0; i < Nodes; i++)
            {
                var node = flver.Nodes[Random.Next(Nodes)];
                var value = (short)Pick(-2, i, i, Random.Next(Nodes), Random.Next(Nodes), Nodes, 32767);
                switch (Random.Next(4))
                {
                    case 0: node.ParentIndex = value; break;
                    case 1: node.FirstChildIndex = value; break;
                    case 2: node.NextSiblingIndex = value; break;
                    default: node.PreviousSiblingIndex = value; break;
                }
            }
        }

        for (var i = 0; i < 5; i++)
        {
            var forward = Vector3.Normalize(Vector());
            flver.Dummies.Add(new Dummy
            {
                ReferenceID = (short)(i * 100 - 100), ParentBoneIndex = (short)NodeIndex(), AttachBoneIndex = (short)NodeIndex(),
                Position = Vector(), Forward = forward * (i == 1 ? 2.5f : 1),
                Upward = i == 2 ? Vector3.Normalize(Vector()) : Vector3.Normalize(Vector3.Cross(forward, Vector()))
            });
        }

        LayoutMember[] ends = [new(LayoutType.UByte4Norm, LayoutSemantic.Tangent), new(LayoutType.UByte4Norm, LayoutSemantic.Bitangent)];
        LayoutMember[] bones = [new(LayoutType.UByte4, LayoutSemantic.BoneIndices), new(LayoutType.UByte4Norm, LayoutSemantic.BoneWeights)];
        foreach (var type in new[] { LayoutType.UByte4, LayoutType.Byte4E, LayoutType.Color, LayoutType.Float3 })
        {
            var layout = new FLVER2.BufferLayout { new(LayoutType.Float3, LayoutSemantic.Position), new(type, LayoutSemantic.Normal) };
            layout.AddRange(ends);
            flver.BufferLayouts.Add(layout);
        }
        // A second buffer, which skinned meshes have their bones in
        var second = new FLVER2.BufferLayout { new(LayoutType.Short2, LayoutSemantic.UV) };
        second.AddRange(bones);
        flver.BufferLayouts.Add(second);

        for (var i = 0; i < Meshes; i++)
            flver.Meshes.Add(Mesh(i));

        if (Version >= 0x2001A || Random.Next(2) == 0)
        {
            flver.Skeletons = new FLVER2.SkeletonSet();
            for (var i = 0; i < 4; i++)
                flver.Skeletons.BaseSkeleton.Add(new FLVER2.SkeletonSet.Bone(NodeIndex()));
            for (var i = 0; i < 6; i++)
                flver.Skeletons.AllSkeletons.Add(new FLVER2.SkeletonSet.Bone(NodeIndex()));
        }
        return flver;
    }

    private Node Node(int index)
    {
        var node = new Node
        {
            Name = $"node{index}", ParentIndex = (short)(index == 0 || Random.Next(5) == 0 ? -1 : Random.Next(index)),
            Flags = (Node.NodeFlags)Pick(1, 2, 4, 8, 10, 0), Translation = Vector(2)
        };
        if (Rotated)
            node.Rotation = Vector(MathF.PI);
        if (OddScales)
        {
            node.Scale = Random.Next(7) switch
            {
                0 => new(0),
                1 => new(1, 1, -1),
                2 => new(-1.5f, -1.5f, 1.5f),
                3 => new(-1),
                4 when !Rotated => new(1, 0, 1),
                5 => new(0.5f, 1.25f, 2),
                _ => new(1)
            };
        }
        return node;
    }

    private static void Link(List<Node> nodes)
    {
        foreach (var group in Enumerable.Range(0, nodes.Count).GroupBy(i => nodes[i].ParentIndex))
        {
            var children = group.ToList();
            if (group.Key >= 0)
                nodes[group.Key].FirstChildIndex = (short)children[0];
            for (var i = 0; i < children.Count; i++)
            {
                nodes[children[i]].PreviousSiblingIndex = (short)(i == 0 ? -1 : children[i - 1]);
                nodes[children[i]].NextSiblingIndex = (short)(i == children.Count - 1 ? -1 : children[i + 1]);
            }
        }
    }

    private FLVER2.Mesh Mesh(int index)
    {
        var mesh = new FLVER2.Mesh
        {
            UseBoneWeights = Random.Next(3) == 0, MaterialIndex = Damaged && index == 1 ? Pick(-1, 77) : Random.Next(4), NodeIndex = NodeIndex(),
            BoundingBox = Random.Next(4) == 0 ? null : new FLVER2.Mesh.BoundingBoxes { Min = Vector(2), Max = new Vector3(1.5f), Unk = Vector(1) }
        };
        // An oriented box: half its size, its angles, its centre
        if (Version >= 0x2001A && mesh.BoundingBox != null)
            (mesh.BoundingBox.Min, mesh.BoundingBox.Max) = (new Vector3(2), Random.Next(2) == 0 ? new Vector3(0) : Vector(1.5f));
        for (var i = Random.Next(3) == 0 ? 0 : Random.Next(1, 6); i > 0; i--)
            mesh.BoneIndices.Add(NodeIndex());
        mesh.VertexBuffers.Add(new FLVER2.VertexBuffer(Random.Next(4)));
        if (mesh.UseBoneWeights || Random.Next(3) == 0)
            mesh.VertexBuffers.Add(new FLVER2.VertexBuffer(4));
        if (Damaged && Random.Next(2) == 0)
            mesh.VertexBuffers.Add(new FLVER2.VertexBuffer(Pick(-1, 99)));

        // The last mesh has none
        for (var i = 0; i < (index == Meshes - 1 ? 0 : Vertices); i++)
            mesh.Vertices.Add(Vertex(i, mesh));
        return mesh;
    }

    private Vertex Vertex(int index, FLVER2.Mesh mesh)
    {
        var bones = Version <= 0x2000D && mesh.BoneIndices.Count > 0 ? mesh.BoneIndices.Count : Nodes;
        var vertex = new Vertex
        {
            Position = Vector(), Normal = Vector3.Normalize(Vector()), NormalW = Random.Next(bones + (Damaged ? 2 : 0)),
            Bitangent = new Vector4(Vector3.Normalize(Vector()), 1)
        };
        var used = index % 5;
        for (var i = 0; i < 4; i++)
        {
            vertex.BoneIndices[i] = i < used || index == 3 ? Random.Next(bones) : 0;
            vertex.BoneWeights[i] = i < used ? 1f / used : 0;
        }
        for (var i = index % 3; i > 0; i--)
            vertex.Tangents.Add(new Vector4(Vector3.Normalize(Vector()), i * 2 - 3));
        if (index == 4)
            (vertex.Normal, vertex.Bitangent) = (new Vector3(0), new Vector4(-0f, 0, 0, -1));
        if (index == 5)
            (vertex.Normal, vertex.Bitangent) = (vertex.Normal * 3, new Vector4(1e-9f, 0, 0, 1));
        if (OddNumbers && index == 1)
            (vertex.Position.Y, vertex.Normal.X) = (float.NaN, float.NaN);
        if (OddNumbers && index == 2)
            (vertex.Position.X, vertex.Normal.Y) = (float.PositiveInfinity, float.NegativeInfinity);
        return vertex;
    }

    /// <summary>The objects of the Model Editor for a model, without the editor.</summary>
    public static ModelContainer Container(FLVER2 flver, ProjectType game = ProjectType.DS3, Quaternion? display = null)
    {
        var container = (ModelContainer)RuntimeHelpers.GetUninitializedObject(typeof(ModelContainer));
        container.Project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } };
        typeof(ModelContainer).GetProperty(nameof(ModelContainer.Flver)).SetValue(container, flver);
        typeof(ModelContainer).GetProperty(nameof(ModelContainer.DisplayRotation)).SetValue(container, display ?? Quaternion.Identity);
        var root = new ModelEntity(null, container, new ModelTransformNode("model"), ModelEntityType.ModelRoot);
        container.RootObject = root;
        ModelEntity Entity(object item, ModelEntityType type) => new(null, container, item, type) { Parent = root };

        var nodes = flver.Nodes.Select(n => Entity(n, ModelEntityType.Node)).ToList();
        var dummies = flver.Dummies.Select(d => Entity(d, ModelEntityType.Dummy)).ToList();
        // One that doesn't exist is the root, as when the index was edited
        Entity Parent(int index) => index >= 0 && index < nodes.Count ? nodes[index] : root;
        for (var i = 0; i < nodes.Count; i++)
            nodes[i].Parent = Parent(flver.Nodes[i].ParentIndex);
        for (var i = 0; i < dummies.Count; i++)
            dummies[i].Parent = Parent(flver.Dummies[i].ParentBoneIndex);

        container.Objects =
        [
            .. flver.Materials.Select(m => Entity(m, ModelEntityType.Material)), .. nodes, .. dummies,
            .. flver.Meshes.Select(m => Entity(m, ModelEntityType.Mesh)), Entity(flver.Skeletons, ModelEntityType.Skeleton)
        ];
        return container;
    }

    /// <summary>The model with its lists as saving takes them from the objects.</summary>
    public static Words Dump(ModelContainer container)
    {
        List<T> All<T>() => container.Objects.Select(e => e.WrappedObject).OfType<T>().ToList();
        var flver = container.Flver;
        return new Words(new FLVER2
        {
            Header = flver.Header, Materials = All<FLVER2.Material>(), Nodes = All<Node>(), Dummies = All<Dummy>(),
            Meshes = All<FLVER2.Mesh>(), BufferLayouts = flver.BufferLayouts, Skeletons = flver.Skeletons
        });
    }
}

internal static class Remapper
{
    private static readonly int[] Versions = [0x2000C, 0x2000D, 0x2000E, 0x20014, 0x2001A];

    public static object All()
    {
        var models = new List<string>();
        var cases = new List<object>();
        for (var seed = 0; seed < 14; seed++)
        {
            FLVER2 Build() => new Models(seed) { Version = Versions[seed % 5], Damaged = seed >= 5, Nodes = seed == 13 ? 14 : 7 + seed % 3 }.Build();
            models.Add(Models.Dump(Models.Container(Build())).Text);
            cases.AddRange(Cases(seed, Build));
        }
        return new { Models = models, Cases = cases };
    }

    private static IEnumerable<object> Cases(int model, Func<FLVER2> build)
    {
        var random = new Random(model + 1000);
        var count = build().Nodes.Count;

        for (var i = 0; i < 4; i++)
            yield return Remap(model, build(), Order(4), i == 0 ? Enumerable.Range(0, count).ToArray() : Order(count));
        yield return Remap(model, build(), [0, 1, 2, 3], Order(count));

        int[] some = Enumerable.Range(0, count).OrderBy(_ => random.Next()).Take(3).ToArray();
        yield return Links(model, build(), "Unlink", some, (nodes, record) =>
        {
            foreach (var node in some)
                ModelIndexRemapper.UnlinkNode(nodes, node, record);
        });
        yield return Links(model, build(), "MarkOwners", some, (nodes, record) =>
        {
            foreach (var node in some)
                ModelIndexRemapper.MarkDummyOwner(nodes[node], record);
        });

        // Copies go to the end of the list, with the links of their original
        var cloned = build();
        cloned.Nodes.AddRange(some.Select(i => new Node(cloned.Nodes[i])));
        yield return Links(model, cloned, "Clone", some, (nodes, record) =>
        {
            for (var i = 0; i < some.Length; i++)
                ModelIndexRemapper.LinkClonedNode(nodes, nodes[some[i]], nodes[count + i], record);
        });

        int[] parents = [random.Next(count), -1, random.Next(count), count + 500];
        var added = build();
        added.Nodes.AddRange(parents.Select(p => new Node { Name = "node50", ParentIndex = (short)p }));
        yield return Links(model, added, "New", parents, (nodes, record) =>
        {
            for (var i = 0; i < parents.Length; i++)
                ModelIndexRemapper.LinkNewNode(nodes, count + i, record);
        });

        for (var i = 0; i < 7; i++)
        {
            var flver = build();
            var node = random.Next(count);
            var old = flver.Nodes[node].ParentIndex;
            var parent = i switch { 0 => -1, 1 => node, 2 => count + 3, 3 => old, _ => random.Next(count) };
            flver.Nodes[node].ParentIndex = (short)parent;
            var linked = true;
            yield return Links(model, flver, "Relink", [node, parent],
                (nodes, record) => linked = ModelIndexRemapper.RelinkNode(nodes, node, old, parent, record), () => linked);
        }

        for (var i = 0; i < 4; i++)
        {
            var flver = build();
            var container = Models.Container(flver);
            int[] Pick(int length, int chance) => Enumerable.Range(0, length).Where(_ => random.Next(chance) == 0).ToArray();
            int[] materials = Pick(4, 2), nodes = i == 3 ? [.. Enumerable.Range(0, count - 1)] : Pick(count, 3), dummies = Pick(5, 3), meshes = Pick(4, 4);
            var targets = container.Objects.Where(e => e.WrappedObject switch
            {
                FLVER2.Material m => materials.Contains(flver.Materials.IndexOf(m)),
                Node n => nodes.Contains(flver.Nodes.IndexOf(n)),
                Dummy d => dummies.Contains(flver.Dummies.IndexOf(d)),
                FLVER2.Mesh m => meshes.Contains(flver.Meshes.IndexOf(m)),
                _ => false
            }).ToList();
            var references = ModelIndexRemapper.FindBlockingReferences(container, targets);
            yield return new
            {
                Kind = "References", Model = model, Materials = materials, Nodes = nodes, Dummies = dummies, Meshes = meshes,
                References = references, Description = ModelIndexRemapper.DescribeReferences(references)
            };
        }

        // Another order, sometimes with entries gone and with new ones (-1)
        int[] Order(int length)
        {
            var order = Enumerable.Range(0, length).OrderBy(_ => random.Next()).ToList();
            order.RemoveRange(0, random.Next(3));
            if (random.Next(2) == 0)
                order.Insert(random.Next(order.Count), -1);
            return [.. order];
        }
    }

    private static object Remap(int model, FLVER2 flver, int[] materials, int[] nodes)
    {
        var container = Models.Container(flver);
        var (oldMaterials, oldNodes) = (ModelIndexRemapper.GetMaterials(container), ModelIndexRemapper.GetNodes(container));
        var entities = container.Objects.ToList();
        Entity Moved(int index, int start, object added) => index == -1 ? new ModelEntity(null, container, added) : entities[start + index];
        container.Objects =
        [
            .. materials.Select(i => Moved(i, 0, new FLVER2.Material { Name = "" })), .. nodes.Select(i => Moved(i, oldMaterials.Count, new Node())),
            .. entities.Skip(oldMaterials.Count + oldNodes.Count)
        ];
        var before = Models.Dump(container);
        var record = ModelIndexRemapper.Remap(container, oldMaterials, oldNodes);
        var after = Models.Dump(container);
        record.Revert();
        Models.Dump(container).Expect(before, "Undo of Remap");
        return new { Kind = "Remap", Model = model, Materials = materials, Nodes = nodes, After = after.ChangesFrom(before) };
    }

    private static object Links(int model, FLVER2 flver, string kind, int[] nodes, Action<List<Node>, IndexChangeRecord> change, Func<bool> succeeded = null)
    {
        var before = new Words(flver);
        var record = new IndexChangeRecord();
        change(flver.Nodes, record);
        var after = new Words(flver);
        record.Revert();
        new Words(flver).Expect(before, $"Undo of {kind}");
        return new { Kind = kind, Model = model, Nodes = nodes, Refused = !(succeeded?.Invoke() ?? true), After = after.ChangesFrom(before) };
    }
}

internal static class MeshTransform
{
    private static readonly (int Version, ProjectType Game)[] Games =
        [(0x2000D, ProjectType.DS1), (0x20014, ProjectType.DS3), (0x2001A, ProjectType.SDT), (0x2000C, ProjectType.DES), (0x20021, ProjectType.NR)];

    public static object All()
    {
        var models = new List<object>();
        for (var seed = 0; seed < 25; seed++)
        {
            var (version, game) = Games[seed % 5];
            var random = new Models(seed + 200)
            {
                Version = version, Nodes = 5, Rotated = seed / 5 % 2 == 1, OddScales = seed / 5 >= 2, OddNumbers = seed / 5 == 4
            };
            var flver = random.Build();
            var container = Models.Container(flver, game);
            var before = new Words(flver);
            var meshes = container.Objects.Cast<ModelEntity>().Where(e => e.Type == ModelEntityType.Mesh).ToList();
            var cases = new List<object>();
            for (var i = 0; i < 3; i++)
            {
                // In the space of a turned bone, the normals after a flattening move are nothing but rounding
                var kind = (seed * 3 + i) % 10;
                var move = Move(random, random.Rotated && kind is (5 or 9) ? 3 : kind);
                var actions = meshes.Select(m => new MeshTransformAction(container, m, move)).ToList();
                actions.ForEach(a => a.Execute());
                var after = new Words(flver);
                actions.AsEnumerable().Reverse().ToList().ForEach(a => a.Undo());
                new Words(flver).Expect(before, "Undo of MeshTransformAction");
                actions.ForEach(a => a.Execute(true));
                new Words(flver).Expect(after, "Redo of MeshTransformAction");
                actions.AsEnumerable().Reverse().ToList().ForEach(a => a.Undo());
                cases.Add(new { Move = Poses.Text(Poses.Numbers(move)), After = after.ChangesFrom(before) });
            }
            models.Add(new
            {
                Game = (int)game, random.Rotated, Model = before.Text,
                Centers = flver.Meshes.Select(m => MeshTransformAction.GetDrawnCenter(flver, m, game)).Select(c => c is { } v ? Poses.Text([v.X, v.Y, v.Z]) : null),
                Cases = cases
            });
        }
        return models;
    }

    private static Matrix4x4 Move(Models random, int kind) => kind switch
    {
        0 => Matrix4x4.CreateTranslation(random.Vector()),
        1 => Matrix4x4.CreateFromQuaternion(random.Turn()) * Matrix4x4.CreateTranslation(random.Vector()),
        2 => Matrix4x4.CreateScale(1.5f, 0.75f, 2),
        3 => Matrix4x4.CreateScale(-1, 1, 1) * Matrix4x4.CreateFromQuaternion(random.Turn()),
        // Sheared
        4 => Matrix4x4.CreateScale(1, 3, 1) * Matrix4x4.CreateFromQuaternion(random.Turn()) * Matrix4x4.CreateScale(2, 1, 1),
        5 => Matrix4x4.CreateScale(1, 0, 1),
        6 => Matrix4x4.Identity,
        7 => Matrix4x4.CreateScale(1e-5f) * Matrix4x4.CreateTranslation(random.Vector(100)),
        // A quarter turn around X and then some around Y, where the angles of an oriented box have no single solution
        8 => new Matrix4x4(1, 0, 0, 0, 0, 0, 1, 0, 0, -1, 0, 0, 0, 0, 0, 1) * Matrix4x4.CreateFromQuaternion(Quaternion.Normalize(new(0, 1, 0, 2))),
        _ => Matrix4x4.CreateScale(0)
    };
}

internal static class Poses
{
    public static object All()
    {
        var models = new List<object>();
        for (var seed = 0; seed < 14; seed++)
        {
            var random = new Models(seed + 400) { Nodes = 6, Meshes = 2, Vertices = 3, Rotated = seed % 2 == 1, OddScales = seed % 4 >= 2 };
            var flver = random.Build();
            // Missing parents, with which the middle of a mesh can't be calculated in C#, and a dummy whose directions make no rotation
            var isMissing = seed >= 7;
            if (isMissing)
                flver.Nodes[5].ParentIndex = 60;
            flver.Dummies[4].ParentBoneIndex = 50;
            if (seed % 4 == 3)
                flver.Dummies[3].Upward = new Vector3(0);
            // A parent that flattens its children, and turns whose angles have no single solution
            if (seed % 4 == 2)
            {
                flver.Nodes[0].Scale = new Vector3(1, 0, 1);
                flver.Dummies[0].ParentBoneIndex = 0;
            }
            var display = seed switch
            {
                6 => Quaternion.Normalize(new(0, 0, 1, 1)),
                10 => Quaternion.Normalize(new(0, 0, -1, 1)),
                _ => seed % 3 == 0 ? Quaternion.Identity : random.Turn()
            };
            var container = Models.Container(flver, display: display);
            var before = new Words(flver);
            var items = new List<object>();
            foreach (var entity in container.Objects.Cast<ModelEntity>().Where(e => e.HasTransform && !(isMissing && e.Type == ModelEntityType.Mesh)))
            {
                var isMesh = entity.Type == ModelEntityType.Mesh;
                var gizmo = entity.GetRootLocalTransform();
                var drags = new List<object>();
                foreach (var kind in new[] { "Move", "Turn", "Scale" })
                {
                    var from = kind == "Turn" || !IsFinite(gizmo.Rotation) ? new Transform(gizmo.Position, Quaternion.Identity, Vector3.One) : gizmo;
                    var to = kind switch
                    {
                        "Move" => new Transform(from.Position + random.Vector(), from.Rotation, Vector3.One),
                        "Turn" => new Transform(from.Position, random.Turn() * from.Rotation, Vector3.One),
                        _ => new Transform(from.Position, from.Rotation, new Vector3(1.5f, 1, 0.5f))
                    };
                    var dragged = entity.ProjectGizmoDelta(from, to);
                    List<string> changed = [];
                    Vector3[] values = [];
                    if (!isMesh)
                    {
                        var action = (PropChangeAction)entity.GetUpdateTransformAction(dragged, kind == "Scale");
                        changed = [.. action.PropertyNames];
                        action.Execute();
                        values = entity.WrappedObject is Node n ? [n.Translation, n.Rotation, n.Scale]
                            : entity.WrappedObject is Dummy d ? [d.Position, d.Forward, d.Upward] : [];
                        action.Undo();
                        new Words(flver).Expect(before, "Undo of PropChangeAction");
                    }
                    var result = isMesh ? Numbers(dragged.WorldMatrix) : Numbers(dragged);
                    drags.Add(new
                    {
                        Kind = kind, Changed = string.Join(' ', changed),
                        Numbers = Text([.. Numbers(from), .. Numbers(to), .. result, .. values.SelectMany(v => new[] { v.X, v.Y, v.Z })])
                    });
                }
                items.Add(new
                {
                    Item = entity.Type.ToString(), IsFlat = !Matrix4x4.Invert(ParentMatrix(entity), out _),
                    Index = isMesh ? flver.Meshes.IndexOf((FLVER2.Mesh)entity.WrappedObject)
                        : entity.WrappedObject is Node node ? flver.Nodes.IndexOf(node) : flver.Dummies.IndexOf((Dummy)entity.WrappedObject),
                    // Of the item itself, where it is drawn, and of the gizmo
                    Shown = Text([.. Numbers(entity.GetLocalTransform()), .. Numbers(entity.GetWorldMatrix()), .. Numbers(gizmo)]),
                    Drags = drags
                });
            }
            models.Add(new { random.Rotated, Display = Text([display.X, display.Y, display.Z, display.W]), Model = before.Text, Items = items });
        }
        return models;
    }

    private static Matrix4x4 ParentMatrix(ModelEntity entity) =>
        (Matrix4x4)typeof(ModelEntity).GetMethod("GetParentMatrix", BindingFlags.NonPublic | BindingFlags.Instance).Invoke(entity, null);

    private static bool IsFinite(Quaternion q) => float.IsFinite(q.LengthSquared());

    public static float[] Numbers(Transform t) =>
        [t.Position.X, t.Position.Y, t.Position.Z, t.Rotation.X, t.Rotation.Y, t.Rotation.Z, t.Rotation.W, t.Scale.X, t.Scale.Y, t.Scale.Z];

    public static float[] Numbers(Matrix4x4 m) =>
        [m.M11, m.M12, m.M13, m.M14, m.M21, m.M22, m.M23, m.M24, m.M31, m.M32, m.M33, m.M34, m.M41, m.M42, m.M43, m.M44];

    public static string Text(float[] numbers) => Words.ToText(numbers.Select(BitConverter.SingleToUInt32Bits));
}
