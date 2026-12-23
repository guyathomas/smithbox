using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.ModelEditor;
using StudioCore.Interface;
using System.Drawing;
using System.Numerics;
using System.Reflection;
using System.Text;
using System.Text.Json;
using BufferLayout0 = SoulsFormats.FLVER0.BufferLayout;
using DCXType = SoulsFormats.DCX.Type;
using LayoutSemantic = SoulsFormats.FLVER.LayoutSemantic;
using LayoutType = SoulsFormats.FLVER.LayoutType;

namespace Smithbox.Parity.VisualModelCoreFixtures;

/// <summary>
/// Small Demon's Souls models with what the C# converter makes of them, also after edits; the field names it reads; and
/// Data Transfer files.
/// </summary>
public sealed class VisualModelCore : IFixtureGenerator
{
    public string Crate => "ed-model";

    private readonly Random _random = new(5);

    public void Generate(Fixtures fixtures)
    {
        var root = typeof(VisualModelCore).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data", "Assets")));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(b => b.AddProvider(new ErrorLog()));
        LOC.Setup();
        LOC.Load();

        fixtures.Json("model_core/flver0.json", Models());
        fixtures.Json("model_core/only_model.json", OnlyModel());
        fixtures.Json("model_core/meta.json", Meta());
        fixtures.Json("model_core/transfer.json", Transfer());
    }

    private static ProjectEntry Project(ProjectType game) => new() { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game } };

    #region Models

    /// <summary>A change to the FLVER2; what A and B are depends on the kind.</summary>
    private sealed record Op(string Kind, int A = 0, int B = 0);

    private sealed record Edit(Op[] Ops, bool WithoutOrigin = false);

    private float Number() => _random.Next(-1000, 1000) / 64f;
    private Vector3 Vec3() => new(Number(), Number(), Number());
    private static FLVER.LayoutMember Member(LayoutType type, LayoutSemantic semantic, int index = 0) => new(type, semantic, index);

    private static BufferLayout0 Full() =>
    [
        Member(LayoutType.Float3, LayoutSemantic.Position), Member(LayoutType.UByte4, LayoutSemantic.BoneIndices),
        Member(LayoutType.Short4Norm, LayoutSemantic.BoneWeights), Member(LayoutType.Byte4Norm, LayoutSemantic.Tangent),
        Member(LayoutType.UByte4Norm, LayoutSemantic.Normal), Member(LayoutType.UByte4Norm, LayoutSemantic.VertexColor),
        Member(LayoutType.Short2, LayoutSemantic.UV)
    ];

    private static BufferLayout0 Small() =>
    [
        Member(LayoutType.Float3, LayoutSemantic.Position), Member(LayoutType.Byte4, LayoutSemantic.Normal),
        Member(LayoutType.Short2, LayoutSemantic.UV)
    ];

    private FLVER.Vertex Vertex() => new()
    {
        Position = Vec3(),
        Normal = Vector3.Normalize(Vec3() + Vector3.UnitX * 40),
        NormalW = _random.Next(3),
        Bitangent = Vector4.UnitY,
        BoneIndices = new FLVER.VertexBoneIndices { [0] = _random.Next(3), [1] = _random.Next(3) },
        BoneWeights = new FLVER.VertexBoneWeights { [0] = 0.75f, [1] = 0.25f },
        UVs = [Vec3() / 16, Vec3() / 16],
        Tangents = [new Vector4(0, 1, 0, -1)],
        Colors = [new FLVER.VertexColor((byte)_random.Next(256), 1, 2, 3)]
    };

    private FLVER0.Mesh Mesh(int material, int layout, byte dynamic, bool strip, List<int> indices, int vertices, params short[] bones)
    {
        var mesh = new FLVER0.Mesh
        {
            Dynamic = dynamic, MaterialIndex = (byte)material, LayoutIndex = layout, TriangleStrip = strip, CullBackfaces = dynamic != 1,
            NodeIndex = (short)(dynamic - 1), Indices = indices, Vertices = Enumerable.Range(0, vertices).Select(_ => Vertex()).ToList()
        };
        bones.CopyTo(mesh.BoneIndices, 0);
        return mesh;
    }

    /// <summary>Versions up to 0x10 have one layout per material.</summary>
    private FLVER0 Model(int version, bool bigEndian, bool unicode)
    {
        var isOld = version <= 0x10;
        string[] names = version switch { 0x10 => [null, null], 0x0F => [null, ""], _ => ["g_Diffuse", ""] };
        return new FLVER0
        {
            Header = new()
            {
                BigEndian = bigEndian, Version = version, Unicode = unicode, BoundingBoxMin = Vec3(), BoundingBoxMax = Vec3(),
                Unk4A = (byte)_random.Next(256), Unk4B = (byte)_random.Next(256), Unk4C = _random.Next(), Unk5C = _random.Next(256),
                VertexIndexSize = 16
            },
            Dummies = [new() { Position = Vec3(), Forward = Vec3(), Upward = Vec3(), ReferenceID = 100, ParentBoneIndex = 1, Color = Color.FromArgb(1, 2, 3, 4), UseUpwardVector = true }],
            Nodes = [new() { Name = "Master", FirstChildIndex = 1 }, new() { Name = "頭", ParentIndex = 0, Translation = Vec3(), Rotation = Vec3(), Scale = Vector3.One }],
            Materials =
            [
                new() { Name = "体", MTD = @"N:\DemonsSoul\C[DSB].mtd", Layouts = isOld ? [Full()] : [Full(), Small(), Full()], Textures = [new(names[0], @"N:\a.tga"), new(names[1], "")] },
                new() { Name = "#01#", MTD = "x.mtd", Layouts = isOld ? [Small()] : [Small(), Full()], Textures = [new(names[0], "b")] },
                new() { Name = "", MTD = "", Layouts = [Full()] }
            ],
            Meshes =
            [
                Mesh(0, 0, 1, true, [0, 1, 2, 3, 0xFFFF, 1, 3, 2, 2], 4, 0, 1),
                Mesh(1, isOld ? 0 : 1, 0, false, [0, 1, 2], 3),
                Mesh(0, isOld ? 0 : 2, (byte)(version is 0x15 or 0x10002 ? 2 : 0), false, [0, 2, 1], 3, 1),
                Mesh(1, 0, 1, false, [], 0, Enumerable.Range(0, 28).Select(b => (short)b).ToArray())
            ]
        };
    }

    private object[] Models()
    {
        Edit Do(params Op[] ops) => new(ops);
        Edit Lone(params Op[] ops) => new(ops, true);
        Op RemoveMaterial(int index) => new("RemoveMaterial", index);
        Op MoveMaterial(int from, int to) => new("MoveMaterial", from, to);

        var plain = Model(0x15, true, true);
        var gap = Model(0x15, true, false);
        gap.Meshes[0].BoneIndices[3] = 5;
        gap.Meshes[1].BoneIndices[27] = 1;
        gap.Header.VertexIndexSize = 32;
        var broken = new Edit[]
        {
            Do(new Op("RemoveBuffers", 2)), Do(new Op("Bones", 1, 28)), Do(new Op("Bones", 1, 29)), Do(new Op("MeshMaterial", 1, 3)),
            Do(new Op("MeshMaterial", 1, -1)), Do(new Op("MeshLayout", 3, 6)), Do(new Op("MeshLayout", 3, -1)), Do(new Op("RemoveLayout", 5)),
            Do(RemoveMaterial(1), RemoveMaterial(1)), Do(new Op("AddMaterials", 0, 254)),
            // The first of several problems
            Do(new Op("AddMaterials", 0, 254), new Op("RemoveBuffers", 0)), Do(new Op("RemoveBuffers", 1), new Op("Bones", 1, 30)),
            Do(new Op("RemoveBuffers", 1), new Op("Bones", 0, 30)), Do(new Op("MeshMaterial", 2, 9), new Op("MeshLayout", 2, 9))
        };
        var result = new List<object>
        {
            Case("v15_be", ProjectType.DES, plain,
            [
                Do(), Lone(), .. broken,
                Do(new Op("AddMaterials", 0, 253), new Op("MeshMaterial", 1, 255), new Op("Header", 1, 7)), Do(RemoveMaterial(2)), Do(MoveMaterial(0, 1)), Do(MoveMaterial(2, 0)),
                Do(new Op("RemoveFaceSets", 0)), Do(new Op("AddFaceSet", 0, 0x01000000), new Op("AddFaceSet", 1, 0)), Do(new Op("AddFaceSet", 1, 0x02000000), new Op("RemoveFaceSet", 1, 1)),
                Do(new Op("Node", 0, 70000), new Op("Bone", 0, -5), new Op("Bone", 0, 40000)), Do(new Op("Index", 1, 0xFFFF)), Do(new Op("Index", 1, 0x10000)),
                Do(new Op("AddLayout", 0), new Op("MeshLayout", 0, 6)), Lone(MoveMaterial(0, 2), new Op("Header", 1, 1))
            ]),
            Case("v15_le_dcx", ProjectType.DES, Model(0x15, false, true), [Do(), .. Random(4)], DCXType.DCX_EDGE),
            Case("v12_be_sjis", ProjectType.DES, Model(0x12, true, false), [Do(), Lone(), .. Random(12)]),
            Case("v14_le", ProjectType.DES, Model(0x14, false, true), Random(12)),
            Case("v10_be_unnamed", ProjectType.DES, Model(0x10, true, true),
                [Do(), Do(MoveMaterial(0, 2)), Do(new Op("AddMaterials", 0, 1)), Do(new Op("CopyMaterial", 0, 0)), Do(new Op("NameTexture", 0, 1)), .. Random(8)]),
            Case("v0f_le_mixed", ProjectType.DES, Model(0x0F, false, false), [Do(), Do(RemoveMaterial(2)), Do(new Op("NameTexture", 0, 0))]),
            Case("v10002", ProjectType.DES, Model(0x10002, true, true), [Do(), .. Random(3)]),
            Case("gap", ProjectType.DES, gap, [Do(), Lone(), Do(new Op("Bones", 0, 5))]),
            Case("empty", ProjectType.DES, new FLVER0 { Header = new() { Version = 0x15, VertexIndexSize = 16 } }, [Do(), Lone(), Do(new Op("AddMaterials", 0, 1))])
        };

        // The other games hold the file as it is
        var flver2 = Flver0Converter.ToFlver2(Model(0x15, false, true));
        flver2.Header.Version = 0x20014;
        flver2.Compression = DCXType.DCX_DFLT_10000_44_9;
        var data = flver2.Write();
        flver2 = Flver0Converter.ReadEditorFlver(Project(ProjectType.DS3), data);
        result.Add(new
        {
            Name = "ds3", Game = ProjectType.DS3, Compression = flver2.Compression.ToString(), Input = data,
            Edits = new[] { new { Ops = Array.Empty<Op>(), Saved = DCX.Decompress(Flver0Converter.WriteEditorFlver(Project(ProjectType.DS3), flver2)).ToArray() } }
        });
        return [.. result];
    }

    private Edit[] Random(int count) => Enumerable.Range(0, count).Select(i => new Edit(Enumerable.Range(0, 1 + _random.Next(5)).Select(_ => RandomOp()).ToArray(), i % 6 == 5)).ToArray();

    private Op RandomOp()
    {
        string[] kinds =
        [
            "AddMaterials", "CopyMaterial", "RemoveUsedMaterial", "RemoveUsedMaterial", "MoveMaterial", "MoveMaterial", "MeshMaterial", "MeshMaterial", "CopyMesh", "CopyMesh",
            "RemoveMesh", "AddLayout", "MeshLayout", "MeshLayout", "AddFaceSet", "Bones", "Node", "Weights", "Index", "Header", "Dummy"
        ];
        var kind = kinds[_random.Next(kinds.Length)];
        // AddFaceSet has flags, of which 0 is the full detail
        return new Op(kind, _random.Next(3), kind == "AddFaceSet" ? _random.Next(2) << 24 : _random.Next(3));
    }

    private static object Case(string name, ProjectType game, FLVER0 model, Edit[] edits, DCXType compression = DCXType.None)
    {
        var project = Project(game);
        var input = model.Write(compression);
        var converted = Flver0Converter.ReadEditorFlver(project, input);
        // A FLVER2 can't be written without them
        foreach (var texture in converted.Materials.SelectMany(m => m.Textures))
            texture.ParamName ??= "";
        var flver2 = converted.Write();
        var plain = DCXType.None == compression ? input : DCX.Decompress(input).ToArray();

        var results = new List<object>();
        foreach (var edit in edits)
        {
            var flver = edit.WithoutOrigin ? FLVER2.Read(flver2) : Flver0Converter.ReadEditorFlver(project, input);
            var done = edit.Ops.Where(op => Apply(flver, op)).ToArray();
            byte[] saved = null;
            string error = null;
            try
            {
                saved = Flver0Converter.WriteEditorFlver(project, flver);
                if (compression != DCXType.None && !edit.WithoutOrigin)
                {
                    saved = DCX.Decompress(saved, out var type).ToArray();
                    if (type != compression)
                        throw new Exception($"{name} was saved as {type}");
                }
            }
            catch (InvalidOperationException e)
            {
                error = e.Message;
            }
            var isSame = saved != null && saved.AsSpan().SequenceEqual(plain);
            results.Add(new { Ops = done, edit.WithoutOrigin, Error = error, IsSame = isSame, Saved = isSame ? null : saved });
        }
        return new { Name = name, Game = game, Compression = compression.ToString(), Input = input, Flver2 = flver2, Edits = results };
    }

    /// <summary>Returns false, and does nothing, if the model has nothing to do it to.</summary>
    private static bool Apply(FLVER2 flver, Op op)
    {
        var (a, b) = (op.A, op.B);
        bool Exists<T>(List<T> list, params int[] indices) => indices.All(i => i >= 0 && i < list.Count);
        FLVER2.Material Material(string name) => new() { Name = name, MTD = "new.mtd", Textures = [new() { ParamName = "g_Bumpmap", Path = "c.tga" }] };
        var mesh = Exists(flver.Meshes, a) ? flver.Meshes[a] : null;
        switch (op.Kind)
        {
            case "AddMaterials":
                flver.Materials.AddRange(Enumerable.Range(0, b).Select(i => Material($"new {i}")));
                return true;
            case "CopyMaterial" when Exists(flver.Materials, a, b):
                var material = flver.Materials[a];
                flver.Materials.Insert(b, new() { Name = material.Name + "_2", MTD = material.MTD, Textures = [.. material.Textures] });
                return true;
            case "RemoveMaterial" when Exists(flver.Materials, a):
                flver.Materials.RemoveAt(a);
                return true;
            case "RemoveUsedMaterial" when Exists(flver.Materials, a, 1):
                flver.Materials.RemoveAt(a);
                foreach (var user in flver.Meshes)
                    user.MaterialIndex = user.MaterialIndex > a ? user.MaterialIndex - 1 : user.MaterialIndex == a ? 0 : user.MaterialIndex;
                return true;
            case "MoveMaterial" when Exists(flver.Materials, a, b):
                var moved = flver.Materials[a];
                flver.Materials.RemoveAt(a);
                flver.Materials.Insert(b, moved);
                return true;
            case "NameTexture" when Exists(flver.Materials, a):
                flver.Materials[a].Textures[b].ParamName = "g_Named";
                return true;
            case "MeshMaterial" when mesh != null:
                mesh.MaterialIndex = b;
                return true;
            case "CopyMesh" when mesh != null:
                flver.Meshes.Insert(b % flver.Meshes.Count, new()
                {
                    Dynamic = mesh.Dynamic, MaterialIndex = mesh.MaterialIndex, NodeIndex = mesh.NodeIndex, BoneIndices = [.. mesh.BoneIndices], Vertices = mesh.Vertices,
                    FaceSets = mesh.FaceSets.Select(f => new FLVER2.FaceSet(f.Flags, f.TriangleStrip, f.CullBackfaces, f.Unk06, [.. f.Indices])).ToList(),
                    VertexBuffers = mesh.VertexBuffers.Select(v => new FLVER2.VertexBuffer(v.LayoutIndex)).ToList()
                });
                return true;
            case "RemoveMesh" when mesh != null:
                flver.Meshes.RemoveAt(a);
                return true;
            case "AddLayout" when Exists(flver.BufferLayouts, a):
                var layout = new FLVER2.BufferLayout();
                layout.AddRange(flver.BufferLayouts[a]);
                flver.BufferLayouts.Add(layout);
                return true;
            case "RemoveLayout" when Exists(flver.BufferLayouts, a):
                flver.BufferLayouts.RemoveAt(a);
                return true;
            // Only one that the vertices have the values for
            case "MeshLayout" when mesh != null && (!Exists(flver.BufferLayouts, b) || mesh.Vertices.All(v => v.Tangents.Count >= flver.BufferLayouts[b].Count(m => m.Semantic == LayoutSemantic.Tangent))):
                mesh.VertexBuffers[0].LayoutIndex = b;
                return true;
            case "RemoveBuffers" when mesh != null:
                mesh.VertexBuffers.Clear();
                return true;
            case "AddFaceSet" when mesh != null:
                mesh.FaceSets.Insert(0, new((FLVER2.FaceSet.FSFlags)b, true, false, 3, [2, 1, 0]));
                return true;
            case "RemoveFaceSet" when mesh != null:
                mesh.FaceSets.RemoveAt(b);
                return true;
            case "RemoveFaceSets" when mesh != null:
                mesh.FaceSets.Clear();
                return true;
            case "Bones" when mesh != null:
                mesh.BoneIndices = Enumerable.Range(0, b).Select(i => i * 3).ToList();
                return true;
            case "Bone" when mesh != null:
                mesh.BoneIndices.Add(b);
                return true;
            case "Node" when mesh != null:
                mesh.NodeIndex = b;
                return true;
            case "Weights" when mesh != null:
                mesh.UseBoneWeights = b == 1;
                return true;
            case "Index" when mesh != null && mesh.FaceSets.Count > 0:
                mesh.FaceSets[0].Indices.Add(b);
                return true;
            case "Header":
                flver.Header.BigEndian ^= a == 1;
                flver.Header.Unicode ^= a == 1;
                flver.Header.BoundingBoxMin = new(b, 0, 0);
                flver.Header.BoundingBoxMax = new(0, b, 0);
                return true;
            case "Dummy":
                flver.Dummies.Add(new() { ReferenceID = (short)b });
                return true;
            default:
                return false;
        }
    }

    private static object[] OnlyModel()
    {
        string[][] binders =
        [
            [], ["a.tpf"], ["a.flver"], ["a.tpf", "N:\\x\\B.FLVER"], ["a.flv", "a.hkx"], ["a.flver.dcx"], ["a.flv.dcx"], ["a.flver", "b.flver"],
            ["a.flv", "b.flver.dcx"], ["flver"], [".flver"], ["a.flver "], ["ａ.ｆlver"]
        ];
        return binders.Select(names =>
        {
            var binder = new BND3();
            binder.Files.AddRange(names.Select((name, i) => new BinderFile(SoulsFormats.Binder.FileFlags.Flag1, i, name, Array.Empty<byte>())));
            var file = Flver0Converter.GetOnlyFlverFile(binder);
            return new { Names = names, Index = file == null ? -1 : binder.Files.IndexOf(file) };
        }).ToArray<object>();
    }

    #endregion

    #region Meta

    private static object Meta()
    {
        ModelMeta Load(out string[] failed)
        {
            ErrorLog.Errors.Clear();
            var entry = Project(ProjectType.ER);
            entry.Handler = new ProjectEditorHandler(entry);
            var data = entry.Handler.ModelData = new ModelData(entry);
            data.SetupModelMeta().Wait();
            failed = [.. ErrorLog.Errors.Order(StringComparer.Ordinal)];
            return data.ModelMeta;
        }

        var ours = Load(out _);

        var odd = new Dictionary<string, string>
        {
            ["FLVER/a.json"] = """{ "Type": "A", "Fields": [ { "Field": "X", "Name": "first" }, { "Field": "X", "Name": "second" }, { "Field": "Y" }, { "Name": "nameless" } ] }""",
            ["FLVER/bom.json"] = "\ufeff{ \"Type\": \"B\", \"Fields\": [ { \"Field\": \"ü\", \"Name\": \"\\u00fc ü\", \"ParamRef\": \"P\", \"DummyRef\": true, \"NodeRef\": true, \"MeshRef\": true, \"MaterialRef\": true, \"IsMeshData\": true } ] }",
            ["FLVER/unknown.json"] = """{ "type": "lower", "Type": "C", "Other": [1, { "a": null }], "Fields": [ { "field": "X", "Field": "Z", "Extra": 1.5 } ] }""",
            ["FLVER/twice.json"] = """{ "Type": "no", "Type": "D", "Fields": [ { "Field": "1" } ], "Fields": [ { "Field": "2", "Field": "3" } ] }""",
            ["FLVER/no_type.json"] = """{ "Fields": [] }""",
            ["FLVER/null_type.json"] = """{ "Type": null }""",
            ["FLVER/null_bool.json"] = """{ "Type": "E", "Fields": [ { "NodeRef": null } ] }""",
            ["FLVER/number.json"] = """{ "Type": 1 }""",
            ["FLVER/broken.json"] = """{ "Type": "F", }""",
            ["FLVER/comment.json"] = """{ /* no */ "Type": "G" }""",
            ["FLVER/list.json"] = """[ "H" ]""",
            ["FLVER/null.json"] = "null",
            ["FLVER/empty.json"] = "",
            ["FLVER/deeper/c.json"] = """{ "Type": "I" }""",
            ["Wrong/broken.json"] = "{",
            ["loose.json"] = """{ "Type": "J" }"""
        };
        var temp = Directory.CreateTempSubdirectory("VisualModelCore").FullName;
        var before = AppContext.BaseDirectory;
        try
        {
            foreach (var (name, text) in odd)
            {
                var path = Path.Join(temp, "Assets", "MODEL", name);
                Directory.CreateDirectory(Path.GetDirectoryName(path));
                File.WriteAllText(path, text);
            }
            AppContext.SetData("APP_CONTEXT_BASE_DIRECTORY", temp);
            var read = Load(out var failed);
            var folder = Path.Join(temp, "Assets", "MODEL") + "/";
            return new
            {
                Program = Dump(ours),
                Odd = odd,
                Read = Dump(read),
                Failed = failed.Select(f => f.Replace(folder, "")).ToArray(),
                Lookups = new[] { ("A", "X"), ("A", "Y"), ("A", "Other"), ("B", "ü"), ("C", "Z") }.Select(l =>
                {
                    var meta = read["FLVER"][l.Item1];
                    return new
                    {
                        Type = l.Item1, Field = l.Item2, Name = ModelMetaHelper.GetFieldName(meta, l.Item2), Description = ModelMetaHelper.GetFieldDescription(meta, l.Item2),
                        IsMeshData = ModelMetaHelper.GetMeshDataBool(meta, l.Item2), HasEntry = ModelMetaHelper.GetFieldMeta(meta, l.Item2) != null
                    };
                }).ToArray()
            };
        }
        finally
        {
            AppContext.SetData("APP_CONTEXT_BASE_DIRECTORY", before);
            Directory.Delete(temp, true);
        }
    }

    private static object Dump(ModelMeta meta) => meta.OrderBy(m => m.Key, StringComparer.Ordinal).ToDictionary(m => m.Key,
        m => m.Value.OrderBy(c => c.Key, StringComparer.Ordinal).ToDictionary(c => c.Key, c => c.Value.Fields));

    private sealed class ErrorLog : ILoggerProvider, ILogger
    {
        public static readonly List<string> Errors = [];
        public ILogger CreateLogger(string name) => this;
        public IDisposable BeginScope<T>(T state) => null;
        public bool IsEnabled(LogLevel level) => level >= LogLevel.Warning;
        public void Log<T>(LogLevel level, EventId id, T state, Exception error, Func<T, Exception, string> format)
        {
            if (IsEnabled(level))
                Errors.Add(format(state, error));
        }
        public void Dispose() { }
    }

    #endregion

    #region Transfer files

    private object Transfer()
    {
        static float Bits(int bits) => BitConverter.Int32BitsToSingle(bits);
        var file = new ModelTransferFile
        {
            Game = "Demon's Souls <1> & \"2\" + `3`", SourceModel = "c1000 \\ 日本 é 😀 \t\n\u007f\u2028",
            Dummies =
            [
                new(),
                new()
                {
                    ReferenceID = -5, Position = [0, -0f, 1e-5f], Forward = [1e-4f, 1e9f, 123456789], Upward = [0.1f, 16777216, float.Epsilon], ParentBone = "", AttachBone = "Bone 1",
                    Color = [255, 0, 1, 2], FollowAttachBone = true, UseUpwardVector = true, Unk30 = int.MinValue, Unk34 = int.MaxValue
                },
                new() { ReferenceID = short.MaxValue, Position = [], Color = [] }
            ],
            Materials =
            [
                new(),
                new() { Name = "a", MTD = "b", Textures = [new(), new() { ParamName = "p", Path = "q", TilingScale = [float.MaxValue, float.MinValue], TilingTypeU = 5, TilingTypeV = -1, Unk14 = 1.5f, Unk18 = 3e20f, Unk1C = -7e-8f }], GX = new() },
                new() { GX = new() { TerminatorID = 5, TerminatorLength = -1, Items = [new(), new() { ID = "GX00", Unk04 = 100, Data = "AAEC+/8=" }] } }
            ]
        };
        var numbers = new ModelTransferFile { Dummies = [new() { Position = Enumerable.Range(0, 400).Select(_ => Bits(_random.Next() ^ _random.Next(2) << 31)).Where(float.IsFinite).ToArray() }] };

        var full = ModelDataTransfer.ToJson(file);
        string D(string members) => $$"""{ "Dummies": [ { {{members}} } ] }""";
        string Deep(int depth) => $$"""{ "x": {{new string('[', depth - 1)}}{{new string(']', depth - 1)}} }""";
        string[] texts =
        [
            full, ModelDataTransfer.ToJson(numbers), full.Replace("\n", "\r\n"), JsonSerializer.Serialize(JsonDocument.Parse(full)), "{}", " \t\r\n{ }\n",
            """{ "Format": "SmithboxModelData", "Version": 7 }""", """{ "Format": "Other" }""", """{ "Format": null }""", """{ "Format": "smithboxmodeldata" }""", """{ "format": "Other" }""",
            """{ "Version": null }""", """{ "Version": "1" }""", """{ "Version": 2147483648 }""", """{ "Version": -2147483648 }""", """{ "Version": 1.0 }""", """{ "Version": 1e0 }""", """{ "Version": -0 }""", """{ "Version": true }""",
            """{ "Version": 01 }""", """{ "Version": +1 }""", """{ "Version": 2, "Version": 3 }""", """{ "Version": 2, "Version": null }""", """{ "Game": "a", "Game": null, "SourceModel": null, "SourceModel": "b" }""", """{ "Game": 1 }""", """{ "Game": ["a"] }""",
            """{ "\u0047ame": "\u00e9\ud83d\ude00\/" }""", """{ "Game": "\ud83d" }""", """{ "Other": "\ud83d" }""", """{ "Game": "\x" }""", "{ \"Game\": \"a\tb\" }",
            """{ "Dummies": null, "Materials": null }""", """{ "Dummies": {} }""", """{ "Dummies": [ [] ] }""", """{ "Dummies": [ {} ], "Dummies": [] }""", """{ "Materials": [ { "Textures": null, "GX": null } ] }""",
            """{ "Materials": [ { "GX": {} }, { "GX": { "Items": [ {} ] } }, { "GX": [] } ] }""", """{ "Materials": [ { "GX": {} }, { "GX": { "Items": [ {} ] } } ] }""", """{ "Materials": [ { "GX": { "Items": [ {} ], "Items": [] }, "GX": { "TerminatorID": 3 } } ] }""",
            """{ "New": { "a": [1, 2, { "b": null }] }, "$id": "1", "$type": "x", "Materials": [ { "New": 1e999, "Name": "n" } ] }""",
            D("\"ReferenceID\": 32767"), D("\"ReferenceID\": 32768"), D("\"ReferenceID\": -32769"), D("\"ReferenceID\": 1.5"), D("\"FollowAttachBone\": 1"), D("\"FollowAttachBone\": null"), D("\"UseUpwardVector\": \"true\""),
            D("\"Position\": null"), D("\"Position\": 1"), D("\"Position\": [1, null]"), D("\"Position\": [\"1\"]"), D("\"Position\": [\"NaN\"]"), D("\"Position\": [NaN]"), D("\"Position\": [1, 2.50, 3E+2, -0, -0.0, 1e-60, 0.1000000014901161]"),
            D("\"Position\": [1.00000017881393432617187499, 1.00000017881393432617187500, 1.00000017881393432617187501, 16777217, 16777219, 340282346638528859811704183484516925440]"),
            D("\"Position\": [1.]"), D("\"Position\": [.5]"), D("\"Position\": [1,]"), D("\"Position\": [-]"), D("\"Color\": [1, 2.0]"), D("\"Color\": [1, 99999999999]"), D("\"Color\": [null]"), D("\"Color\": [1, 2, 3, 4, 5]"),
            Deep(64), Deep(65), "", "null", "[]", "1", "\"a\"", "{} {}", "{} x", "{ } // c", "{", """{ "Game": "a", }""", """{ 'Game': "a" }""", """{ "x": "[[[[\"[[" }"""
        ];
        // Those that C# reads, or almost, and fails with later
        string[] crashing = ["""{ "Dummies": [ null ] }""", """{ "Materials": [ null ] }""", """{ "Materials": [ { "Textures": [ null ] } ] }""", """{ "Materials": [ { "GX": { "Items": null } } ] }""", D("\"Position\": [1e40]")];

        return new
        {
            Texts = texts.Select(text =>
            {
                var read = ModelDataTransfer.FromJson(text, out var error);
                return new { Text = text, Written = read == null ? null : ModelDataTransfer.ToJson(read), IsOther = error == LOC.Get("MODEL_Transfer_Not_Transfer_File") };
            }).ToArray(),
            Crashing = crashing.Select(text => new { Text = text, Read = Thrown(() => ModelDataTransfer.FromJson(text, out _)), Used = Thrown(() => Use(ModelDataTransfer.FromJson(text, out _))) }).ToArray()
        };
    }

    /// <summary>What an import and an export do with a file, as far as that needs no open model.</summary>
    private static void Use(ModelTransferFile file)
    {
        object Private(string name, object argument) => typeof(ModelDataTransfer).GetMethod(name, BindingFlags.NonPublic | BindingFlags.Static).Invoke(null, [argument]);
        foreach (var dummy in file.Dummies)
            _ = dummy.ParentBone;
        foreach (var material in file.Materials)
        {
            Private("ToTextures", material);
            if (material.GX != null)
                Private("ToGxList", material.GX);
        }
        ModelDataTransfer.ToJson(file);
    }

    private static string Thrown(Action action)
    {
        try
        {
            action();
            return null;
        }
        catch (Exception e)
        {
            return (e.InnerException ?? e).GetType().Name;
        }
    }

    #endregion
}
