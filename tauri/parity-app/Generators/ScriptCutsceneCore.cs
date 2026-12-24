using Havok;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.CutsceneEditor;
using StudioCore.Renderer;
using StudioCore.Utilities;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.ScriptCutsceneCoreFixtures;

/// <summary>
/// What the edits of the Cutscene Editor make of cutscenes: the MQB, the Havok files and the keys of the cameras after each of a
/// row of random edits, and what is saved at the end. The cutscenes are made up, with the skeletons of the fixtures of sb-anim.
/// </summary>
public sealed class ScriptCutsceneCore : IFixtureGenerator
{
    /// <summary>One that the game has.</summary>
    private static string NameOf(ProjectType game) => game == ProjectType.DS3 ? "s30_00_0010" : "s10_00_0010";

    public string Crate => "ed-cutscene";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ScriptCutsceneCore).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        // A build that uses the application's binaries doesn't have the class registries beside it
        HavokProfile.ResourceFolder = Path.GetFullPath(Path.Join(root, "../../src/Havok/Havok.Core/Res"));
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "../../src/Smithbox.Data"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(Environment.CurrentDirectory, "Assets"));
        // The random edits make cutscenes that no game can play, which are kept from being saved
        CFG.Current.Project.Project_Check_Files_On_Save = false;
        StudioCore.Smithbox.SbLoggerFactory ??= Microsoft.Extensions.Logging.LoggerFactory.Create(_ => { });

        var skeletons = Path.Join(root, "../crates/sb-anim/tests/fixtures/anim_codec");
        var temp = Directory.CreateTempSubdirectory("ScriptCutsceneCore").FullName;
        try
        {
            fixtures.Json("cutscene_core/runs.json", Runs(skeletons, temp).ToArray());
            fixtures.Json("cutscene_core/files.json", FileCases(skeletons, temp).ToArray());
        }
        finally
        {
            Directory.Delete(temp, true);
        }
        fixtures.Json("cutscene_core/keys.json", KeyCases().ToArray());
        fixtures.Json("cutscene_core/angles.json", Angles().ToArray());
        fixtures.Json("cutscene_core/names.json", Names());
        fixtures.Json("cutscene_core/meta.json", MetaTexts().ToArray());
    }

    private static uint Bits(float value) => BitConverter.SingleToUInt32Bits(value);

    private static uint[] Bits(Vector3 value) => [Bits(value.X), Bits(value.Y), Bits(value.Z)];

    private static uint[] Bits(Quaternion value) => [Bits(value.X), Bits(value.Y), Bits(value.Z), Bits(value.W)];

    private static string Hash(byte[] bytes) => bytes.Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL).ToString("x16");

    // ---- A cutscene

    private sealed class Maker(Random random)
    {
        public readonly Random Random = random;

        public float Float() => Random.Next(5) == 0 ? 0 : (Random.Next(-4000, 4001)) / 64f;

        public Vector3 Vector() => new(Float(), Float(), Float());

        public T Of<T>(params T[] values) => values[Random.Next(values.Length)];

        public MQB.Parameter Parameter(string name) => Random.Next(6) switch
        {
            0 => new() { Name = name, Type = MQB.Parameter.DataType.Int, Value = Random.Next(-3, 100) },
            1 => new() { Name = name, Type = MQB.Parameter.DataType.Float, Value = Float() },
            2 => new() { Name = name, Type = MQB.Parameter.DataType.Bool, Value = Random.Next(2) == 1 },
            3 => new() { Name = name, Type = MQB.Parameter.DataType.String, Value = $"text {Random.Next(10)}" },
            4 => new() { Name = name, Type = MQB.Parameter.DataType.UInt, Value = (uint)Random.Next(1000) },
            _ => new() { Name = name, Type = MQB.Parameter.DataType.Short, Value = (short)Random.Next(-100, 100) }
        };

        public MQB.Transform Key(float frame) => new()
        {
            Frame = frame, Translation = Vector(), Unk10 = Vector(), Unk1C = Vector(),
            Rotation = new Vector3(Float() / 40, Float() / 25, Float() / 40), Unk34 = Vector(), Unk40 = Vector(),
            Scale = Vector3.One, Unk58 = Vector(), Unk64 = Vector()
        };

        public MQB.Event Event(int id, int resource, int start, int duration, bool hasKeys)
        {
            var e = new MQB.Event
            {
                ID = id, ResourceIndex = resource, StartFrame = start, Duration = duration, Unk14 = Random.Next(3),
                Unk18 = Of(duration, duration, 7), Unk1C = duration, Unk20 = Random.Next(2),
                Parameters = Enumerable.Range(0, Random.Next(3)).Select(i => Parameter($"P{i}")).ToList(),
                Transforms = []
            };
            if (hasKeys)
            {
                var frames = Enumerable.Range(start, duration + 1).Where(f => f == start || f == start + duration || Random.Next(12) == 0);
                e.Transforms = frames.Select(f => Key(f)).ToList();
            }
            return e;
        }
    }

    private static MQB NewMqb(Maker maker, ProjectType game, string name)
    {
        var random = maker.Random;
        var mqb = new MQB
        {
            Name = name, Version = game == ProjectType.NR ? MQB.MQBVersion.Nightreign : MQB.MQBVersion.DarkSouls3,
            Framerate = maker.Of(30f, 30f, 60f, 0f), Resources = [], Cuts = [], ResourceDirectory = @"N:\TEST\data\Model\cutscene\"
        };
        var id = 1;

        int Resource(string resource, int type, int parent, string path = "")
        {
            mqb.Resources.Add(new MQB.Resource
            {
                Name = resource, Type = type, ParentIndex = parent, Path = path,
                Parameters = Enumerable.Range(0, random.Next(2)).Select(i => maker.Parameter($"R{i}")).ToList()
            });
            return mqb.Resources.Count - 1;
        }

        // Of both cuts
        var subtitle = Resource("subtitle_1", 27, -1);
        for (var c = 1; c <= 2; c++)
        {
            var last = random.Next(12, 40);
            var cut = new MQB.Cut { Name = $"cut{c * 10:D4}", Duration = last, Unk44 = random.Next(3), Timelines = [] };
            mqb.Cuts.Add(cut);

            int Timeline(int parent, params MQB.Event[] events)
            {
                cut.Timelines.Add(new MQB.Timeline
                {
                    ParentIndex = parent, Events = events.ToList(),
                    Parameters = Enumerable.Range(0, random.Next(2)).Select(i => maker.Parameter($"T{i}")).ToList()
                });
                return cut.Timelines.Count - 1;
            }

            int Model(int parent, int resource, int start, int duration)
            {
                var index = Timeline(parent, maker.Event(id++, resource, start, duration, true));
                cut.Timelines[index].Parameters.Add(new() { Name = "equipDispType", Type = MQB.Parameter.DataType.UInt, Value = 2u });
                return index;
            }

            var offset = Resource("offset.sib", 265, -1);
            var animation = Resource($"a{c}000", 266, -1, $@"N:\TEST\data\Model\cutscene\scn\{name}\{cut.Name}\hkx\a{c}000.HKT");
            var camera = Resource("first", 3, animation);
            var player = Resource("c0000_0000", 1, animation);
            var actor = Resource("second", 1, animation);

            var offsets = Timeline(-1, maker.Event(id++, offset, 0, last + 1, true));
            var animations = Timeline(offsets, maker.Event(id++, animation, 0, last + 1, false));
            Timeline(animations, maker.Event(id++, camera, 0, last / 2, true), maker.Event(id++, camera, last / 2, last + 1 - last / 2, true));
            Model(animations, player, random.Next(3), last - 3);
            var actors = Model(animations, actor, 0, last + 1);
            if (random.Next(2) == 0)
                Timeline(actors, maker.Event(id++, Resource($"effect_{c}", 104, actor), 3, 4, true));

            var first = maker.Event(id++, subtitle, 2, 5, false);
            first.Parameters.Add(new MQB.Parameter
            {
                Name = "Alpha", Type = MQB.Parameter.DataType.Float, Value = 1f,
                Sequences =
                [
                    new MQB.Parameter.Sequence
                    {
                        ValueType = MQB.Parameter.DataType.Float, PointType = 1, ValueIndex = 0,
                        Points = Enumerable.Range(0, 4).Select(i => new MQB.Parameter.Sequence.Point { Value = i / 3f, Unk08 = i, Unk10 = 2 + i * 1.5f, Unk14 = i }).ToList()
                    }
                ]
            });
            Timeline(-1, first, maker.Event(id++, Resource($"sound_{c}", 103, -1), last - 2, 3, false));

            // Without an offset
            if (c == 2)
            {
                var other = Resource("a2001", 266, -1, $@"N:\TEST\data\Model\cutscene\scn\{name}\{cut.Name}\hkx\a2001.HKT");
                var others = Timeline(-1, maker.Event(id++, other, 0, last + 1, false));
                Model(others, Resource("second", 1, other), 0, last + 1);
            }
        }
        return mqb;
    }

    private static HavokSceneTrack TrackOf(ProjectType game, byte[] hkx, string name) =>
        HavokAnimationReader.ReadScene(game, hkx, null).First(t => string.Equals(t.Skeleton.Name, name, StringComparison.OrdinalIgnoreCase));

    // ---- Runs

    private static IEnumerable<object> Runs(string skeletons, string temp)
    {
        var seed = 0;
        foreach (var (game, source, folder, extension, compression) in new[]
        {
            (ProjectType.ER, "er", "cutscene", "cutscenebnd", DCXType.DCX_DFLT_11000_44_9),
            (ProjectType.SDT, "sdt", "cutscene", "cutscenebnd", DCXType.DCX_DFLT_11000_44_9),
            (ProjectType.DS3, "ds3", "remo", "remobnd", DCXType.DCX_DFLT_10000_44_9),
            (ProjectType.AC6, "ac6", "cutscene", "cutscenebnd", DCXType.DCX_DFLT_11000_44_9),
            (ProjectType.NR, "nr", "cutscene", "cutscenebnd", DCXType.DCX_DFLT_11000_44_9)
        })
        {
            var hkx = File.ReadAllBytes(Path.Join(skeletons, $"{source}.hkx"));
            for (var i = 0; i < 4; i++, seed++)
                yield return new Run(new Maker(new Random(seed)), game, hkx, $"{folder}/{NameOf(game)}.{extension}.dcx", compression, Path.Join(temp, seed.ToString())).Play();
        }
    }

    /// <summary>New cutscenes made beside one, each as it is saved.</summary>
    private static IEnumerable<object> FileCases(string skeletons, string temp)
    {
        foreach (var (game, source, path, compression) in new[]
        {
            (ProjectType.ER, "er", "cutscene/s10_00_0010.cutscenebnd.dcx", DCXType.DCX_DFLT_11000_44_9),
            (ProjectType.DS3, "ds3", "remo/s30_00_0010.remobnd.dcx", DCXType.DCX_DFLT_10000_44_9)
        })
        {
            var hkx = File.ReadAllBytes(Path.Join(skeletons, $"{source}.hkx"));
            yield return new Run(new Maker(new Random(500 + (int)game)), game, hkx, path, compression, Path.Join(temp, $"files{game}")).MakeFiles();
        }
    }

    private sealed class Run
    {
        private readonly Maker Maker;
        private readonly ProjectType Game;
        private readonly string Name, GamePath, Folder;
        private readonly byte[] Data;
        private readonly ProjectEntry Project;
        private readonly CutsceneFile File;
        private CutsceneCutClipboard Copied;

        public Run(Maker maker, ProjectType game, byte[] hkx, string path, DCXType compression, string folder)
        {
            (Maker, Game, Name, GamePath, Folder) = (maker, game, NameOf(game), path, folder);
            var mqb = NewMqb(maker, game, Name);
            // The player is a copy of the second skeleton
            var second = TrackOf(game, hkx, "second");
            var player = new CutsceneNewActor("c0000_0000", "c0000", second.Skeleton, second.Clip, "a000", true);
            var files = new List<BinderFile> { new(Binder.FileFlags.Flag1, 100000000, $@"N:\TEST\data\INTERROOT_win64\{Name}\{Name}.mqb", mqb.Write()) };
            foreach (var animation in mqb.Resources.Where(r => r.Type == 266))
            {
                var cut = mqb.Cuts.First(c => animation.Path.Contains(c.Name));
                var place = Matrix4x4.CreateRotationY(maker.Float()) * Matrix4x4.CreateTranslation(maker.Vector());
                var data = CutsceneActorBuilder.AddToHavok(game, hkx, player, place, cut.Duration + 1, 1 / 30f, out _);
                var stem = animation.Name.ToLowerInvariant();
                files.Add(new BinderFile(Binder.FileFlags.Flag1, files.Count, $@"N:\TEST\data\INTERROOT_win64\{Name}\{cut.Name}\{stem}.hkx", data));
            }
            files.Add(new BinderFile(Binder.FileFlags.Flag1, files.Count, $@"N:\TEST\data\INTERROOT_win64\{Name}\other.bin", new byte[] { 1, 2, 3 }));
            Data = new BND4 { Version = "07D7R6", Files = files }.Write(compression);

            foreach (var part in new[] { "game", "project" })
                Directory.CreateDirectory(Path.Join(folder, part));
            var at = Path.Join(folder, "game", path);
            Directory.CreateDirectory(Path.GetDirectoryName(at));
            System.IO.File.WriteAllBytes(at, Data);
            Project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game, ProjectPath = Path.Join(folder, "project"), DataPath = Path.Join(folder, "game") } };
            Project.VFS = new ProjectVFS(Project);
            Project.VFS.Initialize();
            Project.Handler = new ProjectEditorHandler(Project);
            File = new CutsceneFile(new FileDictionaryEntry { Path = "/" + path, Filename = Name, Extension = Path.GetFileName(path).Split('.')[1] });
            if (!File.Load(Project))
                throw new Exception(File.LoadError);
        }

        private MQB Mqb => File.Mqb;

        public object Play()
        {
            var before = State();
            var steps = new List<object>();
            while (steps.Count < 14)
            {
                var (action, description) = Next();
                if (description == null)
                    continue;
                action?.Execute();
                steps.Add(new { Step = description, IsDone = action != null, After = State() });
            }
            var job = File.PrepareSave(Project) ?? throw new Exception("Not saved");
            var saves = new BackgroundSave();
            saves.Start([job]);
            saves.Finish();
            if (File.IsDirty)
                throw new Exception("Not saved");
            var saved = System.IO.File.ReadAllBytes(Path.Join(Folder, "project", GamePath));
            var keys = CutsceneCameraKeyStore.PathFor(Project, Name);
            return new
            {
                Game, Path = GamePath, Data = Convert.ToBase64String(Data), Before = before, Steps = steps,
                SavedFiles = Entries(saved),
                Keys = System.IO.File.Exists(keys) ? System.IO.File.ReadAllText(keys) : null
            };
        }


        /// <summary>The camera too where it is made from keys, because its clip isn't the same to the last bit.</summary>
        private object[] Entries(byte[] data) => BND4.Read(data).Files.Select(f =>
        {
            var bytes = f.Bytes.ToArray();
            var isBaked = File.CameraKeys.Cameras.Any(p => p.Value.Applies && f.Name.Replace('\\', '/').EndsWith($"{p.Key[..p.Key.LastIndexOf('/')]}.hkx", StringComparison.OrdinalIgnoreCase));
            return (object)new { f.ID, f.Name, Bytes = Hash(bytes), Camera = isBaked ? CameraOf(bytes) : null };
        }).ToArray();

        private object CameraOf(byte[] hkx)
        {
            var track = TrackOf(Game, hkx, "first");
            var clip = track.Clip;
            return Enumerable.Range(0, clip.FrameCount).Where(i => i % 3 == 0 || i == clip.FrameCount - 1).Select(frame =>
            {
                var x = clip.Sample(clip.BoneToTrack[0], frame);
                return Show((new HavokTransformData { Translation = x.Translation, Rotation = x.Rotation, Scale = x.Scale }, clip.SampleSlot(track.Skeleton, 0, frame)));
            }).ToArray();
        }

        public object MakeFiles()
        {
            var data = new CutsceneData(Project);
            data.Files.Add(File);
            var starter = CutsceneStarter.Strip(CutsceneCutOps.Copy(Project, File, Mqb.Cuts[1]));
            var stem = Name[..7];
            var made = new List<object>();

            void Made(string kind, EditorAction action, string name, CutsceneFile file = null)
            {
                action.Execute();
                file ??= data.Files.First(f => f.Name == name);
                var saves = new BackgroundSave();
                saves.Start([file.PrepareSave(Project)!]);
                saves.Finish();
                made.Add(new { Kind = kind, Name = name, file.Entry.Path, Files = Entries(System.IO.File.ReadAllBytes(Path.Join(Folder, "project", file.Entry.Path))) });
            }

            var suggested = data.SuggestName(File);
            Made("Blank", CutsceneFileOps.AddBlank(data, File, stem + "7001"), stem + "7001");
            Made("Starter", CutsceneFileOps.AddStarter(data, File, stem + "7002", starter), stem + "7002");
            Made("Copy", CutsceneFileOps.Paste(data, File, stem + "7003"), stem + "7003");
            Made("Rename", CutsceneFileOps.Rename(data, File, stem + "7004"), stem + "7004", File);
            return new
            {
                Game, Path = GamePath, Data = Convert.ToBase64String(Data), Suggested = suggested, OtherActors = Mqb.Cuts.Select(cut => CutsceneStarter.Describe(Mqb, cut)).ToArray(), Made = made,
                Listed = data.Files.Select(f => f.Name).ToArray(),
                Refusals = new[] { "", "s1_00_0010", stem + "7001", stem + "7003", Name, stem + "7009" }.Select(name => new { Name = name, Refusal = data.NameRefusal(File, name) }).ToArray()
            };
        }

        private object State() => new
        {
            Mqb = Hash(Mqb.Write()),
            // The working file and what camera keys apply to
            Havok = Mqb.Resources.Where(r => r.Type == 266).Select(r => r.Path).Distinct().Select(path =>
            {
                var resource = Mqb.Resources.First(r => r.Path == path);
                return File.GetHavokFile(resource) is { } bytes ? $"{Hash(bytes)} {Hash(File.GetBaseHavokFile(Project, resource))}" : null;
            }).ToArray(),
            Cameras = File.CameraKeys.Cameras.Where(p => p.Value.Applies || p.Value.Keys.Count > 0).OrderBy(p => p.Key, StringComparer.Ordinal)
                .Select(p => new { Id = p.Key.ToLowerInvariant(), Keys = Show(p.Value) }).ToArray()
        };

        private (EditorAction, object) Next()
        {
            var random = Maker.Random;
            var c = random.Next(Mqb.Cuts.Count);
            var cut = Mqb.Cuts[c];
            var events = cut.Timelines.SelectMany((t, i) => t.Events.Select((e, j) => (Timeline: i, Index: j, Event: e))).ToList();
            var (timeline, index, e) = events.Count > 0 ? events[random.Next(events.Count)] : default;
            switch (random.Next(17))
            {
                case 0:
                {
                    if (e == null) return default;
                    var copies = random.Next(2) == 0;
                    return (CutsceneMqbOps.Duplicate(File, cut, e, copies), new { Kind = "Duplicate", Cut = c, Timeline = timeline, Event = index, Copies = copies });
                }
                case 1:
                    if (e == null) return default;
                    return (CutsceneMqbOps.Delete(File, cut, e), new { Kind = "Delete", Cut = c, Timeline = timeline, Event = index });
                case 2:
                    return (CutsceneMqbOps.AddOffsets(File, cut), new { Kind = "AddOffsets", Cut = c });
                case 3:
                {
                    if (e == null) return default;
                    var duration = random.Next(1, 40);
                    return (new CutsceneEditAction(File, () => CutsceneMqbOps.SetDuration(e, duration), () => { }), new { Kind = "SetDuration", Cut = c, Timeline = timeline, Event = index, Duration = duration });
                }
                case 4:
                {
                    if (Mqb.Cuts.Count > 4) return default;
                    var name = CutsceneCutOps.SuggestName(File, c);
                    return (CutsceneCutOps.Add(File, c + 1, name), new { Kind = "AddCut", Cut = c, Name = name });
                }
                case 5:
                {
                    var name = Maker.Of("cut0099", "cut0020", "cut1234", "bad name", "CUT0010");
                    return (CutsceneCutOps.Rename(Project, File, cut, name), new { Kind = "RenameCut", Cut = c, Name = name });
                }
                case 6:
                    if (random.Next(3) > 0) return default;
                    return (CutsceneCutOps.Delete(Project, File, cut), new { Kind = "DeleteCut", Cut = c });
                case 7:
                    Copied = CutsceneCutOps.Copy(Project, File, cut);
                    return (null, new { Kind = "Copy", Cut = c });
                case 8:
                {
                    if (Copied == null || Mqb.Cuts.Count > 4) return default;
                    var name = CutsceneCutOps.SuggestName(File, c);
                    return (CutsceneCutOps.Paste(Project, File, c + 1, name, Copied), new { Kind = "Paste", Cut = c, Name = name });
                }
                case 9 or 10:
                {
                    if (events.Count == 0) return default;
                    var last = random.Next(1, 60);
                    var mode = Maker.Of(CutsceneLengthMode.Hold, CutsceneLengthMode.Loop, CutsceneLengthMode.Stretch);
                    var change = CutsceneLength.Gather(Project, File, cut, last, mode);
                    CutsceneLength.Encode(change);
                    var preview = change.Preview;
                    return (CutsceneLength.ToAction(Project, change), new
                    {
                        Kind = "SetLength", Cut = c, Last = last, Mode = mode.ToString(), preview.OldLast, preview.Extended, Trimmed = preview.Trimmed.Count,
                        Removed = preview.Removed.Count, preview.KeysDropped, preview.CameraKeysDropped, change.Problems, change.Written
                    });
                }
                case 11:
                {
                    if (e == null || Mqb.Resources[e.ResourceIndex].Type != 1) return default;
                    var value = random.Next(3);
                    var actor = e.ResourceIndex;
                    return (CutsceneActorOps.SetEquipDispType(File, actor, value), new { Kind = "SetEquipDispType", Resource = actor, Value = value });
                }
                case 12:
                {
                    if (e == null || Mqb.Resources[e.ResourceIndex].Type != 1 || random.Next(2) == 0) return default;
                    var actor = e.ResourceIndex;
                    return (CutsceneActorOps.Remove(File, cut, actor), new { Kind = "RemoveActor", Cut = c, Resource = actor });
                }
                case 13:
                    return AddActor(c, cut, events);
                case 14:
                {
                    if (e == null || Mqb.Resources[e.ResourceIndex].Type != 1) return default;
                    var actor = Mqb.Resources[e.ResourceIndex];
                    var hkt = Mqb.Resources[actor.ParentIndex];
                    var turn = Maker.Float();
                    var by = Maker.Vector();
                    var delta = Matrix4x4.CreateRotationY(turn) * Matrix4x4.CreateTranslation(by);
                    byte[] Move(byte[] hkx) => CutsceneActorBuilder.MoveRoot(Game, hkx, actor.Name, delta, out _);
                    var (havok, original) = (File.GetHavokFile(hkt), File.GetBaseHavokFile(Project, hkt));
                    if (havok == null) return default;
                    return (CutsceneActorOps.Move(Project, File, hkt, Move(havok), Move(original)), new { Kind = "MoveActor", Resource = e.ResourceIndex, Turn = Bits(turn), By = Bits(by) });
                }
                case 15:
                {
                    var scene = CutsceneScene.Prepare(Project, File, c);
                    var (to, facing) = (Maker.Vector(), Maker.Float() * 4);
                    var pose = CutscenePlayerPlacement.Player(scene) is { } player ? CutscenePlayerPlacement.Pose(scene, player) : (Vector3.Zero, 0f);
                    return (CutscenePlayerPlacement.MoveTo(File, scene, to, facing), new { Kind = "MovePlayer", Cut = c, To = Bits(to), Facing = Bits(facing), At = Bits(pose.Item1), AtFacing = Bits(pose.Item2) });
                }
                default:
                    return SetKeys(c);
            }
        }

        private (EditorAction, object) AddActor(int c, MQB.Cut cut, List<(int Timeline, int Index, MQB.Event Event)> events)
        {
            var random = Maker.Random;
            var animations = events.Where(e => Mqb.Resources[e.Event.ResourceIndex].Type == 266).ToList();
            var data = new CutsceneData(Project);
            if (animations.Count == 0 || CutsceneActorOps.FindTemplate(data, Mqb, cut) is not { } template)
                return default;
            var (timeline, index, e) = animations[random.Next(animations.Count)];
            var hkt = Mqb.Resources[e.ResourceIndex];
            var (havok, original) = (File.GetHavokFile(hkt), File.GetBaseHavokFile(Project, hkt));
            if (havok == null)
                return default;
            var names = HavokAnimationReader.ReadScene(Game, havok, null).Select(t => t.Skeleton.Name);
            var second = TrackOf(Game, havok, "second");
            var actor = new CutsceneNewActor(CutsceneActorBuilder.SuggestName(Mqb, names, "c2130"), "c2130", second.Skeleton, second.Clip, "a000", random.Next(2) == 0);
            var (at, facing, frame) = (Maker.Vector(), Maker.Float() * 4, random.Next(10));
            var place = CutsceneActorBuilder.Solve(actor, frame, 1 / 30f, at, facing);
            var frames = cut.Duration + 1;
            byte[] Add(byte[] hkx) => CutsceneActorBuilder.AddToHavok(Game, hkx, actor, place, frames, 1 / 30f, out _);
            int? equip = random.Next(2) == 0 ? random.Next(3) : null;
            return (CutsceneActorOps.Add(Project, File, cut, e.ResourceIndex, e, actor.Name, template, Add(havok), Add(original), equip), new
            {
                Kind = "AddActor", Cut = c, Timeline = timeline, Event = index, actor.Name, Loops = actor.Loop, At = Bits(at), Facing = Bits(facing), Frame = frame, Frames = frames, Equip = equip
            });
        }

        private (EditorAction, object) SetKeys(int c)
        {
            var random = Maker.Random;
            var scene = CutsceneScene.Prepare(Project, File, c);
            var camera = scene.Cameras.FirstOrDefault(x => x.BaseSkeleton != null && x.BaseClip != null);
            if (camera == null)
                return default;
            var before = camera.Keys;
            if (random.Next(2) == 0)
            {
                var clip = new CameraClip { FovDegrees = 30 + random.Next(60), Aspect = Maker.Of(16f / 9f, 1f), CaptureRate = Maker.Of(30f, 10f, 0f) };
                var time = 0f;
                for (var i = random.Next(2, 9); i > 0; i--)
                {
                    var rotation = Quaternion.CreateFromYawPitchRoll(Maker.Float() / 20, Maker.Float() / 60, Maker.Float() / 60);
                    clip.Samples.Add(new CameraClipSample { Time = time, Position = Maker.Vector(), Rotation = rotation });
                    time += random.Next(1, 8) / 30f;
                }
                var (start, fit, step) = (random.Next(8), random.Next(2) == 0, random.Next(2) == 0 ? random.Next(1, 6) : CutsceneCameraClipImport.DefaultKeyStep(clip, scene.Framerate));
                var result = CutsceneCameraClipImport.Build(clip, scene, camera, before, start, fit, step);
                return (new CutsceneCameraKeysAction(File, camera.KeyId, before, result.Keys), new
                {
                    Kind = "Import", Cut = c, Camera = camera.ResourceIndex, Start = start, Fit = fit, Step = step, DefaultStep = CutsceneCameraClipImport.DefaultKeyStep(clip, scene.Framerate),
                    result.FirstFrame, result.LastFrame, result.Truncated, Fov = Bits(clip.FovDegrees), Aspect = Bits(clip.Aspect), Rate = Bits(clip.CaptureRate),
                    Samples = clip.Samples.Select(s => new[] { Bits(s.Time) }.Concat(Bits(s.Position)).Concat(Bits(s.Rotation)).ToArray()).ToArray()
                });
            }
            var keys = RandomKeys(Maker, scene.FrameCount);
            return (new CutsceneCameraKeysAction(File, camera.KeyId, before, keys), new { Kind = "SetKeys", Cut = c, Camera = camera.ResourceIndex, Keys = Show(keys) });
        }
    }

    // ---- Keys

    private static CutsceneCameraKeys RandomKeys(Maker maker, int frames)
    {
        var random = maker.Random;
        var keys = new CutsceneCameraKeys
        {
            Mode = maker.Of(Enum.GetValues<CutsceneCameraMode>()),
            Format = maker.Of(Enum.GetValues<HavokClipFormat>())
        };
        foreach (var frame in Enumerable.Range(0, frames).OrderBy(_ => random.Next()).Take(random.Next(5)))
            keys.Keys.Add(new CutsceneCameraKey
            {
                Frame = frame, Position = maker.Vector(), Rotation = maker.Vector(), FovDegrees = maker.Float() / 4,
                Interpolation = maker.Of(Enum.GetValues<CutsceneKeyInterpolation>())
            });
        keys.Sort();
        return keys;
    }

    private static object Show(CutsceneCameraKeys keys) => new
    {
        Mode = keys.Mode.ToString(), Format = keys.Format.ToString(),
        Keys = keys.Keys.Select(k => new { k.Frame, Values = Bits(k.Position).Concat(Bits(k.Rotation)).Append(Bits(k.FovDegrees)).ToArray(), Interpolation = k.Interpolation.ToString() }).ToArray()
    };

    private static uint[] Show((HavokTransformData Bone, float Fov) pose) =>
        Bits(pose.Bone.Translation).Concat(Bits(pose.Bone.Rotation)).Concat(Bits(pose.Bone.Scale)).Append(Bits(pose.Fov)).ToArray();

    /// <summary>Where a camera is between its keys, and the key made of where it is.</summary>
    private static IEnumerable<object> KeyCases()
    {
        var maker = new Maker(new Random(77));
        for (var i = 0; i < 60; i++)
        {
            var keys = RandomKeys(maker, 30);
            var bone = new HavokTransformData { Translation = maker.Vector(), Rotation = RandomRotation(maker), Scale = Vector3.One };
            var fov = maker.Of(0f, 0.7f, 1.2f);
            yield return new
            {
                Keys = Show(keys), Base = Show((bone, fov)),
                Poses = new[] { 0, 0.5f, 3, 7.25f, 15, 28.9f, 40 }.Select(frame =>
                {
                    var pose = keys.Evaluate(frame, bone, fov);
                    var previous = keys.Keys.Count > 0 ? keys.Keys[0] : null;
                    var key = keys.KeyFor((int)frame, pose.Bone, pose.Fov, bone, fov, previous);
                    return new { Frame = Bits(frame), Pose = Show(pose), Key = Bits(key.Position).Concat(Bits(key.Rotation)).Append(Bits(key.FovDegrees)).ToArray(), Nearest = keys.Nearest((int)frame)?.Frame };
                }).ToArray()
            };
        }
    }

    private static Quaternion RandomRotation(Maker maker) => Quaternion.Normalize(new Quaternion(maker.Float(), maker.Float(), maker.Float(), maker.Float() + 0.01f));

    private static IEnumerable<object> Angles()
    {
        var maker = new Maker(new Random(78));
        for (var i = 0; i < 80; i++)
        {
            var rotation = RandomRotation(maker);
            var degrees = i % 8 == 0 ? new Vector3(maker.Of(90, -90), maker.Float(), 0) : maker.Vector();
            var (forward, up) = (Vector3.Transform(Vector3.UnitZ, rotation), Vector3.Transform(Vector3.UnitY, rotation));
            yield return new
            {
                Rotation = Bits(rotation), Degrees = Bits(degrees),
                FromAngles = Bits(CutsceneCameraRotation.FromAngles(degrees)), ToAngles = Bits(CutsceneCameraRotation.ToAngles(rotation)),
                FromLocal = Bits(CutsceneCameraRotation.FromLocalAngles(degrees)), ToLocal = Bits(CutsceneCameraRotation.ToLocalAngles(rotation)),
                Forward = Bits(forward), Up = Bits(up), FromView = Bits(CutsceneCameraRotation.FromView(forward, up)),
                Wrap = Bits(CutscenePlayerPlacement.WrapRadians(degrees.X)), Normalize = Bits(CutscenePlayerPlacement.NormalizeDegrees(degrees.Y * 30)),
                Facing = Bits(CutscenePlayerPlacement.FacingOf(Matrix4x4.CreateFromQuaternion(rotation)))
            };
        }
    }

    private static IEnumerable<object> MetaTexts()
    {
        var meta = CutsceneMeta.Load();
        if (meta.Fields.Count == 0)
            throw new Exception("No meta");
        string[] made = ["beginToneMapBank", "BEGINHDRumbleBank", "beginLightSetAllID", "endLightSetId", "endABCDefId", "primDispMask_12", "primDispMaskId_3", "primDispMaskValue_0", "dispMask7", "dispMask", "beginBank", "nothing", ""];
        foreach (var name in meta.Fields.Where((_, i) => i % 20 == 0).Select(f => f.Field).Append(meta.Fields[0].Field.ToUpperInvariant()).Concat(made))
            yield return new { Parameter = name, Name = meta.NameOf(name), Description = meta.DescriptionOf(name) };
    }

    // ---- Names

    private static object Names()
    {
        string[] paths = [@"N:\GR\data\cutscene\s10_00_0020\cut0010\a0000.hkx", @"x/CUT0020/hkx/A.B.HKT", "cut0010", "a.hkx", "", @"a\cut\b", @"cut1\cut2\c", @"\\cut0010\\x", "cut0010/.hkx"];
        string[] cuts = ["cut0010", "CUT0010", "cut001", "cut00100", "cut9999", "xcut0010", "cut0010 ", "cutabcd"];
        string[] actors = ["c2130_0000", "c0000_0001", "c2130", "c2130_0000_2", "C2130_0000", "o1234_0000", "", "c2130_00"];
        string[] names = ["s10_00_0010", "S10_00_0010", "s1_00_0010", "s10_00_00100", "s10_00_0010x", ""];
        var pattern = (System.Text.RegularExpressions.Regex)typeof(CutsceneData).GetFields(BindingFlags.NonPublic | BindingFlags.Static).First(f => f.FieldType == typeof(System.Text.RegularExpressions.Regex)).GetValue(null);
        return new
        {
            Folders = paths.Select(p => new { Path = p, Folder = CutsceneFile.CutFolderOf(p), Replaced = CutsceneFile.ReplaceFolder(p, "cut0010", "cut0077") }).ToArray(),
            Cuts = cuts.Select(n => new { Name = n, Number = CutsceneCutOps.CutNumber(n) }).ToArray(),
            Actors = actors.Select(n => new { Name = n, Parts = CutsceneCast.PartNames(n).ToArray() }).ToArray(),
            Names = names.Select(n => new { Name = n, IsMatch = pattern.IsMatch(n) }).ToArray()
        };
    }
}
