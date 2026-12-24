using System.Globalization;
using System.IO.Compression;
using System.Numerics;
using System.Reflection;
using System.Text;
using System.Text.RegularExpressions;
using Havok;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.AnimationEditor;
using StudioCore.Interface;
using StudioCore.Renderer;
using StudioCore.Utilities;
using StudioCore.Utilities.Interchange;
using Binder = SoulsFormats.Binder;

namespace Smithbox.Parity.HavokAnimSession;

/// <summary>
/// Characters and objects of small projects in the Animation Editor's bank (session_*.json): what C# lists of them, what it saves of some edits and
/// exports, and what it opens afterwards. With them are the presets for retargeting (presets.json). The anibnds are those of RendererAnimationData.
/// File contents are in Base64.
/// </summary>
public sealed class HavokAnimSession : IFixtureGenerator
{
    public string Crate => "ed-animation";

    private const int First = 1000000000;

    private sealed record Case(string Name, ProjectType Game, string Character, TAE.TAEFormat Tae, AnimatedModelKind Kind = AnimatedModelKind.Character);

    private static readonly Case[] Cases =
    [
        new("des", ProjectType.DES, "c2040", TAE.TAEFormat.DES), new("ds1r", ProjectType.DS1R, "c3300", TAE.TAEFormat.DS1), new("ds3", ProjectType.DS3, "c2050", TAE.TAEFormat.DS3),
        new("sdt", ProjectType.SDT, "c0000", TAE.TAEFormat.SDT), new("er", ProjectType.ER, "c2041", TAE.TAEFormat.SDT),
        new("object", ProjectType.DS3, "o000100", TAE.TAEFormat.DS3, AnimatedModelKind.Asset)
    ];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(HavokAnimSession).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        HavokProfile.ResourceFolder = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Havok", "Havok.Core", "Res"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        CFG.Current.Project.Project_Scan_Directory_For_Additions = true;
        LOC.Setup();
        LOC.Load();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(b => b.AddProvider(new ErrorLog()));

        foreach (var item in Cases)
        {
            var temp = Directory.CreateTempSubdirectory("HavokAnimSession").FullName;
            try
            {
                fixtures.Json($"session_{item.Name}.json", Run(item, Path.Join(fixtures.Directory, "../../../sb-resources/tests/fixtures/animation_data/anibnds"), temp));
            }
            finally
            {
                Directory.Delete(temp, true);
            }
        }

        fixtures.Json("presets.json", Presets());
    }

    /// <summary>Shows what C# couldn't read or save.</summary>
    private sealed class ErrorLog : ILoggerProvider, ILogger
    {
        public ILogger CreateLogger(string name) => this;
        public IDisposable BeginScope<T>(T state) => null;
        public bool IsEnabled(LogLevel level) => level >= LogLevel.Warning;
        public void Log<T>(LogLevel level, EventId id, T state, Exception error, Func<T, Exception, string> format)
        {
            if (IsEnabled(level))
                Console.Error.WriteLine($"{format(state, error)} {error?.Message}");
        }
        public void Dispose() { }
    }

    private static SortedDictionary<string, byte[]> Read(string folder) => new(Directory.GetFiles(folder, "*", SearchOption.AllDirectories)
        .ToDictionary(f => Path.GetRelativePath(folder, f).Replace('\\', '/'), File.ReadAllBytes), StringComparer.Ordinal);

    private static byte[] Tae(Case item, int category)
    {
        var tae = new TAE { Format = item.Tae, BigEndian = item.Game == ProjectType.DES, ID = 1, Flags = [1, 0, 1, 2, 2, 1, 1, 1], EventBank = 1, SkeletonName = "s", SibName = "s", Animations = [] };
        TAE.Event Event(float start, float end, int type, params int[] fields) =>
            new(start, end, type, 0, fields.SelectMany(BitConverter.GetBytes).ToArray(), tae.BigEndian);
        TAE.Animation Add(long id, TAE.Animation.AnimMiniHeader header, params TAE.Event[] events)
        {
            var animation = new TAE.Animation(id, header, "x.hkx");
            animation.Events.AddRange(events);
            tae.Animations.Add(animation);
            return animation;
        }

        var standard = new TAE.Animation.AnimMiniHeader.Standard();
        Add(0, standard, Event(0, 0.5f, 16, 1, 2));
        // The first two frames of the rise only
        Add(3500, standard, Event(0, 0.07f, 0, 27, 0, 0, 0), Event(0.1f, 0.2f, 0, 3, 0, 0, 0), Event(0, 1, 96, 5, 6, 7, 8));
        Add(3501, standard, Event(0, 0.25f, 0, 27, 0, 0, 0));
        Add(3502, new TAE.Animation.AnimMiniHeader.ImportOtherAnim { ImportFromAnimID = 3503 });
        Add(3503, new TAE.Animation.AnimMiniHeader.ImportOtherAnim { ImportFromAnimID = 3501 });
        Add(3504, new TAE.Animation.AnimMiniHeader.ImportOtherAnim { ImportFromAnimID = 9999 });
        Add(3505, new TAE.Animation.AnimMiniHeader.Standard { ImportsHKX = true, ImportHKXSourceAnimID = 3000 });
        _ = category;
        return tae.Write();
    }

    private static byte[] AddFiles(Case item, byte[] data, params BinderFile[] files)
    {
        // Another clip, as most have one only
        void AddClip(List<BinderFile> all)
        {
            var clip = all.FirstOrDefault(f => f.Name.EndsWith(item.Game == ProjectType.DS1R ? "a00_3000.hkx" : "_003000.hkx") || f.Name.EndsWith("a000_000000.hkx"));
            if (clip != null) all.Add(new BinderFile(clip.Flags, clip.ID + 7, clip.Name.Replace("0.hkx", "7.hkx"), clip.Bytes));
        }

        if (AnimationPackage.UsesLegacyBinders(item.Game))
        {
            var bnd3 = BND3.Read(data);
            bnd3.Files.AddRange(files);
            AddClip(bnd3.Files);
            return bnd3.Write();
        }
        var bnd4 = BND4.Read(data);
        // The check of what is written finds no compendium in a compressed one
        foreach (var file in bnd4.Files.Where(f => f.Name.EndsWith(".compendium") && DCX.Is(f.Bytes))) file.Bytes = DCX.Decompress(file.Bytes).ToArray();
        bnd4.Files.AddRange(files);
        AddClip(bnd4.Files);
        return bnd4.Write();
    }

    private static object Run(Case item, string anibnds, string temp)
    {
        var isAsset = item.Kind == AnimatedModelKind.Asset;
        var from = Path.Join(anibnds, isAsset ? "ds3" : item.Name);
        foreach (var file in Directory.GetFiles(Path.Join(from, isAsset ? "asset" : "chr")))
        {
            var data = File.ReadAllBytes(file);
            // Which is no binder
            if (Path.GetFileName(file).StartsWith("c20500")) continue;
            var time = new BinderFile(Binder.FileFlags.Flag1, 3000001, @"N:\DATA\chr\tae\a01.tae", Tae(item, 1));
            var empty = new BinderFile(Binder.FileFlags.Flag1, 3000002, @"N:\DATA\chr\tae\a02.TAE", Array.Empty<byte>());
            var named = new BinderFile(Binder.FileFlags.Flag1, 3000000, @"N:\DATA\chr\tae\a00.TAE", Tae(item, 0));
            if (isAsset)
            {
                var container = BND4.Read(data);
                var nested = container.Files.First(f => f.Name.EndsWith("o000100.anibnd.dcx"));
                nested.Bytes = AddFiles(item, nested.Bytes.ToArray(), named, empty, time);
                data = container.Write();
            }
            else if (Path.GetFileName(file).StartsWith($"{(item.Name == "er" ? "c2000" : item.Character)}.anibnd.dcx"))
            {
                data = AddFiles(item, data, named, empty, time);
            }
            foreach (var place in new[] { "game", "project" })
            {
                // Demon's Souls has a folder for each character
                var path = Path.Join(temp, place, isAsset ? "obj" : item.Game == ProjectType.DES ? $"chr/{Path.GetFileName(file)[..5]}" : "chr", Path.GetFileName(file));
                Directory.CreateDirectory(Path.GetDirectoryName(path));
                File.WriteAllBytes(path, data);
            }
        }
        if (item.Game is ProjectType.DS3 or ProjectType.ER && !isAsset)
        {
            var behavior = new BND4 { Version = "07D7R6", Files = [
                new BinderFile(Binder.FileFlags.Flag1, 1, @"N:\DATA\chr\graph.hkx", Encoding.Latin1.GetBytes("\u00ffaa000_003001\0a001_000000a01_0000")),
                new BinderFile(Binder.FileFlags.Flag1, 2, @"N:\DATA\chr\names.txt", Encoding.Latin1.GetBytes("a000_003000"))] };
            File.WriteAllBytes(Path.Join(temp, "project/chr", $"{(item.Name == "er" ? "c2000" : item.Character)}.behbnd.dcx"), behavior.Write(DCX.Type.DCX_DFLT_10000_44_9));
        }
        var inputs = Read(temp);

        var entry = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = item.Game, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game") }
        };
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        entry.Locator = new ProjectFileLocator(entry);
        entry.Locator.Initialize(null, true).Wait();
        entry.Handler = new ProjectEditorHandler(entry);

        using var bank = new AnimationEditorBank(entry);
        bank.StartAssetScan();
        while (!bank.AssetScanDone) Thread.Sleep(2);
        if (bank.Open(item.Character, item.Kind, out var reason) == null) throw new Exception($"{item.Name}: {reason}");
        var opened = Describe(bank);

        var character = bank.Character;
        var source = character.Clips.First(c => bank.Get(c) != null);
        var edited = bank.Get(source).Clone();
        Edit(edited);
        bank.SetEdited(source, edited);

        // Another name of either form, with what the edited one is. It rises
        var created = bank.CreateClip(source, "a00_3500", out reason) ?? throw new Exception(reason);
        var risen = edited.Clone();
        var frames = risen.Frames.Length;
        risen.Up = new Vector4(0, 2, 0, 0);
        risen.RootMotion = Enumerable.Range(0, frames).Select(f => new Vector4(f, f * 0.12f, -f, f * 0.1f)).ToArray();
        risen.ImportedFrom = null;
        bank.SetClipListed(created, true);
        bank.SetEdited(created, risen);
        var again = bank.CreateClip(created, "A001_003501", out reason) ?? throw new Exception(reason);
        bank.SetClipListed(again, true);
        bank.SetEdited(again, risen.Clone());
        var names = new[] { "a00_3500", "a000_003501", "a00_350", "x000_003501", "  a000_000007 ", "a000_300000", "a999_9999" }.Select(name =>
        {
            var clip = bank.CreateClip(source, name, out var problem);
            return new { Name = name, Clip = clip == null ? null : $"{clip.Name}|{clip.AnimationId}|{clip.BinderId}|{clip.FileName}", Problem = problem };
        }).ToArray();
        var free = character.Clips.Select(bank.NextFreeName).ToArray();
        var deleted = character.Clips.Last(c => c != source && !c.IsNew);
        bank.SetClipDeleted(deleted, true);

        var gravity = new[] { created, again }.Concat(character.Clips).Concat([source]).Select(c => Gravity(bank, c)).ToArray();
        var work = Describe(bank);
        bank.Save(out var failures);
        if (failures.Count > 0) throw new Exception(failures[0]);
        var saved = Work(temp);
        var binders = bank.UnexportedBinders.ToArray();
        bank.Export(out failures);
        if (failures.Count > 0) throw new Exception(failures[0]);

        return new
        {
            Game = (int)item.Game, item.Character, Kind = item.Kind.ToString(), Files = inputs.ToDictionary(f => f.Key, f => Convert.ToBase64String(f.Value)),
            bank.Characters, bank.Assets, Opened = opened, Edited = source.Name, Deleted = deleted.Name, Names = names, Free = free, Gravity = gravity, Work = work,
            Saved = saved, Binders = binders, ExportedWork = Work(temp), Exported = binders.ToDictionary(b => b, b => Files(item, File.ReadAllBytes(Path.Join(temp, "project", b)))),
            Again = Describe(bank)
        };
    }

    private static void Edit(EditableClip clip)
    {
        var last = clip.Frames.Length - 1;
        var turn = Quaternion.Normalize(new Quaternion(0.1f, -0.2f, 0.3f, 0.9f));
        clip.Layers =
        [
            new OffsetLayer
            {
                Keys = new()
                {
                    [0] = [new(0, turn, new Vector3(0.1f, 1e-7f, 12345678)), new(1, Quaternion.Identity, Vector3.Zero, BoneOffsetEase.Hold), new(last, Quaternion.Conjugate(turn), Vector3.UnitX, BoneOffsetEase.Linear)],
                    [EditableClip.RootTrack] = [new(0, Quaternion.Identity, new Vector3(1, 0, 0.5f))]
                }
            },
            new OffsetLayer { Name = "Ünter <\"&'+`> 骨", Weight = 0.35f, Mute = false, Solo = false, Mask = [1, EditableClip.RootTrack], Keys = new() { [1] = [new(1, turn, Vector3.Zero)], [0] = [new(0, turn, Vector3.One)] } },
            new OffsetLayer { Name = "Muted", Mute = true, Mask = [], Keys = new() { [1] = [new(1, turn, Vector3.One)] } }
        ];
        clip.ActiveLayer = 1;
        clip.OffsetEase = BoneOffsetEase.Linear;
        clip.ImportedFrom = new ClipImportSource(@"C:\Tänze\walk.fbx", "Take 1", InterchangeHandedness.FlipX, ImportRootMotion.FromBone, ImportMissingBones.RestPose, true, null, "Hips");
    }

    private static object Describe(AnimationEditorBank bank)
    {
        var character = bank.Character;
        return new
        {
            character.Name, character.SetName, character.ContainerPath, character.BinderPaths,
            Clips = character.Clips.Select(c => $"{c.Name}|{c.AnimationId}|{c.BinderId}|{c.BinderPath}|{c.FileName}|{Flag(c.IsNew)}{Flag(bank.IsEdited(c))}{Flag(bank.IsUnsaved(c))}{Flag(bank.IsUnexported(c))}|{Flag(character.IsUsed(c.AnimationId))}").ToArray(),
            Deleted = bank.DeletedClips.Select(c => c.Name).ToArray(), bank.HasUnsavedChanges, bank.HasUnexportedChanges,
            Contents = character.Clips.Select(c => Content(bank.Get(c))).ToArray(),
            Vanilla = character.Clips.Select(c => Content(bank.GetCompare(c, AnimationCompareSource.Vanilla))).ToArray(),
            Behaviors = character.BehaviorClips?.Order().ToArray(),
            Events = character.TimeActs.AnimationIds.Order().Select(id =>
                $"{id}<{character.TimeActs.ImportedFrom(id)}: {string.Join(", ", character.TimeActs.For(id).Select(e => $"{character.TimeActs.NameOf(e.Type)} {e.Start}-{e.End} {e.FirstField}"))}").ToArray()
        };
    }

    private static string Flag(bool value) => value ? "1" : "0";

    /// <summary>The numbers of a clip with its keys baked in, rounded as another program may differ in the last digits.</summary>
    private static string Content(EditableClip clip)
    {
        if (clip == null) return null;
        var baked = clip.HasOffsets ? clip.Baked() : clip;
        var pose = string.Join(";", new[] { 0, baked.Frames.Length / 2, baked.Frames.Length - 1 }.SelectMany(f => baked.Frames[f].Select(t => string.Join(",",
            new[] { t.Translation.X, t.Translation.Y, t.Translation.Z, t.Rotation.X, t.Rotation.Y, t.Rotation.Z, t.Rotation.W, t.Scale.X }.Select(v => v.ToString("G9"))))));
        return $"{baked.Frames.Length}|{baked.TrackCount}|{baked.FrameDuration}|{baked.BlendMode}|{string.Join(",", baked.TrackToBone)}|{clip.Layers.Count}|{clip.ActiveLayer}|{pose}|{(baked.RootMotion == null ? "-" : string.Join(";", baked.RootMotion.Select(m => $"{m.X:G9},{m.Y:G9},{m.Z:G9},{m.W:G9}")))}";
    }

    private static object Gravity(AnimationEditorBank bank, AnimationClipSource source)
    {
        var clip = bank.Get(source);
        if (clip == null) return null;
        var result = bank.Character.Gravity.Check(source.AnimationId, clip, out var rise);
        return new
        {
            source.Name, bank.Character.Gravity.Supported, Flag = $"{bank.Character.Gravity.Flag}", Result = result.ToString(), Rise = $"{rise.First}-{rise.Peak} {rise.Height:G4}",
            Suggested = AnimationGravityCheck.SuggestedWindow(clip)?.End, Windows = bank.Character.Gravity.WindowsText(source.AnimationId, clip.FrameDuration)
        };
    }

    /// <summary>The work files, those of the frames without their compression.</summary>
    private static Dictionary<string, string> Work(string temp) => Read(Path.Join(temp, "project/.smithbox/Animations")).ToDictionary(f => f.Key, f =>
    {
        if (!f.Key.EndsWith(".bin")) return Encoding.UTF8.GetString(f.Value);
        using var gzip = new GZipStream(new MemoryStream(f.Value), CompressionMode.Decompress);
        using var plain = new MemoryStream();
        gzip.CopyTo(plain);
        return Convert.ToBase64String(plain.ToArray());
    });

    private static string[] Files(Case item, byte[] data)
    {
        IBinder Open(byte[] data) => AnimationPackage.UsesLegacyBinders(item.Game) ? BND3.Read(data) : BND4.Read(data);
        IEnumerable<string> Of(byte[] data)
        {
            foreach (var file in Open(data).Files)
            {
                var bytes = file.Bytes.ToArray();
                var type = DCX.Type.None;
                var plain = DCX.Is(bytes) ? DCX.Decompress(bytes, out type).ToArray() : bytes;
                yield return $"{file.ID}|{file.Name}|{file.Flags}|{type}|{(plain.AsSpan().StartsWith("BND"u8) ? "" : Hash(plain))}";
                if (plain.AsSpan().StartsWith("BND"u8))
                {
                    foreach (var line in Of(bytes)) yield return "  " + line;
                }
            }
        }
        DCX.Decompress(data, out DCX.Type outer);
        return Of(data).Prepend($"{outer}").ToArray();
    }

    private static string Hash(byte[] bytes) => bytes.Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL).ToString("x16");

    private static object Presets()
    {
        var temp = Directory.CreateTempSubdirectory("HavokAnimSession").FullName;
        try
        {
            string Save(AnimationRetargetPreset preset)
            {
                var path = Path.Join(temp, "preset.json");
                preset.Save(path);
                return File.ReadAllText(path);
            }

            string[][] joints = [[], ["mixamorig:Hips", "mixamorig:Spine"], ["Bip01 Pelvis", "ß-_9", "骨𝕏"], ["𝕏é骨 x"]];
            return new
            {
                Empty = Save(new AnimationRetargetPreset()),
                Full = Save(new AnimationRetargetPreset
                {
                    Bones = new() { ["R_Hand"] = "RightHand", ["Pelvis"] = "", ["Ä"] = "骨" }, Scale = 1.05f, RootMotion = false, MasterOffset = [0, -0.5f, 1e-7f], LevelFirstFrame = true
                }),
                Keys = joints.Select(j => new { Joints = j, Key = AnimationRetargetPreset.FileSkeletonKey(j) }).ToArray()
            };
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }
}
