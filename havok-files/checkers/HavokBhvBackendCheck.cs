using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.BehaviorEditor;
using StudioCore.Editors.Common;
using StudioCore.Interface;
using System.Reflection;
using System.Text;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.HavokBhvBackendCheckFixtures;

/// <summary>
/// The backend of the Behavior Editor for Armored Core VI, with made-up files: what is known about their records, the
/// checks, the renumbering, every edit with its undo, and loading, saving and comparing a small project.
/// </summary>
public sealed class HavokBhvBackendCheck : IFixtureGenerator
{
    public string Crate => "ed-havok";

    private static readonly Recorder Logged = new();

    public void Generate(Fixtures fixtures)
    {
        var root = typeof(HavokBhvBackendCheck).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup();
        Startup.Current.SetProgramLanguage = true;
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory = LoggerFactory.Create(b => b.SetMinimumLevel(LogLevel.Trace).AddProvider(Logged));
        LOC.Setup();
        LOC.Load();

        fixtures.Json("bhv_check/undo_shown.json", UndoShown());
        foreach (var (name, file) in Files())
            fixtures.Json($"bhv_check/{name}.json", Facts(name, file));
    }

    private static string Hash(byte[] data) => data.Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL).ToString("x16");

    private static object UndoShown()
    {
        var bytes = Make(4, 12, Weapon).Write();
        var lines = new List<string>();
        foreach (var edit in new[] { "AddState", "DuplicateState 1", "DeleteState 1", "DeleteState 4", "AddAnimation", "AddTransition 0 -1", "DeleteAnimation 0", "MoveTransition 0 0 1", "DuplicateTransition 0 0" })
        {
            var view = new View(bytes);
            view.Run(edit);
            var done = view.Shown;
            view.Editor.Selection.SelectState(2);
            view.Editor.ActionManager.UndoAction();
            var undone = view.Shown;
            view.Editor.ActionManager.RedoAction();
            var redone = view.Shown;
            // The same with another file shown
            var other = new BhvFileWrapper(view.File.Binder, @"N:\x\w001.bhv", 7000621, BHV.Read(bytes));
            view.Editor.Selection.SelectFile(other);
            view.Editor.Selection.SelectState(2);
            view.Editor.ActionManager.UndoAction();
            var a = $"{view.Editor.Selection.SelectedFile.Name} {view.Shown}";
            view.Editor.ActionManager.RedoAction();
            var b = $"{view.Editor.Selection.SelectedFile.Name} {view.Shown}";
            // Undone at once
            var now = new View(bytes);
            now.Run(edit);
            now.Editor.ActionManager.UndoAction();
            lines.Add($"{edit}: done {done}, State 2 selected, undone {undone}, redone {redone}; other file: undone {a}, redone {b}; at once: {now.Shown}");
        }
        return lines;
    }

    private static object Enums()
    {
        var enums = BhvEnums.Load(null);
        string[] names = [BhvEnums.ActionType, BhvEnums.ActionAiType, BhvEnums.ActionSoundType, BhvEnums.AtkActionType, BhvEnums.LocalActionType];
        return names.ToDictionary(n => n, n => enums.GetValues(n).Select(v => $"{v.Key}={v.Value}").ToArray());
    }

    ///------------------------------------------------------------
    /// Files
    ///------------------------------------------------------------
    private const int Weapon = 0x40, Base = 0xE0;

    private static IEnumerable<(string Name, BHV File)> Files()
    {
        for (var seed = 100; seed < 160; seed++)
        {
            var r = new Random(seed);
            short[] versions = [5, 6, 10, 12, 12];
            int[] preambles = [0x40, 0x40, 0xE0, 0xE0, 0x20, 0, 0x60];
            var b = Make(seed, versions[r.Next(versions.Length)], preambles[r.Next(preambles.Length)], r.Next(0, 9), r.Next(0, 7));
            if (r.Next(3) == 0 && b.States.Count > 1)
            {
                b.States[^1].ID = b.States[0].ID;
                b.States[0].Transitions.Add(new BHV.Transition { TargetStateIndex = b.States.Count + r.Next(3), Params = new byte[r.Next(9)] });
                BitConverter.TryWriteBytes(b.States[0].Body.AsSpan(0), (short)r.Next(-4, 40));
                foreach (var slot in BhvLayout.PreambleStateSlots(b))
                    if (r.Next(3) == 0) BitConverter.TryWriteBytes(b.Preamble.AsSpan(slot), (short)r.Next(-4, 40));
            }
            if (r.Next(4) == 0 && b.States.Count > 0) b.States[r.Next(b.States.Count)].ID = -300;
            yield return ($"seed{seed}", b);
        }
    }

    /// <summary>Random data, in which every index is one of the file or -1</summary>
    private static BHV Make(int seed, short version, int preamble, int states = 5, int animations = 4)
    {
        var random = new Random(seed);
        byte[] Bytes(int count)
        {
            var bytes = new byte[count];
            for (var i = 0; i < count; i++)
                bytes[i] = random.Next(3) == 0 ? (byte)random.Next(256) : (byte)0;
            return bytes;
        }

        
        var b = new BHV { Version = version, Unk02 = 3, Preamble = Bytes(preamble), StructCSize = 0x14 };
        foreach (var slot in BhvLayout.PreambleStateSlots(b))
            BitConverter.TryWriteBytes(b.Preamble.AsSpan(slot), (short)random.Next(-1, states));

        for (var s = 0; s < states; s++)
        {
            var state = new BHV.State(b.StateSize) { ID = (short)((s * 7 % 11) * 3 + 1), Kind = (short)random.Next(-1, 9), Data = Bytes(random.Next(3) * 6) };
            state.Body = Bytes(state.Body.Length);
            foreach (var slot in BhvLayout.BodyAnimationSlots(b))
                BitConverter.TryWriteBytes(state.Body.AsSpan(slot), (short)random.Next(-1, animations));

            var transitions = s == 3 ? 0 : random.Next(1, 4);
            for (var t = 0; t < transitions; t++)
            {
                var transition = new BHV.Transition { TargetStateIndex = random.Next(states) };
                transition.Params = Bytes(version < 10 ? 0x1C : random.Next(2) == 0 ? 0x20 : 0x34);
                transition.Params[1] = (byte)(version < 10 ? 1 : transition.Params.Length == 0x20 ? 3 : 4);
                if (version >= 10)
                {
                    BitConverter.TryWriteBytes(transition.Params.AsSpan(4), random.Next(3) * 100);
                    BitConverter.TryWriteBytes(transition.Params.AsSpan(8), random.Next(8) / 4f);
                }
                for (var c = random.Next(4); c > 0; c--)
                {
                    byte[] types = [0, 30, 43, 48, 57, 12];
                    var condition = new BHV.Condition { Type = types[random.Next(types.Length)], Unk02 = (byte)random.Next(2), Unk03 = 1, Unk08 = (byte)random.Next(2) };
                    condition.Data = Bytes(condition.Type switch { 0 => random.Next(2) * 4, 30 => 1, 43 => random.Next(4) == 0 ? 4 : 12, 48 => 0x1C, 57 => 4, _ => random.Next(9) });
                    if (condition.Data.Length == 12)
                        BitConverter.TryWriteBytes(condition.Data.AsSpan(4), random.Next(-1, 3) * 1000);
                    transition.Conditions.Add(condition);
                }
                state.Transitions.Add(transition);
            }
            b.States.Add(state);
        }
        for (var a = 0; a < animations; a++)
        {
            var record = Bytes(b.AnimationSize);
            foreach (var field in BhvLayout.AnimationFields(b, b.Kind is BHVKind.Weapon))
                if (field.Type is BhvFieldType.F32)
                    BitConverter.TryWriteBytes(record.AsSpan(field.Offset), 0.2f);
                else if (field.Ref is BhvRefKind.TaeAnimation)
                    BitConverter.TryWriteBytes(record.AsSpan(field.Offset), random.Next(3) == 0 ? -1 : 3000 + random.Next(4));
            b.Animations.Add(record);
        }
        for (var i = 0; i < 2; i++)
            b.StructCs.Add(Bytes(b.StructCSize));
        for (var i = 0; i < 2; i++)
        {
            var d = new BHV.StructD { Unk10 = random.Next(-5, 5) };
            for (var k = 0; k <= i; k++)
                d.StructDAs.Add(Bytes(b.StructDASize));
            b.StructDs.Add(d);
        }
        if (preamble == Base)
            b.Strings = ["Idle", "Move_歩く"];
        return b;
    }

    ///------------------------------------------------------------
    /// What is known about a file, without changing it
    ///------------------------------------------------------------
    private static object Facts(string name, BHV made)
    {
        var bytes = made.Write();
        var b = BHV.Read(bytes);

        var tables = new List<string[]>();
        int Table(List<BhvField> fields)
        {
            var lines = fields.Select(f => $"{f.Offset} {f.Type} {f.LabelKey} {f.Enum ?? "-"} {f.Ref}").ToArray();
            var index = tables.FindIndex(t => t.SequenceEqual(lines));
            if (index < 0)
            {
                index = tables.Count;
                tables.Add(lines);
            }
            return index;
        }
        static string Value(BhvField field, byte[] blob) => field.Read(blob) is not { } value ? "-"
            : field.Type is BhvFieldType.F32 ? BitConverter.SingleToInt32Bits((float)value).ToString() : ((long)value).ToString();
        // One line each: kind, indices, length, table of fields | values | label
        var records = BhvRecords.Enumerate(b).Select(r =>
            $"{r.Kind} {r.State} {r.Transition} {r.Condition} {r.Index} {r.SubIndex} {r.Blob.Length} {Table(r.Fields)}"
            + $"|{string.Join(" ", r.Fields.Select(f => Value(f, r.Blob)))}"
            + $"|{BhvDisplay.LocationLabel(b, r.Kind, r.State, r.Transition, r.Condition, r.Index, r.SubIndex)}").ToArray();

        static string[] Check(BHV b, BhvCheckContext context) => BhvChecks.Check(b, context)
            .Select(f => $"{f.Severity} {f.Code} {f.Kind} {f.State} {f.Transition} {f.Condition} {f.Index}: {string.Join(" ", f.Args)}").ToArray();
        var known = new BhvCheckContext { HasTaeAnimation = id => id is 3000 or 3002, HasChangeStateMatrixRow = id => id == 100, HasSpEffectRow = id => id == 1000 };

        static string Remapped(byte[] bytes, Func<BHV, int> remap)
        {
            var b = BHV.Read(bytes);
            var dangling = remap(b);
            return $"{Hash(b.Write())} {dangling}";
        }
        var remaps = new Dictionary<string, string>();
        void Remap(string kind, int count, Func<BHV, Func<int, int>, bool, int> remap)
        {
            for (var at = 0; at <= count; at++)
            {
                remaps[$"{kind} insert {at}"] = Remapped(bytes, b => remap(b, BhvIndexRemap.InsertMap(at), false));
                if (at == count)
                    continue;
                remaps[$"{kind} delete {at}"] = Remapped(bytes, b => remap(b, BhvIndexRemap.DeleteMap(at), true));
                for (var to = 0; to < count; to++)
                    remaps[$"{kind} move {at} {to}"] = Remapped(bytes, b => remap(b, i => BhvIndexRemap.MoveMap(i, at, to), false));
            }
        }
        Remap("states", b.States.Count, BhvIndexRemap.RemapStates);
        Remap("animations", b.Animations.Count, (b, map, _) => BhvIndexRemap.RemapAnimations(b, map));

        var edits = Edits(b).Select(e => Edit(bytes, e)).ToArray();
        return new
        {
            Bytes = Convert.ToBase64String(bytes),
            Kind = b.Kind,
            KindLabel = BhvDisplay.KindLabel(b),
            Tables = tables,
            Records = records,
            Checks = Check(b, new BhvCheckContext()),
            ChecksWithData = Check(b, known),
            StateRefs = Enumerable.Range(0, b.States.Count).Select(i => BhvIndexRemap.CountStateRefs(b, i)).Select(r => $"{r.Transitions} {r.Preamble}").ToArray(),
            AnimationRefs = Enumerable.Range(0, b.Animations.Count).Select(i => BhvIndexRemap.CountAnimationRefs(b, i)).ToArray(),
            Remaps = remaps,
            Finds = new[] { "00", "0000", "000000", "0100", "" }.ToDictionary(p => p, p => BhvRecords.FindBytes(b.Preamble, Convert.FromHexString(p)).ToArray()),
            NoLabels = new[] { BhvDisplay.StateLabel(b, -1), BhvDisplay.StateLabel(b, 77), BhvDisplay.AnimationLabel(b, -1), BhvDisplay.AnimationLabel(b, 77) },
            Edits = edits,
            // C# drops transitions to negative indices with every deleted state, so these can't be compared
            Session = name.StartsWith("damaged") ? [] : Session(bytes, name.Sum(c => c)),
        };
    }

    ///------------------------------------------------------------
    /// Edits
    ///------------------------------------------------------------
    private sealed class View
    {
        public readonly BhvEditorView Editor;
        public readonly BhvFileWrapper File;
        public BHV Bhv => File.BHV;

        public View(byte[] bytes)
        {
            var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = ProjectType.AC6 } };
            project.Handler = new ProjectEditorHandler(project);
            Editor = new BhvEditorView(null, project);
            var binder = new BhvBinderWrapper(project, new FileDictionaryEntry { Filename = "c0000", Path = "/chr/c0000.behbnd.dcx" }, null);
            File = new BhvFileWrapper(binder, @"N:\x\w315.bhv", 7000620, BHV.Read(bytes));
            Editor.Selection.SelectFile(File);
        }

        /// <summary>What the Properties window shows</summary>
        public string Shown
        {
            get
            {
                var s = Editor.Selection;
                return s.Target switch
                {
                    BhvTarget.State => $"State {s.StateIndex}",
                    BhvTarget.Transition => $"Transition {s.StateIndex} {s.TransitionIndex}",
                    BhvTarget.Condition => $"Condition {s.StateIndex} {s.TransitionIndex} {s.ConditionIndex}",
                    BhvTarget.Animation => $"Animation {s.AnimationIndex}",
                    _ => s.Target.ToString(),
                };
            }
        }

        public (string Message, bool IsWarning) Question;

        private T Private<T>(string name) =>
            (T)typeof(BhvStructureEdits).GetField(name, BindingFlags.NonPublic | BindingFlags.Instance).GetValue(Editor.Structure);

        /// <summary>Runs an edit as the windows do, and says yes when asked</summary>
        public void Run(string edit)
        {
            var words = edit.Split(' ');
            int N(int i) => int.Parse(words[i]);
            var (structure, selection) = (Editor.Structure, Editor.Selection);
            Question = default;
            switch (words[0])
            {
                case "AddState": structure.AddState(File); break;
                case "DuplicateState": selection.SelectState(N(1)); structure.DuplicateState(File, N(1)); break;
                case "DeleteState": selection.SelectState(N(1)); structure.DeleteState(File, N(1)); break;
                case "AddAnimation": structure.AddAnimation(File); break;
                case "DuplicateAnimation": selection.SelectAnimation(N(1)); structure.DuplicateAnimation(File, N(1)); break;
                case "DeleteAnimation": selection.SelectAnimation(N(1)); structure.DeleteAnimation(File, N(1)); break;
                case "AddTransition": selection.SelectState(N(1)); structure.AddTransition(File, N(1), N(2)); break;
                case "DuplicateTransition": Select(N(1), N(2)); structure.DuplicateTransition(File, N(1), N(2)); break;
                case "DeleteTransition": Select(N(1), N(2)); structure.DeleteTransition(File, N(1), N(2)); break;
                case "MoveTransition": Select(N(1), N(2)); structure.MoveTransition(File, N(1), N(2), N(3)); break;
                case "AddCondition": Select(N(1), N(2)); structure.AddCondition(File, N(1), N(2)); break;
                case "DuplicateCondition": Select(N(1), N(2), N(3)); structure.DuplicateCondition(File, N(1), N(2), N(3)); break;
                case "DeleteCondition": Select(N(1), N(2), N(3)); structure.DeleteCondition(File, N(1), N(2), N(3)); break;
                case "MoveCondition": Select(N(1), N(2), N(3)); structure.MoveCondition(File, N(1), N(2), N(3), N(4)); break;
                case "ResizeState":
                    var state = Bhv.States[N(1)];
                    structure.Resize(File, () => state.Data, v => state.Data = v, N(2));
                    break;
                case "ResizeCondition":
                    var condition = Bhv.States[N(1)].Transitions[N(2)].Conditions[N(3)];
                    structure.Resize(File, () => condition.Data, v => condition.Data = v, N(4));
                    break;
                case "Bytes":
                    // The number of the record, the offset, and the new bytes
                    Editor.Edit(new BhvBytesChange(File, () => BhvRecords.Enumerate(Bhv).ElementAt(N(1)).Blob, N(2), Convert.FromHexString(words[3])));
                    break;
                case "Field":
                    // The number of the record, that of the field, and the new value
                    var field = BhvRecords.Enumerate(Bhv).ElementAt(N(1)).Fields[N(2)];
                    Editor.Edit(new BhvBytesChange(File, () => BhvRecords.Enumerate(Bhv).ElementAt(N(1)).Blob, field.Offset,
                        field.Encode(double.Parse(words[3], System.Globalization.CultureInfo.InvariantCulture))));
                    break;
                case "Undo": Editor.ActionManager.UndoAction(); break;
                case "Redo": Editor.ActionManager.RedoAction(); break;
                default: Value(words[0], words.Skip(1).SkipLast(1).Select(int.Parse).ToArray(), N(words.Length - 1)); break;
            }

            if (Private<Action>("PendingAction") is { } confirmed)
            {
                Question = (Private<string>("PendingMessage"), Private<bool>("PendingWarning"));
                confirmed();
                typeof(BhvStructureEdits).GetField("PendingAction", BindingFlags.NonPublic | BindingFlags.Instance).SetValue(structure, null);
            }
            structure.Flush();
        }

        private void Select(int state, int transition, int condition = -1)
        {
            Editor.Selection.SelectState(state);
            if (condition < 0)
                Editor.Selection.SelectTransition(transition);
            else
                Editor.Selection.SelectCondition(transition, condition);
        }

        private void Value(string name, int[] at, int to)
        {
            BHV.Condition condition = null;
            if (name.StartsWith("Condition"))
                condition = Bhv.States[at[0]].Transitions[at[1]].Conditions[at[2]];
            void Set<T>(Func<T> get, Action<T> set, T value) { if (!get().Equals(value)) Editor.SetValue(File, get, set, value); }
            switch (name)
            {
                case "FileUnk02": Set(() => Bhv.Unk02, v => Bhv.Unk02 = v, (short)to); break;
                case "StateId": var one = Bhv.States[at[0]]; Set(() => one.ID, v => one.ID = v, (short)to); break;
                case "StateKind": var other = Bhv.States[at[0]]; Set(() => other.Kind, v => other.Kind = v, (short)to); break;
                case "TransitionTarget": var t = Bhv.States[at[0]].Transitions[at[1]]; Set(() => t.TargetStateIndex, v => t.TargetStateIndex = v, to); break;
                case "ConditionType": Set(() => condition.Type, v => condition.Type = v, (byte)to); break;
                case "ConditionUnk02": Set(() => condition.Unk02, v => condition.Unk02 = v, (byte)to); break;
                case "ConditionUnk03": Set(() => condition.Unk03, v => condition.Unk03 = v, (byte)to); break;
                case "ConditionUnk08": Set(() => condition.Unk08, v => condition.Unk08 = v, (byte)to); break;
                case "ConditionUnk0B": Set(() => condition.Unk0B, v => condition.Unk0B = v, (byte)to); break;
                case "StructDUnk10": var d = Bhv.StructDs[at[0]]; Set(() => d.Unk10, v => d.Unk10 = v, to); break;
                default: throw new Exception(name);
            }
        }
    }

    /// <summary>Every edit there is, of every object</summary>
    private static List<string> Edits(BHV b)
    {
        var edits = new List<string> { "AddState", "AddAnimation", $"FileUnk02 {b.Unk02 + 1}" };
        for (var i = 0; i < b.StructDs.Count; i++)
            edits.Add($"StructDUnk10 {i} {-70000 - i}");
        for (var a = 0; a < b.Animations.Count; a++)
            edits.AddRange([$"DuplicateAnimation {a}", $"DeleteAnimation {a}"]);
        for (var s = 0; s < b.States.Count; s++)
        {
            edits.AddRange([$"DuplicateState {s}", $"DeleteState {s}", $"AddTransition {s} -1", $"AddTransition {s} {(s + 2) % b.States.Count}",
                $"StateId {s} {500 + s}", $"StateKind {s} -{s + 2}", $"ResizeState {s} 0", $"ResizeState {s} 9"]);
            var transitions = b.States[s].Transitions;
            for (var t = 0; t < transitions.Count; t++)
            {
                edits.AddRange([$"DuplicateTransition {s} {t}", $"DeleteTransition {s} {t}", $"MoveTransition {s} {t} 1", $"MoveTransition {s} {t} -1",
                    $"MoveTransition {s} {t} 2", $"TransitionTarget {s} {t} {Math.Abs(transitions[t].TargetStateIndex + 1) % b.States.Count}", $"AddCondition {s} {t}"]);
                var conditions = transitions[t].Conditions;
                for (var c = 0; c < conditions.Count; c++)
                    edits.AddRange([$"DuplicateCondition {s} {t} {c}", $"DeleteCondition {s} {t} {c}", $"MoveCondition {s} {t} {c} 1", $"MoveCondition {s} {t} {c} -1",
                        $"ConditionType {s} {t} {c} 200", $"ConditionUnk02 {s} {t} {c} 7", $"ConditionUnk03 {s} {t} {c} 8", $"ConditionUnk08 {s} {t} {c} 9",
                        $"ConditionUnk0B {s} {t} {c} 10", $"ResizeCondition {s} {t} {c} 3", $"ResizeCondition {s} {t} {c} 40"]);
            }
        }
        var n = 0;
        foreach (var record in BhvRecords.Enumerate(b))
        {
            if (record.Blob.Length > 0)
            {
                edits.Add($"Bytes {n} {record.Blob.Length / 2} 0102030405");
                // Past the end, and with no effect
                if (n % 5 == 0)
                    edits.AddRange([$"Bytes {n} {record.Blob.Length - 1} F0F1F2", $"Bytes {n} 0 {record.Blob[0]:X2}"]);
            }
            if (record.State <= 0 && record.Index <= 0)
                for (var f = 0; f < record.Fields.Count; f++)
                    if (record.Fields[f].Offset + record.Fields[f].Size <= record.Blob.Length && !(record.Fields[f].Ref is BhvRefKind.State && b.States.Count < 3) && !(record.Fields[f].Ref is BhvRefKind.Animation && b.Animations.Count < 3))
                        edits.Add($"Field {n} {f} {(record.Fields[f].Type is BhvFieldType.F32 ? "-1.75" : "2")}");
            n++;
        }
        return edits;
    }

    /// <summary>Edit, the bytes after it (or - when nothing happened), what is shown then, the question before</summary>
    private static string Edit(byte[] bytes, string edit)
    {
        var view = new View(bytes);
        var before = Hash(view.Bhv.Write());
        view.Run(edit);
        if (!view.Editor.ActionManager.CanUndo())
        {
            if (view.File.IsDirty || Hash(view.Bhv.Write()) != before)
                throw new Exception($"{edit} has no step");
            return $"{edit}|-";
        }
        var (after, shown) = (Hash(view.Bhv.Write()), view.Shown);
        if (!view.File.IsDirty)
            throw new Exception($"{edit} isn't unsaved");
        view.Editor.ActionManager.UndoAction();
        if (view.File.IsDirty || Hash(view.Bhv.Write()) != before)
            throw new Exception($"{edit} isn't undone");
        view.Editor.ActionManager.RedoAction();
        if (Hash(view.Bhv.Write()) != after || view.Shown != shown)
            throw new Exception($"{edit} isn't redone");
        return $"{edit}|{after}|{shown}|{(view.Question.Message is { } message ? $"{view.Question.IsWarning} {message}" : "")}";
    }

    /// <summary>Random edits in a row with undo, redo and saves between them; each with the bytes and whether it is unsaved</summary>
    private static string[] Session(byte[] bytes, int seed)
    {
        var random = new Random(seed);
        var view = new View(bytes);
        var steps = new List<string>();
        for (var n = 0; n < 250; n++)
        {
            string step;
            var choice = random.Next(10);
            if (choice == 0)
            {
                step = "Save";
                view.File.Edits.EndSave(view.File.Edits.BeginSave());
            }
            else
            {
                var edits = Edits(view.Bhv).Where(e => !e.StartsWith("StateId")).ToList();
                step = choice switch { 1 or 2 or 3 => "Undo", 4 or 5 => "Redo", _ => edits[random.Next(edits.Count)] };
                view.Run(step);
            }
            steps.Add($"{step}|{Hash(view.Bhv.Write())}|{view.File.IsDirty}");
        }
        return steps.ToArray();
    }

    ///------------------------------------------------------------
    /// A project
    ///------------------------------------------------------------
    private const string Folder = @"N:\FNR\data\INTERROOT_win64\chr\";

    private static byte[] Binder(params (string Name, int Id, byte[] Bytes)[] entries)
    {
        var binder = new BND4 { Version = "13010000", Compression = DCXType.DCX_DFLT_11000_44_9_15 };
        foreach (var (name, id, bytes) in entries)
            binder.Files.Add(new BinderFile(SoulsFormats.Binder.FileFlags.Flag1, id, Folder + name, bytes));
        return binder.Write();
    }

    private static Dictionary<string, string> Read(string root) => Directory.GetFiles(root, "*", SearchOption.AllDirectories)
        .ToDictionary(f => Path.GetRelativePath(root, f).Replace('\\', '/'), f => Convert.ToBase64String(File.ReadAllBytes(f)));

    private static object Project()
    {
        var temp = Directory.CreateTempSubdirectory("HavokBhvBackend").FullName;
        try
        {
            byte[] body = Make(20, 12, Base).Write(), left = Make(21, 12, Weapon).Write(), right = Make(22, 12, Weapon).Write(), old = Make(23, 10, Weapon).Write();
            var empty = new BHV { Version = 12, Preamble = [] }.Write();
            byte[] tae = [1, 2, 3, 4], cut = left[..^40];
            var packed = Make(24, 12, Weapon);
            packed.Compression = DCXType.DCX_DFLT_11000_44_9_15;

            void Put(string path, byte[] data)
            {
                Directory.CreateDirectory(Path.GetDirectoryName(Path.Join(temp, path)));
                File.WriteAllBytes(Path.Join(temp, path), data);
            }
            Put("game/chr/c0000.behbnd.dcx", Binder(("c0000\\basenormal.bhv", 7000600, body), ("c0000\\weapon.bhv", 7000610, empty),
                ("c0000\\w315.BHV", 7000935, left), ("c0000\\tae_action\\a00.tae", 5000, tae)));
            Put("game/chr/c0200.behbnd.dcx", Binder(("c0200\\w001.bhv", 7000621, left), ("c0200\\w002.bhv", 7000622, right), ("c0200\\w003.bhv", 7000623, old),
                ("c0200\\w004.bhv", 7000624, packed.Write()), ("c0200\\tae_action\\a00.tae", 5000, tae)));
            // One that is changed, one that is new, one that can't be read
            Put("project/chr/c0200.behbnd.dcx", Binder(("c0200\\w001.bhv", 7000621, right), ("c0200\\w002.bhv", 7000622, right), ("c0200\\w003.bhv", 7000623, cut),
                ("c0200\\w004.bhv", 7000624, packed.Write()), ("c0200\\w009.bhv", 7000629, old), ("c0200\\tae_action\\a00.tae", 5000, tae)));
            // Not a binder, no behaviors, and no behavior that can be read
            Put("game/chr/c3000.behbnd.dcx", tae);
            Put("game/chr/c3001.behbnd.dcx", Binder(("c3001\\tae_action\\a00.tae", 5000, tae)));
            Put("game/chr/c3002.behbnd.dcx", Binder(("c3002\\w001.bhv", 7000621, cut)));
            // Only in the project, and not in the list of the game's files
            Put("project/chr/c9998.behbnd.dcx", Binder(("c9998\\w001.bhv", 7000621, left)));
            Put("project/chr/zz_test.behbnd.dcx", Binder(("zz_test\\w001.bhv", 7000621, right)));

            var files = Read(temp);
            Logged.Lines.Clear();
            var project = Open(temp);
            var bank = project.Handler.BehaviorData.PrimaryBank;
            var loaded = Logged.Lines.Order(StringComparer.Ordinal).ToArray();
            var binders = bank.Binders.Select(b => new
            {
                b.Name, Path = b.FilePath, Files = b.Files.Select(f => $"{f.EntryID} {f.Name} {f.Key}").ToArray(), b.UnreadableFiles, b.OtherEntryCount
            }).DistinctBy(b => b.Path).ToArray();
            var statuses = Statuses(bank);

            // The same two edits as in the test: one more state in two files of one binder and in one of another
            BhvFileWrapper File_(string binder, string name) => bank.Binders.First(b => b.Name == binder).Files.First(f => f.Name == name);
            string[] edited = ["c0000 w315.BHV", "c0200 w002.bhv", "c0200 w004.bhv", "zz_test w001.bhv"];
            foreach (var file in edited.Select(e => File_(e.Split(' ')[0], e.Split(' ')[1])))
            {
                BhvStructureOps.AddState(file.BHV);
                file.MarkChanged();
            }
            var unsaved = bank.GetDirtyFiles().Distinct().ToArray();
            Logged.Lines.Clear();
            bank.SaveAllDirty(true);
            var savedLog = Logged.Lines.ToArray();
            var after = Read(temp).Where(f => files.GetValueOrDefault(f.Key) != f.Value && !f.Key.EndsWith(".prev")).ToDictionary();
            var statusesAfter = Statuses(bank);

            // The entry is gone, then the whole file
            var target = File_("c0200", "w002.bhv");
            Put("project/chr/c0200.behbnd.dcx", Binder(("c0200\\w001.bhv", 7000621, right)));
            target.MarkChanged();
            Logged.Lines.Clear();
            bank.SaveAllDirty(true);
            var entryMissing = Logged.Lines.Append(Logged.LastError).ToArray();
            var isStillUnsaved = target.IsDirty;
            var added = File_("zz_test", "w001.bhv");
            target.IsDirty = false;
            added.MarkChanged();
            File.Delete(Path.Join(temp, "project/chr/zz_test.behbnd.dcx"));
            Logged.Lines.Clear();
            bank.SaveAllDirty(true);

            return new
            {
                Files = files, Loaded = loaded, Binders = binders, Statuses = statuses, Edited = edited, Unsaved = unsaved, SavedLog = savedLog,
                Saved = after, StatusesAfter = statusesAfter, EntryMissing = entryMissing, IsStillUnsaved = isStillUnsaved, FileMissing = Logged.Lines.Append(Logged.LastError).ToArray()
            };
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private static string[] Statuses(BhvBank bank)
    {
        var result = new Dictionary<string, string>();
        foreach (var binder in bank.Binders)
        {
            foreach (var file in binder.Files)
            {
                var status = binder.FileStatus(file);
                // They are read in the background. A binder that isn't in the project has none to wait for
                for (var n = 0; n < 200 && status == VanillaStatus.None; n++)
                {
                    Thread.Sleep(10);
                    status = binder.FileStatus(file);
                }
                result[$"{binder.Name} {file.Name}"] = status.ToString();
            }
        }
        return result.Select(r => $"{r.Key} {r.Value}").ToArray();
    }

    private static ProjectEntry Open(string temp)
    {
        var entry = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor
            {
                ProjectName = "Test", ProjectType = ProjectType.AC6, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game")
            }
        };
        CFG.Current.Project.Project_Scan_Directory_For_Additions = true;
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        entry.Locator = new ProjectFileLocator(entry);
        entry.Locator.Initialize(null, true).Wait();
        entry.Handler = new ProjectEditorHandler(entry);
        entry.Handler.BehaviorData = new BhvData(entry);
        entry.Handler.BehaviorData.Setup().Wait();
        return entry;
    }

    private sealed class Recorder : ILoggerProvider, ILogger
    {
        public readonly List<string> Lines = [];
        public string LastError;
        public ILogger CreateLogger(string name) => this;
        public IDisposable BeginScope<T>(T state) => null;
        public bool IsEnabled(LogLevel level) => level >= LogLevel.Information;
        public void Log<T>(LogLevel level, EventId id, T state, Exception error, Func<T, Exception, string> format)
        {
            if (!IsEnabled(level))
                return;
            lock (Lines)
                Lines.Add($"{level}: {format(state, error)}");
            LastError = error?.Message;
        }
        public void Dispose() { }
    }
}
