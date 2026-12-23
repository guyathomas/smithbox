using System.Globalization;
using System.Reflection;
using System.Text;
using System.Text.Json;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MetadataEditor;
using StudioCore.Editors.SoundEditor;
using StudioCore.Interface;
using Binder = SoulsFormats.Binder;

namespace Smithbox.Parity.SoundRandomFixtures;

/// <summary>Random projects with sounds, for the check of ed-sound. Made from ScriptSoundBackend.cs.</summary>
public sealed class SoundRandom : IFixtureGenerator
{
    public string Crate => "ed-sound";

    private Random _random;

    private sealed record Op(string Kind, string Bank = "", uint Media = 0);
    private sealed record Case(string Name, ProjectType Game, Dictionary<string, byte[]> Files, string[] Searches, (long Number, int? Type)[] Finds, int Rounds, List<string> Notes);

    private static readonly JsonSerializerOptions Json = new() { IncludeFields = true, WriteIndented = true, Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(SoundRandom).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current = new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        LOC.Setup();
        LOC.Load();
        var output = Environment.GetEnvironmentVariable("RANDOM_OUT");
        Directory.CreateDirectory(output);
        if (Environment.GetEnvironmentVariable("HAND") == "1")
        {
            _random = new Random(1);
            foreach (var one in Hand())
            {
                var temp = Directory.CreateTempSubdirectory("SoundRandom").FullName;
                try { File.WriteAllText(Path.Join(output, one.Name + ".json"), JsonSerializer.Serialize(Run(one, temp), Json)); }
                catch (Exception e) { Console.WriteLine($"SEED {one.Name}: {e}"); }
                finally { Directory.Delete(temp, true); }
            }
            return;
        }
        var seeds = Environment.GetEnvironmentVariable("SEEDS").Split('-').Select(int.Parse).ToArray();
        for (int seed = seeds[0]; seed < seeds[1]; seed++)
        {
            _random = new Random(seed);
            var temp = Directory.CreateTempSubdirectory("SoundRandom").FullName;
            try
            {
                var one = seed % 5 < 3 ? Wwise($"w{seed}") : Fmod($"f{seed}");
                File.WriteAllText(Path.Join(output, one.Name + ".json"), JsonSerializer.Serialize(Run(one, temp), Json));
            }
            catch (Exception e)
            {
                Console.WriteLine($"SEED {seed}: {e}");
            }
            finally
            {
                Directory.Delete(temp, true);
            }
        }
    }

    #region What C# does

    private static ProjectEntry Open(ProjectType game, string temp)
    {
        foreach (var folder in new[] { "project", "game" })
            Directory.CreateDirectory(Path.Join(temp, folder));
        var entry = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game") }
        };
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        var locator = new ProjectFileLocator(entry);
        locator.Initialize(null, true).Wait();
        entry.Locator = locator;
        var data = new ProjectData(entry);
        data.SetupAliases().Wait();
        entry.Handler = new ProjectEditorHandler(entry) { ProjectData = data };
        return entry;
    }

    private static readonly bool Raw = Environment.GetEnvironmentVariable("RAW") == "1";

    private static bool IsSound(string path) => path.EndsWith(".bnk", StringComparison.OrdinalIgnoreCase) || path.EndsWith(".wem", StringComparison.OrdinalIgnoreCase);

    /// <summary>
    /// The project's copies of files of the sd archives are listed a second time in C#, which is one of the known differences. Here they are taken
    /// out before, and the game's path is there in their place.
    /// </summary>
    private static SoundData Sounds(ProjectEntry entry)
    {
        if (!Raw)
        {
            var listed = entry.Locator.FileDictionary.Entries;
            var all = listed.Concat(entry.Locator.UnvalidatedFileDictionary.Entries).Where(e => e.Archive != null && e.Archive.StartsWith("sd") && IsSound(e.Path)).ToList();
            var sd = all.DistinctBy(e => e.Path.ToLowerInvariant()).ToDictionary(e => e.Path.ToLowerInvariant());
            var paths = listed.Select(e => e.Path.ToLowerInvariant()).ToHashSet();
            foreach (var copy in listed.Where(e => e.Path.StartsWith("/sd/", StringComparison.OrdinalIgnoreCase) && sd.ContainsKey(e.Path[3..].ToLowerInvariant())).ToList())
            {
                listed.Remove(copy);
                var own = copy.Path[3..].ToLowerInvariant();
                if (!paths.Contains(own) && !entry.VFS.FS.FileExists(sd[own].Path))
                    listed.Add(sd[own]);
            }
        }
        var data = new SoundData(entry);
        data.Setup().Wait();
        entry.Handler.SoundData = data;
        return data;
    }

    private static object Run(Case one, string temp)
    {
        foreach (var (path, bytes) in one.Files)
        {
            var file = Path.Join(temp, path);
            Directory.CreateDirectory(Path.GetDirectoryName(file));
            File.WriteAllBytes(file, bytes);
        }
        var inputs = Read(temp);
        var entry = Open(one.Game, temp);
        var data = Sounds(entry);
        // Those that there is a file for, and one that isn't there
        var there = data.Containers.Where(c => Exists(data, c.Path)).Select(c => c.Path).ToList();
        var missing = data.Containers.FirstOrDefault(c => !there.Contains(c.Path));
        if (missing != null)
            there.Add(missing.Path);
        var paths = there.Take(12).ToArray();
        var opened = Opened(data, paths);
        data.Index.EnsureBuilt();
        while (data.Index.IsBuilding)
            Thread.Sleep(1);
        var found = one.Searches.Distinct().ToDictionary(text => text, text => data.Index.Search(text).Select(Match).ToArray());
        var finds = one.Finds.Select(f => new
        {
            f.Number, f.Type,
            Found = data.Index.IsBuilt && SoundReferenceHelper.TryGetId(f.Number, out var id)
                ? SoundReferenceHelper.Find(entry, id, f.Type == null ? null : SoundReferenceHelper.TypeLetter(entry, f.Type.Value)).Select(Match).ToArray() : []
        }).ToArray();
        var indexCount = data.Index.IsBuilt ? data.Index.EventCount : -1;
        var list = data.Containers.Where(c => there.Contains(c.Path)).Select(c => $"{c.Path}|{c.Name}|{c.Group}|{c.Language}|{c.Kind}|{c.FileAlias}").ToArray();
        var rounds = new List<object>();
        var isEditable = one.Game is ProjectType.ER or ProjectType.NR or ProjectType.AC6;
        var random = new Random(one.Name.GetHashCode(StringComparison.Ordinal) ^ 5);
        random = new Random(int.Parse(one.Name[1..]) + 77);
        for (int round = 0; isEditable && round < one.Rounds; round++)
        {
            var before = Read(temp);
            var actions = new ActionManager();
            var ops = new List<string>();
            var script = Scripts.TryGetValue(one.Name, out var rows) ? rows[round] : null;
            for (int i = 0, all = script?.Length ?? random.Next(1, 7); i < all; i++)
            {
                if (script != null && script[i].StartsWith("write"))
                {
                    var p = script[i].Split('|');
                    File.WriteAllBytes(Path.Join(temp, p[1]), Convert.FromBase64String(p[2]));
                    ops.Add(script[i]);
                    continue;
                }
                var kind = random.Next(10) switch { < 7 => "revert", 7 => "discard", 8 => "undo", _ => "redo" };
                if (script != null) kind = script[i].Split('|')[0];
                if (kind == "undo")
                {
                    actions.UndoAction();
                    ops.Add("undo");
                    continue;
                }
                if (kind == "redo")
                {
                    actions.RedoAction();
                    ops.Add("redo");
                    continue;
                }
                var path = paths[random.Next(paths.Length)];
                if (script != null) path = script[i].Split('|')[1];
                var bank = data.Containers.First(c => c.Path == path);
                Load(bank);
                if (bank.State != SoundLoadState.Loaded || bank.Entries.Count == 0)
                    continue;
                var index = random.Next(bank.Entries.Count);
                if (script != null) index = int.Parse(script[i].Split('|')[2]);
                var sound = bank.Entries[index];
                if (kind == "discard")
                {
                    ops.Add($"discard|{path}|{index}|ok");
                    if (data.Edits.Get(sound) != null)
                        actions.ExecuteAction(new ReplaceSoundAction(data.Edits, SoundEdits.KeyOf(sound), null));
                    continue;
                }
                string result;
                try
                {
                    var edit = SoundImport.Vanilla(data, sound, out var error);
                    if (edit != null)
                        actions.ExecuteAction(new ReplaceSoundAction(data.Edits, SoundEdits.KeyOf(sound), edit));
                    result = edit != null ? "ok" : "none";
                }
                catch
                {
                    result = "throws";
                }
                ops.Add($"revert|{path}|{index}|{result}");
            }
            var count = data.Edits.Count;
            if (count == 0)
            {
                rounds.Add(new { Ops = ops, Count = 0, Pending = Array.Empty<string>(), Affected = Array.Empty<string>(), Unsaved = new Dictionary<string, object>(), Ok = true, Saved = new Dictionary<string, string>(), After = new Dictionary<string, object>(), Unreadable = Array.Empty<string>() });
                continue;
            }
            data.MediaMap.EnsureBuilt().Wait();
            var pending = data.Edits.PendingFiles().ToArray();
            var affected = data.Containers.Where(data.Edits.Affects).Select(c => c.Path).ToArray();
            var languages = data.Edits.All.Keys.Select(k => k.Language).ToHashSet();
            var unreadable = data.MediaMap.UnreadableBanks.Where(c => languages.Contains(c.Language)).Select(c => c.Path).Order(StringComparer.Ordinal).ToArray();
            var unsaved = Opened(data, paths);
            var ok = data.Edits.SaveAll().Result;
            data.Edits.ApplySaved();
            var saved = Read(temp).Where(f => !f.Key.Contains("/.smithbox/") && !f.Key.EndsWith(".prev") && before.GetValueOrDefault(f.Key) != f.Value).ToDictionary();
            var after = Opened(data, paths);
            rounds.Add(new { Ops = ops, Count = count, Pending = pending, Affected = affected, Unsaved = unsaved, Ok = ok, Saved = saved, After = after, Unreadable = unreadable });
            if (!ok)
                break;
        }
        object reopened = null;
        if (rounds.Count > 0)
            reopened = Opened(Sounds(Open(one.Game, temp)), paths);
        return new
        {
            Game = ProjectUtils.GetGameDirectory(one.Game), one.Notes,
            Files = inputs, BankCount = data.Containers.Count, data.StreamedWemCount, List = list,
            Opened = opened, IndexCount = indexCount, Index = found, Finds = finds, Rounds = rounds, Reopened = reopened
        };
    }

    private static bool Exists(SoundData data, string path)
    {
        try { return data.ReadFile(path) != null; }
        catch { return false; }
    }

    private static Dictionary<string, string> Read(string temp) => Directory.GetFiles(temp, "*", SearchOption.AllDirectories)
        .Select(f => (Name: Path.GetRelativePath(temp, f).Replace('\\', '/'), Data: File.ReadAllBytes(f)))
        .OrderBy(f => f.Name, StringComparer.Ordinal).ToDictionary(f => f.Name, f => Convert.ToBase64String(f.Data));

    private static string Match(SoundMatch m) => $"{m.Label}|{m.SoundType}|{m.SoundId}|{SoundIndex.Command(m, false)}";

    private static Dictionary<string, object> Opened(SoundData data, string[] paths) => paths.ToDictionary(path => path, path => Opened(data, path));

    private static void Load(SoundContainer bank)
    {
        bank.BeginLoad();
        while (bank.State is SoundLoadState.Loading)
            Thread.Sleep(1);
    }

    private static object Opened(SoundData data, string path)
    {
        var bank = data.Containers.FirstOrDefault(c => c.Path == path) ?? throw new Exception($"{path} isn't listed");
        Load(bank);
        if (bank.State is SoundLoadState.Failed)
            return new { Failed = true, Status = bank.Error };

        string Status() => $"{bank.VanillaStatus} {string.Join(" ", bank.Entries.Select(bank.EntryStatus))}";
        var status = Status();
        for (int same = 0; same < 6; same++)
        {
            Thread.Sleep(3);
            var now = Status();
            if (now != status)
                (status, same) = (now, 0);
        }

        var isWwise = bank.Kind == SoundContainerKind.WwiseBank;
        string Read(SoundEntry e)
        {
            try { return Digest(e.Source.ReadBytes()); }
            catch (Exception x) { return "error " + x.GetType().Name; }
        }
        var plan = Plan(bank, SoundExportFormat.Wav);
        return new
        {
            bank.FormatInfo, bank.EventCount, bank.GeneratedCount, bank.FevInfo, bank.FileAlias, Status = status, bank.InProject,
            Sounds = bank.Entries.Select(e => string.Join("|", e.Index, e.MediaId, e.DisplayName, e.SourceFile, e.SoundType, e.SoundId, e.Alias, e.InnerFile, e.IsNotAudio ? "" : e.Codec, e.SampleRate,
                e.Channels, BitConverter.DoubleToInt64Bits(e.Seconds), e.SecondsApprox, e.LoopStart, e.LoopEnd, e.IsStreamed, e.StreamPath, e.SoundObjectCount, e.IsNotAudio, e.CanPlay,
                e.CanPlay ? e.Source.Name : "", e.CanPlay ? e.Source.Extension : "", e.CanPlay ? e.Source.Subsong : 0, e.CanPlay ? Read(e) : "",
                string.Join(",", e.PlayedBy.Select(p => p.Index).Order()))).ToArray(),
            Events = bank.Events.Select(e => string.Join("|", e.Index, e.Id, e.DisplayName, e.NameSource, e.SoundType, e.SoundId, e.Alias, e.PlayActions, e.StopActions, e.OtherActions, e.ExternalTargets,
                e.FromFev, e.LayerCount, e.LayersUnread, string.Join(",", e.SoundDefs), string.Join(",", e.Entries.Select(s => s.Index)))).ToArray(),
            PlayOrder = bank.Entries.Select(e => string.Join(",", e.PlayedBy.Select(p => p.Index))).ToArray(),
            Exported = plan
        };
    }

    private static string Digest(byte[] data) => $"{data.Length}:{data.Aggregate(2166136261u, (h, b) => (h ^ b) * 16777619)}";

    private static string[] Plan(SoundContainer bank, SoundExportFormat format)
    {
        var job = (SoundExportJob)typeof(SoundExportJob).GetConstructors(BindingFlags.NonPublic | BindingFlags.Instance).Single().Invoke(["x", "x", format]);
        var plan = typeof(SoundExportJob).GetMethod("Plan", BindingFlags.NonPublic | BindingFlags.Instance);
        return ((List<(SoundEntry Entry, string Path)>)plan.Invoke(job, [bank.Entries])).Select(p => $"{p.Entry.Index}|{Path.GetFileName(p.Path)}").ToArray();
    }

    #endregion

