using Microsoft.Extensions.Logging;
using SoulsFormats;
using SoulsFormats.Util;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.EmevdEditor;
using StudioCore.Interface;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.ScriptEmevdDataFixtures;

/// <summary>
/// Small projects with made-up event files, and what C# does with them: which files it finds, what it reads from them, how it
/// compares them with the game's, what each edit does and selects, the comments, and the files it saves. Also the templates that
/// come with the program and those of a project. tests/emevd_core.rs compares all of it.
/// </summary>
public sealed class ScriptEmevdData : IFixtureGenerator
{
    public string Crate => "ed-emevd";

    /// <summary>To see a difference: EMEVD_PLAIN=1 writes texts instead of hashes. Not to be committed.</summary>
    private static readonly bool Plain = Environment.GetEnvironmentVariable("EMEVD_PLAIN") != null;

    private static readonly CaptureLog Log = new();

    private static readonly (ProjectType Type, EMEVD.Game Format, DCXType Compression)[] Loose =
    [
        (ProjectType.DS1, EMEVD.Game.DarkSouls1, DCXType.None), (ProjectType.DS1R, EMEVD.Game.DarkSouls1, DCXType.DCX_DFLT_10000_24_9),
        (ProjectType.BB, EMEVD.Game.Bloodborne, DCXType.DCX_DFLT_10000_44_9), (ProjectType.DS3, EMEVD.Game.DarkSouls3, DCXType.DCX_DFLT_10000_44_9),
        (ProjectType.SDT, EMEVD.Game.Sekiro, DCXType.DCX_DFLT_11000_44_9), (ProjectType.ER, EMEVD.Game.Sekiro, DCXType.DCX_DFLT_11000_44_9),
        (ProjectType.AC6, EMEVD.Game.Sekiro, DCXType.DCX_DFLT_11000_44_9), (ProjectType.NR, EMEVD.Game.Sekiro, DCXType.DCX_ZSTD),
        (ProjectType.DB_NT, EMEVD.Game.DarkSouls1, DCXType.DCX_DFLT_10000_24_9),
    ];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ScriptEmevdData).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        // The assets are read from beside the program, and the names in the archives from the working directory
        Environment.CurrentDirectory = data;
        AppContext.SetData("APP_CONTEXT_BASE_DIRECTORY", data + Path.DirectorySeparatorChar);
        Startup.Current ??= new Startup();
        Startup.Current.Program_Language = "English";
        CFG.Current ??= new CFG();
        CFG.Current.EmevdEditor.EmevdEditor_Structured_View = true;
        // The files here have nothing but events
        CFG.Current.Project.Project_Check_Files_On_Save = false;
        StudioCore.Smithbox.SbLoggerFactory = LoggerFactory.Create(b => b.AddProvider(Log));
        LOC.Setup();
        LOC.Load();

        foreach (var (type, format, compression) in Loose)
            fixtures.Json($"emevd_data/{type}.json", InFolder(new Maker(type, format, compression).LooseFiles(), folder => new World(type, folder).Run()));
        foreach (var type in new[] { ProjectType.DS2, ProjectType.DS2S })
        {
            foreach (var hasOwn in new[] { false, true })
                fixtures.Json($"emevd_data/{type}{(hasOwn ? "_own" : "")}.json",
                    InFolder(new Maker(type, EMEVD.Game.DarkSouls1, DCXType.None).Regulations(hasOwn), folder => new World(type, folder).Run()));
        }
        fixtures.Json("emevd_data/templates.json", Templates(data));
    }

    private static T InFolder<T>(Dictionary<string, byte[]> files, Func<string, T> run)
    {
        var temp = Directory.CreateTempSubdirectory("ScriptEmevdData").FullName;
        try
        {
            Log.Lines.Clear();
            foreach (var part in new[] { "game", "project" })
                Directory.CreateDirectory(Path.Join(temp, part));
            foreach (var (path, data) in files)
            {
                Directory.CreateDirectory(Path.GetDirectoryName(Path.Join(temp, path)));
                File.WriteAllBytes(Path.Join(temp, path), data);
            }
            return run(temp);
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private static Dictionary<string, string> Read(string folder) => Directory.GetFiles(folder, "*", SearchOption.AllDirectories)
        .ToDictionary(p => Path.GetRelativePath(folder, p), p => Convert.ToBase64String(File.ReadAllBytes(p))).OrderBy(f => f.Key, StringComparer.Ordinal).ToDictionary();

    private static EmevdDecoded Decode(EmevdCatalog catalog, EMEVD.Instruction line) => EmevdDecoded.Decode(catalog.Find(line.Bank, line.ID), line);

    private static string Of(EMEVD.Event ev) =>
        $"{ev.ID};{(int)ev.RestBehavior};{ev.Name}|{string.Join(" ", ev.Instructions.Select(i => $"{i.Bank}.{i.ID}:{Convert.ToHexString(i.ArgData)}{(i.Layer == null ? "" : $"/{i.Layer}")}"))}" +
        $"|{string.Join(" ", ev.Parameters.Select(p => $"{p.InstructionIndex},{p.TargetStartByte},{p.SourceStartByte},{p.ByteCount},{p.UnkID}"))}";

    // ---- Made-up files ----

    private sealed class Maker
    {
        private readonly Random Random;
        private readonly EmevdInstrDef[] Plain, Calls;
        private readonly EmevdCatalog Catalog;
        private readonly EMEVD.Game Format;
        private readonly DCXType Compression;

        public Maker(ProjectType type, EMEVD.Game format, DCXType compression)
        {
            (Format, Compression, Random) = (format, compression, new Random((int)type));
            Catalog = EmevdCatalog.Load(Path.Join(AppContext.BaseDirectory, "Assets", "EMEVD", "Layouts", $"{EmevdCatalog.LayoutName(type)}.json"));
            var all = Catalog.Classes.Values.SelectMany(c => c.Instructions.Values).ToArray();
            EmevdInstrDef[] OfKind(EmevdFlowKind kind) => all.Where(d => EmevdControlFlow.Find(Catalog.Game, d.Bank, d.ID).Kind == kind && d.Args.Count > 1).ToArray();
            (Plain, Calls) = (OfKind(EmevdFlowKind.None), OfKind(EmevdFlowKind.Call));
        }

        private EMEVD.Instruction Line()
        {
            var line = EmevdStructureEdit.NewInstruction(Plain[Random.Next(Plain.Length)]).Make();
            foreach (var index in Enumerable.Range(0, line.ArgData.Length))
                line.ArgData[index] = (byte)(Random.Next(3) == 0 ? Random.Next(256) : 0);
            if (Random.Next(8) == 0)
                line.Layer = (uint)Random.Next(1, 9);
            return line;
        }

        private EMEVD.Instruction Call(long id)
        {
            var def = Calls[Random.Next(Calls.Length)];
            var line = EmevdStructureEdit.NewInstruction(def).Make();
            BitConverter.GetBytes((uint)id).CopyTo(line.ArgData, EmevdControlFlow.Find(Catalog.Game, def.Bank, def.ID).ArgOffset);
            return line;
        }

        /// <summary>An event that starts others.</summary>
        private EMEVD.Event Event(long id, params long[] calls)
        {
            var ev = new EMEVD.Event(id, (EMEVD.Event.RestBehaviorType)Random.Next(3));
            ev.Instructions.AddRange(calls.Select(Call));
            for (var count = Random.Next(2, 5); count > 0; count--)
                ev.Instructions.Insert(Random.Next(ev.Instructions.Count + 1), Line());
            for (var index = 0; index < ev.Instructions.Count; index++)
            {
                var decoded = Decode(Catalog, ev.Instructions[index]);
                if (!decoded.Fits || decoded.Args.Count == 0 || Random.Next(3) > 0 || calls.Length > 0 && Calls.Any(c => (c.Bank, c.ID) == (ev.Instructions[index].Bank, ev.Instructions[index].ID)))
                    continue;
                var arg = decoded.Args[Random.Next(decoded.Args.Count)];
                ev.Parameters.Add(new EMEVD.Parameter(index, arg.Offset, Random.Next(3) * 4, arg.Size) { UnkID = Format == EMEVD.Game.Sekiro ? ev.Parameters.Count + 1 : 0 });
            }
            return ev;
        }

        private EMEVD File(params EMEVD.Event[] events)
        {
            var file = new EMEVD(Format);
            file.Events.AddRange(events);
            return file;
        }

        private static EMEVD Copy(EMEVD file)
        {
            var copy = new EMEVD(file.Format);
            copy.Events.AddRange(file.Events.Select(EmevdCompare.Clone));
            return copy;
        }

        private byte[] Names(params (long, string)[] names)
        {
            var file = new EMELD(Format);
            file.Events.AddRange(names.Select(n => new EMELD.Event(n.Item1, n.Item2)));
            return file.Write(Compression);
        }

        private EMEVD Map() => File(Event(0, 50, 10002000, 90005000), Event(50), Event(10002000, 50), Event(10002001), Event(10002005));

        private EMEVD Changed(EMEVD file)
        {
            var changed = Copy(file);
            changed.Events[1].Instructions.Add(Line());
            changed.Events[3].RestBehavior = (EMEVD.Event.RestBehaviorType)((int)(changed.Events[3].RestBehavior + 1) % 3);
            changed.Events.RemoveAt(4);
            changed.Events.Add(Event(10002010));
            return changed;
        }

        private static byte[] Text(string text) => Encoding.UTF8.GetBytes(text);

        private static readonly Dictionary<string, byte[]> Comments = new()
        {
            // Places that are there, that aren't, and that never can be
            ["m10_00_00_00"] = Text("""
                { "10002000": { "1": "second", "event": "the event <&> \"名\"", "99": "lost", "0": "first", "x": "odd" },
                  "50": { "0": " ", "1": null, "2": "" }, "7": { "event": "no such event", "3": "lost too" }, "abc": { "0": "not a number" }, "0": null,
                  "10002001": { "+1": "plus", " 0 ": "spaces", "-1": "minus" } }
                """),
            ["common"] = Text("{ \"0\": "),
            ["common_macro"] = Text("null"),
        };

        public Dictionary<string, byte[]> LooseFiles()
        {
            var end = Compression == DCXType.None ? "" : ".dcx";
            var (map, common, func) = (Map(), File(Event(0, 700), Event(700), Event(50)), File(Event(90005000), Event(90005001, 90005000)));
            var files = new Dictionary<string, byte[]>
            {
                [$"game/event/m10_00_00_00.emevd{end}"] = map.Write(Compression),
                [$"game/event/common.emevd{end}"] = common.Write(Compression),
                [$"game/event/common_func.emevd{end}"] = func.Write(Compression),
                [$"game/event/common_macro.emevd{end}"] = File(Event(5)).Write(Compression),
                ["game/event/M11_00_00_00.emevd"] = File(Event(1), Event(2, 1)).Write(DCXType.None),
                [$"game/event/m12_00_00_00.emevd{end}"] = Text("EVD\0this isn't one"),
                [$"game/event/m13_00_00_00.emevd{end}"] = File().Write(Compression),
                ["game/other/m99_00_00_00.emevd"] = File(Event(3)).Write(DCXType.None),
                [$"game/event/m10_00_00_00.emeld{end}"] = Names((50, "Fifty"), (10002000, "名前"), (10002001, ""), (12, "None"), (50, "Fifty again")),
                [$"game/event/m13_00_00_00.emeld{end}"] = Text("no names"),
                [$"project/event/m10_00_00_00.emevd{end}"] = Changed(map).Write(Compression),
                [$"project/event/common_func.emevd{end}"] = func.Write(Compression),
                [$"project/event/m20_00_00_00.emevd{end}"] = File(Event(20, 700), Event(21)).Write(Compression),
            };
            // Beside the .dcx, and in front of it by name
            if (end != "")
                files["game/event/common_macro.emevd"] = File(Event(6), Event(7)).Write(DCXType.None);
            AddComments(files);
            return files;
        }

        private static void AddComments(Dictionary<string, byte[]> files)
        {
            foreach (var (name, text) in Comments)
                files[$"project/.smithbox/Project/EMEVD/Comments/{name}.json"] = text;
        }

        public Dictionary<string, byte[]> Regulations(bool hasOwn)
        {
            BND4 Regulation(params (string, byte[])[] entries)
            {
                var binder = new BND4 { Compression = DCXType.DCX_DFLT_10000_24_9 };
                foreach (var (name, data) in entries)
                    binder.Files.Add(new BinderFile(Binder.FileFlags.Flag1, binder.Files.Count, name, data));
                return binder;
            }

            var (map, sub) = (Map(), File(Event(90005000), Event(90005001)));
            var other = File(Event(1), Event(2, 1));
            var game = Regulation(("m10_00_00_00.emevd", map.Write()), ("folder/SpEffectMustSub.emevd", sub.Write()), ("Other.param", Text("a param")), ("spEffectRing.EMEVD", other.Write()),
                ("folder/M10_00_00_00.emevd", other.Write()), ("Broken.emevd", Text("EVD")));
            byte[] counter = [0x80, .. new byte[11], 0, 0, 0, 1];
            var files = new Dictionary<string, byte[]>
            {
                ["game/enc_regulation.bnd.dcx"] = [.. new byte[32], .. CryptographyUtility.EncryptAesCtr(game.Write(), Keys.DS2_REGULATION_KEY, counter)]
            };
            if (hasOwn)
                files["project/enc_regulation.bnd.dcx"] = Regulation(("m10_00_00_00.emevd", Changed(map).Write()), ("SpEffectMustSub.emevd", sub.Write()), ("Other.param", Text("a changed param")),
                    ("SpEffectAdded.emevd", File(Event(20, 90005000), Event(21)).Write()), ("SpEffectRing.emevd", other.Write())).Write();
            AddComments(files);
            return files;
        }
    }

    // ---- A project ----

    /// <summary>An edit of a file. Event and Lines are places, Text is hex for bytes.</summary>
    private sealed record Edit(string Kind, string File, int Event, int[] Lines = null, long Number = 0, string Text = null, bool Flag = false)
    {
        public override string ToString() => $"{Kind}|{File}|{Event}|{(Lines == null ? "" : string.Join(",", Lines))}|{Number}|{Text}|{(Flag ? 1 : 0)}";
    }

    private sealed class World
    {
        private readonly string Folder;
        private readonly ProjectEntry Project;
        private readonly EmevdEditorView View;
        private readonly EmevdData Data;

        public World(ProjectType type, string folder)
        {
            Folder = folder;
            Project = new ProjectEntry
            {
                Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = type, ProjectPath = Path.Join(folder, "project"), DataPath = Path.Join(folder, "game") }
            };
            Project.Handler = new ProjectEditorHandler(Project);
            Project.VFS = new ProjectVFS(Project);
            Project.VFS.Initialize();
            Project.Locator = (ProjectFileLocator)RuntimeHelpers.GetUninitializedObject(typeof(ProjectFileLocator));
            Project.Locator.FileDictionary = new FileDictionary
            {
                Entries = new[] { "game", "project" }.Select(f => Path.Join(folder, f)).SelectMany(f => Directory.GetFiles(f, "*", SearchOption.AllDirectories).Select(p => Path.GetRelativePath(f, p)))
                    .Where(p => !p.StartsWith('.')).Distinct().Order(StringComparer.Ordinal).Select(p =>
                    {
                        var name = Path.GetFileName(p);
                        var plain = name.EndsWith(".dcx") ? name[..^4] : name;
                        return new FileDictionaryEntry { Archive = "data0", Path = $"/{p}", Folder = $"/{Path.GetDirectoryName(p)}", Filename = Path.GetFileNameWithoutExtension(plain), Extension = Path.GetExtension(plain)[1..] };
                    }).ToHashSet()
            };
            Data = new EmevdData(Project);
            Project.Handler.EmevdData = Data;
            if (!Data.Setup().Result)
                throw new Exception(string.Join("\n", Log.Lines));

            // Only what the edits use: the windows need ImGui
            View = (EmevdEditorView)RuntimeHelpers.GetUninitializedObject(typeof(EmevdEditorView));
            View.Project = Project;
            View.ActionManager = new ActionManager();
            View.Selection = new EmevdSelection(View);
            View.BlockView = new EmevdBlockView(View);
            View.Structure = new EmevdStructureEditor(View);
            View.EventCommands = new EmevdEventCommands(View);
            View.FileList = (EmevdFileList)RuntimeHelpers.GetUninitializedObject(typeof(EmevdFileList));
        }

        private EmevdBank Bank => Data.PrimaryBank;

        private EmevdFileWrapper File(string name) => Bank.FindFile(name);

        // The game's files are read in the background
        private static VanillaStatus Wait(Func<VanillaStatus> read)
        {
            for (var i = 0; i < 5000; i++)
            {
                var status = read();
                if (status != VanillaStatus.None)
                    return status;
                Thread.Sleep(1);
            }
            throw new Exception("Nothing was compared");
        }

        private static VanillaStatus StatusOf(EmevdFileWrapper file) => Wait(() => file.VanillaStatus);

        private static VanillaStatus StatusOf(EmevdFileWrapper file, EMEVD.Event ev) => Wait(() => file.EventStatus(ev));

        private object Dump(EmevdFileWrapper file)
        {
            Data.Comments.EnsureLoaded(file);
            return new
            {
                file.Path,
                Status = StatusOf(file).ToString(),
                file.InProject,
                Events = file.Emevd?.Events.Select(e => $"{StatusOf(file, e)} {Of(e)}").ToArray(),
                Comments = file.Emevd?.Events.SelectMany((e, i) => e.Instructions.Select((l, n) => (Place: $"{i}.{n}", Text: Data.Comments.Get(l))).Prepend((Place: $"{i}", Text: Data.Comments.Get(e))))
                    .Where(c => c.Text != null).Select(c => $"{c.Place}: {c.Text}").ToArray()
            };
        }

        public object Run()
        {
            var before = Read(Folder);
            var found = Bank.Files.Select(f => $"{f.Path} {f.Name} {f.InProject} {f.IsCommon}").ToArray();
            foreach (var file in Bank.Files)
                file.EnsureLoaded();
            var problems = Bank.Files.Where(f => f.LoadError != null).Select(f => $"{f.Name}: {f.LoadError}").ToArray();
            var loaded = Bank.Files.Select(Dump).ToArray();
            var starts = Bank.Files.Where(f => f.IsLoaded).SelectMany(f => new long[] { 0, 1, 50, 700, 90005000, 90005001, 5 }.Select(id => (Id: id, Found: Bank.ResolveEvent(f, id)))
                .Select(r => $"{f.Name} {r.Id}: {(r.Found.ev == null ? "-" : $"{r.Found.file.Name} {r.Found.file.Emevd.Events.IndexOf(r.Found.ev)}")}")).ToArray();

            // Each edit by itself
            var all = Project.Descriptor.ProjectType is ProjectType.ER or ProjectType.DB_NT or ProjectType.DS2S;
            var cases = Edits("m10_00_00_00").Concat(Edits(Bank.SharedEventFiles[0])).Where((_, i) => all || i % 5 == 0).Select(edit =>
            {
                Log.Lines.Clear();
                var file = File(edit.File);
                var start = State(file);
                Do(edit);
                var isDone = View.ActionManager.CanUndo();
                var (done, selected) = (State(file), Selected());
                var log = string.Concat(Log.Lines.Where(l => !l.StartsWith("Information")).Select(l => $" !{l[(l.IndexOf(' ') + 1)..]}"));
                while (View.ActionManager.CanUndo())
                    View.ActionManager.UndoAction();
                if (!State(file).SequenceEqual(start) || file.IsDirty)
                    throw new Exception($"{edit} wasn't undone");
                // The events that are different, by their places
                var changed = done.Select((e, i) => (e, i)).Where(x => x.i >= start.Length || start[x.i] != x.e).Select(x => $"{x.i}={Short(x.e)}");
                return $"{edit} => {(isDone ? $"{done.Length}; {string.Join(" ", changed)}; {selected}" : "-")}{log}";
            }).ToArray();

            // Many of them, with comments, and a save
            var kept = new List<Edit>
            {
                new("Args", "m10_00_00_00", 1, [0], 0, "7F"), new("Duplicate", "m10_00_00_00", 2), new("Delete", "m10_00_00_00", 1), new("Id", "m10_00_00_00", 1, null, 10002100, null, true),
                new("DeleteLines", "m10_00_00_00", 1, [0]), new("Comment", "m10_00_00_00", 0, null, 0, "on the event \n\r "), new("Comment", "m10_00_00_00", 3, [1], 0, "on a line"),
                new("Comment", "m10_00_00_00", 2, [0], 0, "of the copy"), new("Rest", Bank.SharedEventFiles[0], 0, null, 1), new("Add", Bank.SharedEventFiles[0], -1, null, 77),
                // Nothing else is changed in this one
                new("Comment", Bank.Files.Last(f => f.IsLoaded && f.Emevd.Events.Count > 0 && f.Name != "m10_00_00_00" && f.Name != Bank.SharedEventFiles[0]).Name, 0, [1], 0, "alone"),
            };
            foreach (var edit in kept)
                Do(edit);
            var statuses = Bank.Files.Select(Dump).ToArray();
            var unsaved = Bank.GetDirtyFiles().ToArray();
            var early = Changes(before);
            Log.Lines.Clear();
            Bank.SaveAllDirty(true, Data.Comments.OnSaved);
            Data.Comments.OnSaved();
            if (Bank.GetDirtyFiles().Count > 0)
                throw new Exception(string.Join("\n", Log.Lines));
            var saved = Changes(before);
            var first = Read(Folder);

            // The last comment of a file goes, and its file with it
            Do(new Edit("Comment", kept[^1].File, 0, [1], 0, ""));
            return new
            {
                Files = before, Found = found, Problems = problems, Loaded = loaded, Starts = starts, Edits = cases, Kept = kept.Select(e => e.ToString()).ToArray(), Edited = statuses, Unsaved = unsaved,
                Early = early, Saved = saved, After = Bank.Files.Select(f => $"{f.Name} {StatusOf(f)} {f.InProject}").ToArray(),
                Gone = first.Keys.Except(Read(Folder).Keys).ToArray()
            };
        }

        private Dictionary<string, string> Changes(Dictionary<string, string> before) => Read(Folder).Where(f => !f.Key.EndsWith(".prev") && before.GetValueOrDefault(f.Key) != f.Value).ToDictionary();

        private static string[] State(EmevdFileWrapper file) => file.Emevd.Events.Select(Of).ToArray();

        private string Selected()
        {
            var (file, ev) = (View.Selection.SelectedFile, View.Selection.SelectedEvent);
            return ev == null ? "" : $"{file.Emevd.Events.IndexOf(ev)}: {string.Join(",", View.Selection.Lines.Order())}";
        }

        private IEnumerable<Edit> Edits(string name)
        {
            var file = File(name);
            var events = file.Emevd.Events;
            for (var e = 0; e < events.Count; e++)
            {
                yield return new Edit("Duplicate", name, e);
                yield return new Edit("Delete", name, e);
                yield return new Edit("Rest", name, e, null, 1);
                yield return new Edit("Add", name, e, null, 123);
                foreach (var id in new long[] { 60, -1, events[0].ID, uint.MaxValue, uint.MaxValue + 1L, 10002005 })
                {
                    yield return new Edit("Id", name, e, null, id);
                    yield return new Edit("Id", name, e, null, id, null, true);
                }
                var count = events[e].Instructions.Count;
                yield return new Edit("DeleteLines", name, e, Enumerable.Range(0, count).ToArray());
                yield return new Edit("DuplicateLines", name, e, Enumerable.Range(0, count).Where(l => l % 2 == 0).ToArray());
                for (var l = 0; l < count; l++)
                {
                    var args = events[e].Instructions[l].ArgData;
                    yield return new Edit("Args", name, e, [l], 0, "01");
                    yield return new Edit("Args", name, e, [l], args.Length - 1, "0102030405");
                    yield return new Edit("Args", name, e, [l], 0, Convert.ToHexString(args));
                    yield return new Edit("Up", name, e, [l]);
                    yield return new Edit("Down", name, e, [l]);
                    yield return new Edit("DeleteLines", name, e, [l]);
                    yield return new Edit("DuplicateLines", name, e, [l]);
                    foreach (var arg in Decode(Data.Catalog, events[e].Instructions[l]).Args.Take(3))
                    {
                        // The offset, and the slot: none, new, or one that is there
                        yield return new Edit("Slot", name, e, [l], arg.Offset, "none");
                        yield return new Edit("Slot", name, e, [l], arg.Offset, "new");
                        yield return new Edit("Slot", name, e, [l], arg.Offset, "4");
                        yield return new Edit("Value", name, e, [l], arg.Offset, "-1");
                        yield return new Edit("Value", name, e, [l], arg.Offset, "40000");
                    }
                }
            }
            yield return new Edit("Add", name, -1, null, 124);
        }

        private void Do(Edit edit)
        {
            var file = File(edit.File);
            var ev = edit.Event < 0 ? null : file.Emevd.Events[edit.Event];
            View.Selection.SelectFile(file);
            View.Selection.SelectEvent(ev);
            View.Selection.SelectLines(edit.Lines ?? []);
            var line = edit.Lines is { Length: 1 } ? ev.Instructions[edit.Lines[0]] : null;
            switch (edit.Kind)
            {
                case "Args": View.Edit(new EmevdArgChange(file, line, (int)edit.Number, Convert.FromHexString(edit.Text))); break;
                case "Value":
                    var decoded = Decode(Data.Catalog, line).Args.First(a => a.Offset == edit.Number);
                    var value = long.Parse(edit.Text);
                    if (decoded.IsFloat)
                        View.Edit(new EmevdArgChange(file, line, decoded.Offset, EmevdDecoded.EncodeFloat(value)));
                    else if (EmevdDecoded.EncodeInt(decoded.Type, value, out var bytes))
                        View.Edit(new EmevdArgChange(file, line, decoded.Offset, bytes));
                    break;
                case "Slot": Slot(file, ev, edit); break;
                case "Rest": View.Edit(new EmevdValueChange<EMEVD.Event.RestBehaviorType>(file, () => ev.RestBehavior, v => ev.RestBehavior = v, (EMEVD.Event.RestBehaviorType)edit.Number)); break;
                case "Duplicate": View.EventCommands.Duplicate(); break;
                case "Delete": View.EventCommands.Delete(); break;
                case "Add":
                    // EmevdEventCommands.NewModal
                    if (IdError(file, null, edit.Number) != null)
                        break;
                    var made = new EMEVD.Event(edit.Number, EMEVD.Event.RestBehaviorType.Restart);
                    View.Edit(EmevdEventListChange.Insert(file, made, ev != null ? file.Emevd.Events.IndexOf(ev) + 1 : file.Emevd.Events.Count));
                    View.Selection.JumpTo(file, made);
                    break;
                case "Id": SetId(file, ev, edit.Number, edit.Flag); break;
                case "DeleteLines": View.Structure.Delete(); break;
                case "DuplicateLines": View.Structure.Duplicate(); break;
                case "Up" or "Down": View.Structure.Step(edit.Kind == "Down"); break;
                case "Comment": Data.Comments.Set(file, line ?? (object)ev, edit.Text); break;
                default: throw new Exception(edit.Kind);
            }
            View.Structure.Flush();
        }

        private string IdError(EmevdFileWrapper file, EMEVD.Event self, long id)
        {
            var commands = View.EventCommands;
            typeof(EmevdEventCommands).GetField("IdText", BindingFlags.NonPublic | BindingFlags.Instance).SetValue(commands, id.ToString());
            var error = (string)typeof(EmevdEventCommands).GetMethod("IdError", BindingFlags.NonPublic | BindingFlags.Instance).Invoke(commands, [file, self, 0L]);
            if (error != null)
                Log.Lines.Add($"Error: {error}");
            return error;
        }

        /// <summary>The window for it, EmevdEventCommands.ChangeIdModal, without the window.</summary>
        private void SetId(EmevdFileWrapper file, EMEVD.Event ev, long id, bool updateCalls)
        {
            if (IdError(file, ev, id) != null || id == ev.ID)
                return;
            var calls = file.Emevd.Events.Select(e => EmevdEventOps.CallLines(EmevdScript.Build(Data.Catalog, e), ev.ID)).Where(l => l.Count > 0).ToList();
            var actions = new List<EditorAction> { new EmevdValueChange<long>(file, () => ev.ID, v => ev.ID = v, id) };
            foreach (var line in calls.SelectMany(l => l).Where(_ => updateCalls))
            {
                var arg = line.Decoded.Args.FirstOrDefault(a => a.Offset == line.FlowArgOffset);
                if (arg.Def != null && EmevdDecoded.EncodeInt(arg.Type, id, out var bytes))
                    actions.Add(new EmevdArgChange(file, line.Instr, arg.Offset, bytes));
            }
            View.ActionManager.ExecuteAction(new CompoundAction(actions));
        }

        /// <summary>EmevdArgEditor.Slot, without the combo.</summary>
        private void Slot(EmevdFileWrapper file, EMEVD.Event ev, Edit edit)
        {
            var script = EmevdScript.Build(Data.Catalog, ev);
            var line = script.Lines[edit.Lines[0]];
            var arg = line.Decoded.Args.First(a => a.Offset == edit.Number);
            line.Params.TryGetValue(arg.Offset, out var current);
            EMEVD.Parameter chosen = null;
            if (edit.Text != "none")
            {
                var source = edit.Text == "new" ? EmevdArgEditor.NextSlot(script, arg.Size) : long.Parse(edit.Text);
                // That is only drawn as the current one
                if (current != null && current.SourceStartByte == source && current.ByteCount == arg.Size)
                    return;
                chosen = new EMEVD.Parameter(line.Index, arg.Offset, source, arg.Size)
                {
                    UnkID = current?.UnkID ?? (int)typeof(EmevdArgEditor).GetMethod("NextUnkId", BindingFlags.NonPublic | BindingFlags.Static).Invoke(null, [ev])
                };
            }
            if (chosen != null || current != null)
                View.Edit(new EmevdParamChange(file, ev, current, chosen));
        }
    }

    // ---- Templates ----

    private static object Templates(string data)
    {
        var folder = Path.Join(data, "Assets", "EMEVD", "Templates");
        var shipped = Directory.GetFiles(folder, "*.json").Order(StringComparer.Ordinal).Select(path => new
        {
            Game = Path.GetFileNameWithoutExtension(path),
            Templates = EmevdTemplates.LoadSet(path).Templates.Select(t => Hash(EmevdTemplates.Write(t))).ToArray()
        }).ToArray();

        var files = new Dictionary<string, string>
        {
            ["b.json"] = """
                { "Name": "Second <b> 名", "Category": null, "Copies": 3, "RestBehavior": 1, "Unknown": [ 1 ],
                  "Lines": [ { "Bank": 2000, "ID": 0, "Args": "00000000E8030000", "Layer": 4 }, { "Bank": 1 }, { "Args": "zz" } ],
                  "Parameters": [ { "Line": 0, "Target": 4, "Source": 8, "Size": 4, "UnkID": 1 } ],
                  "Fields": [ { "Name": "Flag", "Role": "EventFlag", "RoleType": "x", "Default": 1000, "Uses": [ { "Line": 0, "Offset": 4, "Type": "U32" } ] },
                              { "Name": "Time", "Role": "None", "Default": 0.1, "Uses": [ { "Type": "F32" }, { "Type": "S8", "Line": 1 } ] }, { "Default": -1.5E+20 } ] }
                """,
            ["A.json"] = """{ "Name": "First" }""",
            ["c.json"] = "{ \"Name\": ",
            ["d.json"] = "null",
            ["e.txt"] = "{}",
            ["_.json"] = """{ "Name": "No role", "Fields": [ { "Role": "Nothing" } ] }""",
        };
        var temp = Directory.CreateTempSubdirectory("ScriptEmevdData").FullName;
        try
        {
            foreach (var (name, text) in files)
                File.WriteAllText(Path.Join(temp, name), text);
            // EmevdTemplateLibrary.EnsureLoaded
            var own = Directory.GetFiles(temp, "*.json").OrderBy(f => f, StringComparer.OrdinalIgnoreCase).Select(path =>
            {
                try
                {
                    return EmevdTemplates.Load(path) is { } t ? $"{Path.GetFileName(path)} {EmevdTemplates.Write(t)}" : $"{Path.GetFileName(path)} null";
                }
                catch (Exception)
                {
                    return $"{Path.GetFileName(path)} failed";
                }
            }).ToArray();
            return new { Shipped = shipped, Files = files, Own = own };
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private static string Short(string text) => Plain ? text : Hash(text);

    private static string Hash(string text) => Encoding.UTF8.GetBytes(text.ReplaceLineEndings("\n")).Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL).ToString("x16");

    private sealed class CaptureLog : ILoggerProvider, ILogger
    {
        public readonly List<string> Lines = [];
        public ILogger CreateLogger(string name) => this;
        public IDisposable BeginScope<T>(T state) => null;
        public bool IsEnabled(LogLevel level) => true;
        public void Log<T>(LogLevel level, EventId id, T state, Exception error, Func<T, Exception, string> format)
        {
            lock (Lines)
                Lines.Add($"{level}: {format(state, error)}");
        }
        public void Dispose() { }
    }
}
