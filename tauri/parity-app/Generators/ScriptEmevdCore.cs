using Andre.IO.VFS;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.EmevdEditor;
using StudioCore.Interface;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.RegularExpressions;

namespace Smithbox.Parity.ScriptEmevdCoreFixtures;

/// <summary>
/// Made-up event scripts of every game with layouts, and what C# makes of them: the lines, brackets, blocks, rows, problems,
/// searches, mass edits, calls shown as their event, what values are used for, and edits through the editor's own class.
/// Everything is written as short texts, which tests/emevd_logic.rs writes in the same way. A long one is only there as a hash.
///
/// For a longer look for differences: EMEVD_CASES=[files per game] and EMEVD_SEED=[number], and EMEVD_PLAIN=1 for texts without
/// hashes. Don't commit what that writes.
/// </summary>
public sealed partial class ScriptEmevdCore : IFixtureGenerator
{
    public string Crate => "ed-emevd";

    private static readonly bool Plain = Environment.GetEnvironmentVariable("EMEVD_PLAIN") != null;
    private static readonly int Seed = int.Parse(Environment.GetEnvironmentVariable("EMEVD_SEED") ?? "1");
    private static readonly int? Cases = Environment.GetEnvironmentVariable("EMEVD_CASES") is { } cases ? int.Parse(cases) : null;

    private static readonly CaptureLog Log = new();

    /// <summary>The games with layouts, and how many files are made up for them.</summary>
    private static readonly (ProjectType Type, int Files)[] Games =
    [
        (ProjectType.ER, 22), (ProjectType.DS3, 12), (ProjectType.BB, 10), (ProjectType.SDT, 10), (ProjectType.AC6, 10), (ProjectType.NR, 12),
        (ProjectType.DS1, 3), (ProjectType.DS1R, 7), (ProjectType.DS2, 3), (ProjectType.DS2S, 7), (ProjectType.DB_NT, 8),
    ];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ScriptEmevdCore).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        AppContext.SetData("APP_CONTEXT_BASE_DIRECTORY", data + Path.DirectorySeparatorChar);
        Startup.Current ??= new Startup();
        Startup.Current.Program_Language = "English";
        CFG.Current ??= new CFG();
        CFG.Current.EmevdEditor.EmevdEditor_Structured_View = true;
        StudioCore.Smithbox.SbLoggerFactory = LoggerFactory.Create(b => b.AddProvider(Log));
        LOC.Setup();
        LOC.Load();

        var catalogs = Games.ToDictionary(g => g.Type, g => EmevdCatalog.Load(Path.Join(data, "Assets", "EMEVD", "Layouts", $"{EmevdCatalog.LayoutName(g.Type)}.json")));
        fixtures.Json("emevd_core/flow.json", Flow(catalogs.Values.ToArray()));
        fixtures.Json("emevd_core/rules.json", Rules(catalogs));
        foreach (var (type, files) in Games)
        {
            var random = new Random(Seed * 1000 + (int)type);
            var maker = new Maker(catalogs[type], random);
            var made = new List<object>();
            for (var file = 0; file < (Cases ?? files); file++)
                made.Add(new World(type, catalogs[type], maker.File(type)).Run(random, maker));
            foreach (var special in maker.Special(type))
                made.Add(new World(type, catalogs[type], special).Run(random, maker));
            fixtures.Json($"emevd_core/{catalogs[type].Game}.json", made.ToArray());
        }
    }

    // ---- What doesn't need events ----

    private static object Flow(EmevdCatalog[] catalogs)
    {
        var tables = typeof(EmevdControlFlow);
        const BindingFlags hidden = BindingFlags.NonPublic | BindingFlags.Static;
        var shared = (Dictionary<(int Bank, int ID), EmevdFlow>)tables.GetField("Shared", hidden).GetValue(null);
        var own = (Dictionary<string, Dictionary<(int Bank, int ID), EmevdFlow>>)tables.GetField("PerGame", hidden).GetValue(null);
        var known = shared.Keys.Concat(own.Values.SelectMany(t => t.Keys))
            .Concat(catalogs.SelectMany(c => c.Classes.Values.SelectMany(k => k.Instructions.Values.Select(i => (Bank: i.Bank, ID: i.ID))))).ToHashSet();
        // Beside each one there are IDs that no table has
        var asked = known.SelectMany(k => new[] { k, (k.Bank, k.ID + 1), (k.Bank, -k.ID - 1), (k.Bank + 1, k.ID) })
            .Append((int.MinValue, int.MaxValue)).Append((1014, 5)).Distinct().Order().ToArray();
        return new
        {
            Asked = asked.GroupBy(a => a.Item1).Select(g => $"{g.Key}: {string.Join(",", g.Select(a => a.Item2))}").ToArray(),
            Games = catalogs.Select(c => c.Game).Append("XX").Append(null).Select(game => new
            {
                Game = game,
                HasFlow = EmevdControlFlow.HasFlow(game),
                Flow = string.Join(" ", asked.Select(a => (a, Flow: EmevdControlFlow.Find(game, a.Item1, a.Item2))).Where(f => f.Flow.Kind != EmevdFlowKind.None || f.Flow.ArgOffset != -1)
                    .Select(f => $"{f.a.Item1}.{f.a.Item2}={f.Flow.Kind}{(f.Flow.ArgOffset < 0 ? "" : f.Flow.ArgOffset)}"))
            }).ToArray()
        };
    }

    private static object Rules(Dictionary<ProjectType, EmevdCatalog> catalogs)
    {
        var random = new Random(Seed);
        string[] names = ["m10_00_00_00", "m12_05_00_00", "m49_99_00_00", "m50_00_00_00", "m88_01_00_00", "m89_00_00_00", "m60_44_35_00", "m60_44_35_09", "m60_44_35_10",
            "m61_48_40_02", "common", "common_func", "m10_00_00", "m10_00_00_00_x", "m1_00_00_00", "", "M10_00_00_00", "m10_00_00_00 ", "m10_-1_00_00"];
        var flags = names.SelectMany(name => Enumerable.Range(0, 5).Select(_ =>
        {
            var (common, slot, id, index) = (random.Next(4) > 0, random.Next(-2, 4), random.Next(6) == 0 ? uint.MaxValue : random.NextInt64(uint.MaxValue), random.Next(5000));
            return $"{name}|{(common ? 1 : 0)}|{slot}|{id}|{index}={EmevdChecks.OwnFlag(name, common, slot, id, index)?.ToString() ?? "-"}";
        })).ToArray();

        // Two events that differ in one thing at most
        var maker = new Maker(catalogs[ProjectType.ER], random);
        var pairs = Enumerable.Range(0, 60).Select(_ =>
        {
            var a = maker.Small(random.NextInt64(5000));
            var b = EmevdCompare.Clone(a);
            maker.ChangeOne(b);
            return $"{Text.Of(a)} => {Text.Of(b)} => {(EmevdCompare.SameEvent(a, b) ? 1 : 0)}{(EmevdCompare.SameBody(a, b) ? 1 : 0)}";
        }).ToArray();
        var copies = Enumerable.Range(0, 10).Select(_ =>
        {
            var ev = maker.Small(random.NextInt64(5000));
            ev.Name = "A name";
            ev.EmptyParametersOffset = random.Next(-1, 2);
            var id = random.NextInt64(-5, 5000);
            return $"{Text.Of(ev)} => {id} => {Text.Of(EmevdEventOps.Copy(ev, id))}";
        }).ToArray();
        var files = Enumerable.Range(0, 40).Select(_ =>
        {
            EMEVD Make() => new((EMEVD.Game)random.Next(4, 6 - random.Next(2)) - 1)
            {
                LinkedFileOffsets = Enumerable.Range(0, random.Next(2)).Select(_ => (long)random.Next(2)).ToList(),
                StringData = Enumerable.Range(0, random.Next(2)).Select(_ => (byte)random.Next(2)).ToArray()
            };
            string Of(EMEVD file) => $"{(int)file.Format}|{string.Join(",", file.LinkedFileOffsets)}|{Convert.ToHexString(file.StringData)}";
            var (a, b) = (Make(), Make());
            return $"{Of(a)} => {Of(b)} => {(EmevdCompare.SameProperties(a, b) ? 1 : 0)}";
        }).ToArray();
        var free = Enumerable.Range(0, 30).Select(_ =>
        {
            var ids = Enumerable.Range(0, random.Next(8)).Select(_ => (long)random.Next(-2, 8)).ToArray();
            var start = random.Next(-3, 9);
            return $"{string.Join(",", ids)} => {start} => {EmevdEventOps.NextFreeId(ids.Select(id => new EMEVD.Event(id)), start)}";
        }).ToArray();
        return new
        {
            OwnFlags = flags,
            Pairs = pairs,
            Copies = copies,
            Files = files,
            FreeIds = free,
            Ranges = Enum.GetValues<EmevdArgType>().Select(t => $"{EmevdDecoded.TypeName(t)}={EmevdDecoded.Range(t)}").ToArray(),
            // The new instructions of every layout, bank by bank
            New = catalogs.Values.Select(c => $"{c.Game} {string.Join(" ", c.Classes.Values.Select(k => $"{k.Bank}={Text.Hash(string.Join(" ", k.Instructions.Values.Select(i => Text.Of(EmevdStructureEdit.NewInstruction(i)))))}"))}").ToArray()
        };
    }

    // ---- A project with two files ----

    /// <param name="Common">How many of the events, from the end, are in the file with the shared events.</param>
    private sealed record Made(string Name, List<EMEVD.Event> Events, int Common, int Edits);

    private sealed class World
    {
        private readonly EmevdCatalog Catalog;
        private readonly Made Made;
        private readonly EmevdBank Bank;
        private readonly EmevdFileWrapper[] Files;
        private readonly EmevdEditorView View;

        public World(ProjectType type, EmevdCatalog catalog, Made made)
        {
            (Catalog, Made) = (catalog, made);
            var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = type, ProjectPath = "/nowhere", DataPath = "/nowhere" } };
            project.Handler = new ProjectEditorHandler(project);
            Bank = new EmevdBank(project, EmptyVirtualFileSystem.Instance);
            var byName = (Dictionary<string, EmevdFileWrapper>)typeof(EmevdBank).GetField("ByName", BindingFlags.NonPublic | BindingFlags.Instance).GetValue(Bank);
            var own = made.Events.Count - made.Common;
            Files = [File(made.Name, made.Events.Take(own)), File(Bank.SharedEventFiles[0], made.Events.Skip(own))];
            byName[Files[1].Name] = Files[1];
            project.Handler.EmevdData = new EmevdData(project) { Catalog = catalog, PrimaryBank = Bank };

            // Only what the edits use: the windows need ImGui
            View = (EmevdEditorView)RuntimeHelpers.GetUninitializedObject(typeof(EmevdEditorView));
            View.Project = project;
            View.ActionManager = new ActionManager();
            View.Selection = new EmevdSelection(View);
            View.BlockView = new EmevdBlockView(View);
            View.Structure = new EmevdStructureEditor(View);
        }

        private EmevdFileWrapper File(string name, IEnumerable<EMEVD.Event> events)
        {
            var file = new EmevdFileWrapper(Bank, $"/event/{name}.emevd.dcx", name, false, null);
            var emevd = new EMEVD();
            emevd.Events.AddRange(events);
            typeof(EmevdFileWrapper).GetProperty("Emevd").SetValue(file, emevd);
            typeof(EmevdFileWrapper).GetMethod("Reindex", BindingFlags.NonPublic | BindingFlags.Instance).Invoke(file, [emevd]);
            return file;
        }

        private EmevdFileWrapper FileOf(int index) => Files[index < Made.Events.Count - Made.Common ? 0 : 1];

        private int IndexOf(EMEVD.Event ev) => Made.Events.FindIndex(e => ReferenceEquals(e, ev));

        private (object, EMEVD.Event) Resolve(object file, long id) => Bank.ResolveEvent((EmevdFileWrapper)file, id);

        private static bool IsStored(long flag) => flag % 3 != 0;

        private EmevdScript Script() => View.BlockView.CurrentScript;

        private List<EmevdRow> Rows() => Hidden<List<EmevdRow>>("Rows");

        private T Hidden<T>(string field) => (T)typeof(EmevdBlockView).GetField(field, BindingFlags.NonPublic | BindingFlags.Instance).GetValue(View.BlockView);

        private void Select(int index)
        {
            View.Selection.SelectFile(FileOf(index));
            View.Selection.SelectEvent(Made.Events[index]);
        }

        public object Run(Random random, Maker maker)
        {
            var inputs = Made.Events.Select(Text.Of).ToArray();
            // Before the edits, which change the events that others start
            var read = Enumerable.Range(0, Made.Events.Count).Select(i => Read(i, random, maker)).ToArray();
            var own = Made.Events.Count - Made.Common;
            var scripts = Made.Events.Select(e => EmevdScript.Build(Catalog, e)).ToArray();
            var flags = EmevdChecks.RunOwnFlags(Made.Name, scripts.Take(own).ToArray(),
                id => Bank.ResolveEvent(Files[0], id).ev is { } ev ? EmevdScript.Build(Catalog, ev) : null, IsStored).Select(p => $"{p.EventId}: {Problem(p)}").ToArray();
            for (var i = 0; i < read.Length; i++)
            {
                read[i]["In"] = inputs[i];
                Put(read[i], "Edits", Edits(i, random, maker));
            }
            var all = new Dictionary<string, object> { ["File"] = Made.Name, ["Common"] = Made.Common, ["Events"] = read };
            Put(all, "OwnFlags", flags);
            return all;
        }

        private static void Put(Dictionary<string, object> to, string name, string[] list)
        {
            if (list.Length > 0)
                to[name] = list;
        }

        private static void Put(Dictionary<string, object> to, string name, string text)
        {
            if (text.Length > 0)
                to[name] = Text.Short(text);
        }

        private static string Problem(EmevdProblem p) => $"{p.Kind}@{p.Line} {p.Detail}";

        // ---- Reading ----

        private Dictionary<string, object> Read(int index, Random random, Maker maker)
        {
            var ev = Made.Events[index];
            var file = FileOf(index);
            Select(index);
            var script = Script();
            var lines = script.Lines;
            var tree = script.Nodes;
            var result = new Dictionary<string, object>();

            Put(result, "Lines", string.Join(" ", lines.Select(l => Line(ev, l))));
            Put(result, "Names", string.Join("\n", lines.Select(Names)));
            Put(result, "Counts", $"{script.BadParams} {script.UndecodedLines} {string.Join(" ", new[] { 1, 2, 4 }.Select(size => EmevdArgEditor.NextSlot(script, size)))} {string.Join(" ", script.Slots.Select(s => EmevdScript.SlotName(s.Source, s.Size)))}");
            Put(result, "Spans", script.Spans.Count == 0 ? "" : $"{script.LaneCount}: {Spans(script.Spans)}");
            // The brackets beside the blocks, which are the other caller of AssignLanes
            var drawn = Hidden<List<EmevdSpan>>("DrawnSpans");
            Put(result, "Drawn", drawn.Count == 0 ? "" : $"{Hidden<int>("DrawnLanes")}: {Spans(drawn)}");
            Put(result, "Tree", Tree(tree));
            var (order, counts) = EmevdStructure.Compile(script, tree);
            Put(result, "Compiled", $"{Text.Runs(order)} {Counts(counts)}");
            Put(result, "Structured", string.Join(",", EmevdStructure.StructuredLines(tree).Order()));

            var rows = EmevdStructure.Rows(tree);
            Put(result, "Rows", string.Join(" ", rows.Select(Row)));
            Put(result, "Places", string.Join(" ", rows.Select(r => Place(tree, View.Structure.TargetOf(r)))));
            var heads = rows.Where(r => r.EndRow >= 0).Select(r => r.Line).ToArray();
            if (heads.Length > 0)
            {
                var collapsed = heads.Where(_ => random.Next(3) == 0).DefaultIfEmpty(heads[0]).ToHashSet();
                var hidden = new Dictionary<int, int>();
                var some = EmevdStructure.Rows(tree, collapsed.Contains, hidden);
                result["Collapsed"] = $"{string.Join(",", collapsed.Order())} => {Text.Short($"{string.Join(" ", some.Select(Row))} {Counts(hidden)}")}";
            }

            Put(result, "Problems", EmevdChecks.Run(script, id => Bank.ResolveEvent(file, id).ev, IsStored).Select(Problem).ToArray());
            if (lines.Count > 0)
                result["Leads"] = string.Join(" ", Enumerable.Range(0, 3).Select(_ =>
            {
                var some = maker.Selection(lines.Count);
                return $"{string.Join(",", some)}>{string.Join(",", EmevdStructureEdit.UnitLeads(script, tree, some))}";
            }));
            Put(result, "Calls", string.Join(" ", lines.Where(l => l.CallTarget >= 0).Select(l => l.CallTarget).Distinct()
                .Select(id => $"{id}>{string.Join(",", EmevdEventOps.CallLines(script, id).Select(l => l.Index))}")));
            Put(result, "Search", Enumerable.Range(0, lines.Count == 0 ? 0 : 2).Select(_ => Search(ev, maker)).ToArray());
            Put(result, "Mass", Enumerable.Range(0, lines.Count == 0 ? 0 : 2).Select(_ => Mass(ev, maker)).ToArray());
            Put(result, "Inline", string.Join(" ", lines.Where(l => l.CallTarget >= 0).Select(l => Inline(ev, l, Bank.ResolveEvent(file, l.CallTarget).ev)).Where(t => t != null)));
            Put(result, "Uses", string.Join(" ", lines.SelectMany(l => l.Decoded.Args.Select(a => (l, a))).Where(x => x.a.Def.Role != EmevdArgRole.None || x.l.Kind == EmevdBlockKind.Call)
                .Select(x => (x.l, x.a, uses: EmevdValueRoles.Uses(Catalog, file, x.l, x.a, Resolve)))
                .Where(x => x.uses.Count > 0).Select(x => $"{x.l.Index}.{x.a.Offset}>{Uses(x.uses, x.a.Int)}")
                .Concat(script.Slots.Select(s => $"{EmevdScript.SlotName(s.Source, s.Size)}>{Uses(EmevdValueRoles.SlotUses(Catalog, file, ev, s.Source, s.Size, Resolve), -2)}"))));
            return result;
        }

        private static string Line(EMEVD.Event ev, EmevdLine l)
        {
            var text = new StringBuilder("CWSEGLFIMU"[(int)l.Kind].ToString());
            void Add(bool isThere, string what) => text.Append(isThere ? what : "");
            Add(l.IsCap, "!");
            Add(l.FlowArgOffset >= 0, $"f{l.FlowArgOffset}");
            Add(l.SkipCount >= 0, $"n{l.SkipCount}");
            Add(l.GotoLabel >= 0, $"g{l.GotoLabel}");
            Add(l.LabelId >= 0, $"l{l.LabelId}");
            Add(l.Kind == EmevdBlockKind.Call, $"t{l.CallTarget}");
            Add(l.CallTargetIsParam, "*");
            var type = EmevdChecks.FlagTargetType(l);
            Add(type != -1, $"y{type?.ToString() ?? "*"}");
            foreach (var (target, param) in l.Params)
                text.Append($"p{target}:{ev.Parameters.FindIndex(p => ReferenceEquals(p, param))}");
            return text.ToString();
        }

        private static string Names(EmevdLine l) => $"{l.Name}|{l.Key}|" + string.Join("|", l.Decoded.Args.Select(a =>
            $"{EmevdFormat.ArgName(a)}@{a.Offset}={a.Int}/{EmevdRoleLinks.ValueOf(a)}{(EmevdValueRoles.IsPassed(l, a) ? "^" : "")} {EmevdMassEdit.ParamOf(l, a)}"));

        private static string Spans(List<EmevdSpan> spans) => string.Join(" ", spans.Select(s => $"{s.From}-{s.To}.{s.Lane}{(s.IsGoto ? "g" : "")}{(s.Broken ? "!" : "")}"));

        private static string Counts(Dictionary<int, int> counts) => string.Join(" ", counts.OrderBy(c => c.Key).Select(c => $"{c.Key}:{c.Value}"));

        private static string Tree(List<EmevdNode> nodes) => string.Join(" ", nodes.Select(n =>
        {
            var text = n.Conditions.Count > 0 ? $"({string.Join(",", n.Conditions)})" : "";
            text += $"{"_SGW"[(int)n.Kind]}{n.Line}";
            if (n.ExitLevel >= 0)
                text += $"^{n.ExitLevel}";
            if (n.IsBlock)
                text += $"[{Tree(n.Body)}]";
            if (n.ElseLine >= 0)
                text += $"e{n.ElseLine}[{Tree(n.Else)}]";
            if (n.Kind == EmevdNodeKind.Switch)
                text += $"d[{Tree(n.Default)}]" + string.Concat(n.Cases.Select(c => $"c[{Tree(c)}]"));
            return text;
        }));

        private static string Row(EmevdRow r)
        {
            var kind = r.Kind switch { EmevdRowKind.BlockEnd => "E", EmevdRowKind.Section => "D", _ => r.IsElse ? "e" : r.IsCase ? "c" : "_" };
            return $"{kind}{r.Line}.{r.Depth}{(r.EndRow >= 0 ? $">{r.EndRow}" : "")}{(r.ConditionOf >= 0 ? $"?{r.ConditionOf}" : "")}{(r.IsSwitch ? "s" : "")}{(r.Collapsed ? $"h{r.Hidden}" : "")}";
        }

        private static string Place(List<EmevdNode> tree, EmevdDropTarget at)
        {
            if (at == null)
                return "none";
            string In(List<EmevdNode> nodes, string name)
            {
                if (ReferenceEquals(nodes, at.List))
                    return name;
                foreach (var n in nodes)
                {
                    var names = new[] { "B", "E", "D" }.Concat(n.Cases.Select((_, i) => $"C{i}"));
                    foreach (var (child, part) in n.Children.Zip(names))
                    {
                        if (In(child, $"{n.Line}{part}") is { } found)
                            return found;
                    }
                }
                return null;
            }
            return $"{In(tree, "*")}<{at.Before?.Line.ToString() ?? "$"}";
        }

        private string Search(EMEVD.Event ev, Maker maker)
        {
            var query = new EmevdQuery(maker.Random.Next(4) == 0 ? null : maker.ValueIn(ev), maker.Filter(ev), maker.Random.Next(2) == 0);
            var hits = EmevdEventOps.Search(Catalog, "", ev, query).Select(h => $"{h.Line} {h.What}");
            return $"{query.Value?.ToString() ?? "~"}|{query.Instruction ?? "~"}|{(query.MatchFloats ? 1 : 0)} => {Text.Short(string.Join("; ", hits))}";
        }

        private string Mass(EMEVD.Event ev, Maker maker)
        {
            var random = maker.Random;
            var from = maker.ValueIn(ev);
            var query = new EmevdMassQuery(from, random.Next(2) == 0 ? from : from + random.Next(5000), random.Next(5) == 0 ? (EmevdArgRole)random.Next(7) : null,
                random.Next(6) == 0 ? new[] { "", " ", "equipparamGoods ", "SpEffectParam", "NpcParam", "EquipParamWeapon" }[random.Next(6)] : null,
                random.Next(4) == 0 ? maker.Filter(ev) : null, random.Next(2) == 0, (EmevdMassOp)random.Next(2),
                random.Next(3) switch { 0 => random.Next(-3, 4), 1 => random.Next(-70000, 70000), _ => random.NextInt64(-5000000000, 5000000000) });
            var changes = EmevdMassEdit.Plan(Catalog, "", ev, query)
                .Select(c => $"{c.Line}.{c.Offset} {EmevdDecoded.TypeName(c.Type)} {c.Old}>{c.New} {Convert.ToHexString(c.OldBytes)}>{(c.OutOfRange ? "x" : Convert.ToHexString(c.NewBytes))} {c.What}");
            return $"{query.From}|{query.To}|{query.Role?.ToString() ?? "~"}|{query.ParamName ?? "~"}|{query.Instruction ?? "~"}|{(query.IncludeCallTargets ? 1 : 0)}|{query.Op}|{query.Operand} => {Text.Short(string.Join("; ", changes))}";
        }

        private string Inline(EMEVD.Event ev, EmevdLine call, EMEVD.Event target)
        {
            if (target == null)
                return null;
            EmevdInlined made = null;
            try
            {
                made = EmevdInline.Build(Catalog, call, target);
            }
            catch (ArgumentException)
            {
                // C# checks a parameter with less than no byte, or with nearly as many as an int holds, wrongly, and Array.Copy throws.
                // The Rust has no answer, as for others that don't fit
            }
            if (made == null)
                return $"{call.Index}>-";
            var args = made.Line.Decoded.Args.Select((a, i) =>
                $"{a.Offset}{made.CallArg[i] switch { -1 => "=", EmevdInlined.Unaligned => "?", var from => $"<{from}" }}{(made.Line.Params.TryGetValue(a.Offset, out var p) ? $"p{ev.Parameters.FindIndex(o => ReferenceEquals(o, p))}" : "")}");
            return $"{call.Index}>{Text.Of(made.Line.Instr)}({string.Join(",", args)})";
        }

        /// <summary>The uses, each with its path and with what it makes of some values.</summary>
        private string Uses(List<EmevdRoleUse> uses, long value) => string.Join("+", uses.Select(u =>
            string.Concat(u.Path.Select(s => $"{(ReferenceEquals(s.File, Files[0]) ? "o" : "c")}{IndexOf(s.Event)}X{s.Source}_{Math.Max(0, s.Size)}/"))
            // Less than no byte is as many as none in the Rust
            + $"{u.Line.Index}.{u.Arg.Offset}*{Math.Max(0, u.Bytes)}"
            + string.Concat(new[] { value, -1, 0x1_FFFF_FFFF, 0x89AB_CDEF }.Select(v => $",{EmevdValueRoles.ValueAt(u, v)}"))));

        // ---- Edits ----

        /// <summary>
        /// Edits of an event as "[+][what] => [outcome]". One with a + stays, the others are undone.
        /// Outcomes: "-" for nothing to do, "!" and the reasons of a refusal, or the event's new lines.
        /// "?" marks edits that weren't run: C# gives a parameter that points past the end of the event to the first new line there.
        /// </summary>
        private string[] Edits(int index, Random random, Maker maker)
        {
            var ev = Made.Events[index];
            var made = new List<string>();
            for (var i = 0; i < Made.Edits; i++)
            {
                Select(index);
                var stays = random.Next(5) == 0;
                var count = ev.Instructions.Count;
                var (what, run, adds) = Edit(index, random, maker);
                if (what == null)
                    continue;
                if (adds && ev.Parameters.Any(p => p.InstructionIndex >= count && p.InstructionIndex < count + 1000))
                {
                    made.Add($"{what} => ?");
                    continue;
                }
                var before = (Lines: ev.Instructions, Data: ev.Instructions.Select(Text.Of).ToArray(), Params: ev.Parameters);
                var undo = View.ActionManager.UndoCount;
                Log.Lines.Clear();
                var answer = run();
                View.Structure.Flush();
                var isDone = View.ActionManager.UndoCount > undo;
                made.Add($"{(stays ? "+" : "")}{what} => {answer}{(isDone ? Text.Short(Outcome(ev, before)) : Refusal())}");
                if (isDone && !stays)
                    View.ActionManager.UndoAction();
            }
            return made.ToArray();
        }

        private (string What, Func<string> Run, bool Adds) Edit(int index, Random random, Maker maker)
        {
            var script = Script();
            var edit = View.Structure;
            var lines = maker.Selection(script.Lines.Count);
            View.Selection.SelectLines(lines);
            var text = string.Join(",", lines);
            // For new lines the top of the event too
            var last = lines.DefaultIfEmpty(-1).Max();
            if (random.Next(8) == 0)
            {
                last = -1;
            }
            void AfterLast() => View.Selection.SelectLines(last < 0 ? [] : [last]);
            string Do(Action run)
            {
                run();
                return "";
            }

            var rows = Rows();
            switch (script.Lines.Count == 0 ? random.Next(9, 12) : random.Next(17))
            {
                case 0 or 1:
                    return ($"D {text}", () => Do(edit.Delete), false);
                case 2:
                    return ($"C {text}", () => Do(edit.Duplicate), true);
                case 3 or 4:
                    return ($"U {text}", () => Do(() => edit.Step(false)), false);
                case 5 or 6:
                    return ($"N {text}", () => Do(() => edit.Step(true)), false);
                case 7 or 8 or 16:
                    var to = random.Next(rows.Count);
                    return ($"M {text} {to}", () => Do(() => edit.Move(lines[0], edit.TargetOf(rows[to]))), false);
                case 9:
                    var clip = maker.Clip();
                    return ($"L {last} {string.Join(" ", clip.Select(Text.Of))}", () => Do(() => { AfterLast(); edit.InsertLines(clip, "clip"); }), true);
                case 10:
                {
                    var other = random.Next(Made.Events.Count);
                    var some = maker.Selection(Made.Events[other].Instructions.Count);
                    if (some.Length == 0)
                        return (null, null, false);
                    return ($"P {last} {other}:{string.Join(",", some)}", () => Do(() =>
                    {
                        Select(other);
                        View.Selection.SelectLines(some);
                        edit.Copy();
                        Select(index);
                        AfterLast();
                        edit.Paste();
                    }), true);
                }
                case 11:
                    var def = maker.Def();
                    return ($"I {last} {def.Bank}.{def.ID}", () => Do(() => { AfterLast(); edit.Insert(def); }), true);
                case 12:
                {
                    var insert = maker.Def();
                    var row = random.Next(-1, rows.Count);
                    return ($"J {row} {insert.Bank}.{insert.ID}", () => Do(() => edit.Insert(insert, row < 0 ? edit.TopTarget() : edit.TargetOf(rows[row]))), true);
                }
                default:
                    var head = maker.Head();
                    return ($"W {text} {head.Bank}.{head.ID}", () =>
                    {
                        var can = edit.CanWrap ? "1" : "0";
                        edit.Wrap(head);
                        return can;
                    }, true);
            }
        }

        private static string Refusal()
        {
            var log = Log.Lines.FirstOrDefault(l => l.Contains(" was not done"));
            if (log == null)
                return "-";
            var overflow = Regex.Match(log, @"a skip on line (\d+) would need a count of (\d+)");
            if (overflow.Success)
                return $"!{overflow.Groups[1]}:{overflow.Groups[2]}";
            var problems = log[(log.IndexOf("would add: ") + 11)..^1].Split("; ");
            return "!" + string.Join("+", problems.Select(t => Enum.GetValues<EmevdProblemKind>().First(k => LOC.Get($"EMEVD_Problem_{k}") == t)));
        }

        private static string Outcome(EMEVD.Event ev, (List<EMEVD.Instruction> Lines, string[] Data, List<EMEVD.Parameter> Params) before)
        {
            var places = before.Lines.Select((line, i) => (line, i)).ToDictionary(x => x.line, x => x.i, ReferenceEqualityComparer.Instance as IEqualityComparer<EMEVD.Instruction>);
            var text = new List<string>();
            var run = new List<int>();
            var patches = new List<string>();
            void End()
            {
                if (run.Count > 0)
                    text.Add(Text.Runs(run));
                run.Clear();
            }
            foreach (var (line, at) in ev.Instructions.Select((line, at) => (line, at)))
            {
                var now = Text.Of(line);
                if (!places.TryGetValue(line, out var old))
                {
                    End();
                    text.Add($"+{now}");
                    continue;
                }
                run.Add(old);
                if (now != before.Data[old])
                    patches.Add($"~{at}={now}");
            }
            End();
            var parameters = string.Join(" ", ev.Parameters.Select(Text.Of));
            var same = parameters == string.Join(" ", before.Params.Select(Text.Of));
            return string.Join(" ", text.Concat(patches)) + "|" + (same ? "=" : parameters);
        }
    }

    // ---- Texts ----

    private static class Text
    {
        /// <summary>[ID];[rest];[name];[offset]|[lines]|[parameters]. What is as usual is left out.</summary>
        public static string Of(EMEVD.Event ev)
        {
            var head = $"{ev.ID};{(int)ev.RestBehavior};{ev.Name};{(ev.EmptyParametersOffset == -1 ? "" : ev.EmptyParametersOffset)}".TrimEnd(';');
            return $"{head}|{string.Join(" ", ev.Instructions.Select(Of))}|{string.Join(" ", ev.Parameters.Select(Of))}";
        }

        public static string Of(EMEVD.Instruction i) => Of(i.Bank, i.ID, i.ArgData, i.Layer);

        public static string Of(EmevdClipLine l) =>
            Of(l.Bank, l.ID, l.Args, l.Layer) + string.Concat(l.Params.Select(p => $"<{p.Target},{p.Source},{p.Size},{p.UnkID}"));

        private static string Of(int bank, int id, byte[] args, uint? layer) =>
            $"{bank}.{id}{(args.Length > 0 ? $":{Convert.ToHexString(args)}" : "")}{(layer == null ? "" : $"/{layer}")}";

        public static string Of(EMEVD.Parameter p) => $"{p.InstructionIndex},{p.TargetStartByte},{p.SourceStartByte},{p.ByteCount},{p.UnkID}";

        /// <summary>0-3 5 7-9</summary>
        public static string Runs(List<int> numbers)
        {
            var runs = new List<(int From, int To)>();
            foreach (var n in numbers)
            {
                if (runs.Count > 0 && runs[^1].To + 1 == n)
                    runs[^1] = (runs[^1].From, n);
                else
                    runs.Add((n, n));
            }
            return string.Join(" ", runs.Select(r => r.From == r.To ? $"{r.From}" : $"{r.From}-{r.To}"));
        }

        public static string Short(string text) => Plain || text.Length <= 72 ? text : $"#{Hash(text)}";

        public static string Hash(string text) => Encoding.UTF8.GetBytes(text).Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL).ToString("x16");
    }

    // ---- Made-up events ----

    /// <summary>Writes events the way that people do, in blocks, and then breaks some of them.</summary>
    private sealed class Maker
    {
        /// <summary>A place between lines, which a skip can go to.</summary>
        private sealed class Mark;

        private sealed record Skip(EMEVD.Instruction Line, Mark To);

        public readonly Random Random;
        private readonly EmevdCatalog Catalog;
        private readonly EmevdInstrDef[] All, Conditions, Commands, Skips, Gotos, Ends, Waits, Calls, Flags, Labels, Others;
        private readonly bool HasGotos;
        private long[] Ids = [1000];

        public Maker(EmevdCatalog catalog, Random random)
        {
            (Catalog, Random) = (catalog, random);
            All = catalog.Classes.Values.SelectMany(c => c.Instructions.Values).ToArray();
            EmevdFlowKind Kind(EmevdInstrDef d) => EmevdControlFlow.Find(catalog.Game, d.Bank, d.ID).Kind;
            var hasFlow = EmevdControlFlow.HasFlow(catalog.Game);
            EmevdInstrDef[] Of(params EmevdFlowKind[] kinds) => All.Where(d => kinds.Contains(Kind(d))).ToArray();
            (Skips, Gotos, Ends, Waits, Calls) = (Of(EmevdFlowKind.Skip), Of(EmevdFlowKind.Goto), Of(EmevdFlowKind.End, EmevdFlowKind.EndAlways), Of(EmevdFlowKind.Wait), Of(EmevdFlowKind.Call));
            Conditions = hasFlow ? All.Where(d => d.Bank < 1000).ToArray() : [];
            Labels = hasFlow ? All.Where(d => d.Bank == 1014).ToArray() : [];
            Commands = All.Where(d => (d.Bank >= 2000 || !hasFlow) && Kind(d) == EmevdFlowKind.None).ToArray();
            Others = hasFlow ? All.Where(d => d.Bank is >= 1000 and < 2000 && d.Bank != 1014 && Kind(d) == EmevdFlowKind.None).ToArray() : [];
            Flags = All.Where(d => d.Args.Any(a => a.Name == "Target Event Flag Type")).ToArray();
            HasGotos = Labels.Length > 0 && catalog.Find(1000, 101) != null;
        }

        private T Any<T>(IReadOnlyList<T> list) => list[Random.Next(list.Count)];

        private bool Chance(int one) => Random.Next(one) == 0;

        // ---- Files ----

        private static readonly string[] Names = ["m10_00_00_00", "m12_05_00_00", "m60_44_35_00", "m61_48_40_02", "m60_10_10_12", "m55_00_00_00", "common", "other"];

        public Made File(ProjectType type)
        {
            var (own, common) = (Random.Next(2, 6), Random.Next(1, 4));
            // Few IDs near each other, so that own flags meet, and now and then the same one twice
            Ids = Enumerable.Range(0, own + common).Select(i => Random.Next(6) switch { 0 => (long)Random.Next(290, 310), 1 => 1000, _ => 1000 + i * Random.Next(1, 3) }).ToArray();
            var events = Ids.Select((id, i) => i < own ? Event(id, Random.Next(1, 24)) : Chance(2) ? Small(id) : Event(id, Random.Next(1, 10))).ToList();
            return new Made(Any(Names), events, common, 9);
        }

        /// <summary>Events that chance doesn't make: long ones, and blocks as deep as the Rust goes.</summary>
        public IEnumerable<Made> Special(ProjectType type)
        {
            Ids = [1000];
            if (type is ProjectType.ER or ProjectType.DS1R or ProjectType.DS3)
            {
                // Skips that can't take many more lines
                var ev = new EMEVD.Event(1000);
                var command = Commands.First(c => c.Args.Count == 1);
                EMEVD.Instruction Line(int count) => new(1000, 3, new byte[] { (byte)count, 0, 0, 0 });
                ev.Instructions.Add(Line(254));
                ev.Instructions.Add(Line(251));
                for (var i = 0; i < 262; i++)
                    ev.Instructions.Add(i % 40 == 7 ? Line(3) : New(command));
                yield return new Made("m10_00_00_00", [ev, Small(1001)], 1, 24);
            }
            if (type == ProjectType.ER)
            {
                // The Rust nests 200 blocks at most, C# as many as there are
                var ev = new EMEVD.Event(1000);
                for (var i = 0; i < 200; i++)
                    ev.Instructions.Add(new EMEVD.Instruction(1000, 103, new byte[] { 0, 0, 0, 0 }));
                ev.Instructions.Add(new EMEVD.Instruction(1014, 0, Array.Empty<byte>()));
                yield return new Made("m10_00_00_00", [ev, Small(1001)], 1, 4);
            }
            yield return new Made("common", [new EMEVD.Event(1000), Small(1001)], 1, 5);
        }

        private EMEVD.Event Event(long id, int size)
        {
            var code = new List<object>();
            var end = new Mark();
            Block(code, 0, [end], [], size);
            code.Add(end);
            var lines = Flat(code);
            if (lines.Count > 40)
                lines.RemoveRange(40, lines.Count - 40);
            while (Chance(3) && lines.Count > 0)
                Break(lines);
            var ev = new EMEVD.Event(id, (EMEVD.Event.RestBehaviorType)Random.Next(3)) { Instructions = lines };
            AddParameters(ev);
            return ev;
        }

        /// <summary>One line, as those are that a call can be shown as.</summary>
        public EMEVD.Event Small(long id)
        {
            var ev = new EMEVD.Event(id, (EMEVD.Event.RestBehaviorType)Random.Next(3));
            ev.Instructions.Add(Chance(4) ? Call() : New(Any(Chance(2) && Flags.Length > 0 ? Flags : All)));
            if (Chance(5))
                ev.Instructions.Add(New(Any(All)));
            AddParameters(ev);
            return ev;
        }

        public void ChangeOne(EMEVD.Event ev)
        {
            var line = Any(ev.Instructions);
            var param = ev.Parameters.Count > 0 ? Any(ev.Parameters) : null;
            switch (Random.Next(16))
            {
                case 0: ev.RestBehavior = (EMEVD.Event.RestBehaviorType)Random.Next(3); break;
                case 1: ev.ID++; break;
                case 2: ev.Name = "Other"; break;
                case 3: ev.EmptyParametersOffset = 0; break;
                case 4: line.Layer = Chance(2) ? null : 1; break;
                case 5: line.Bank++; break;
                case 6: line.ID++; break;
                case 7: line.ArgData = [.. line.ArgData, 0]; break;
                case 8 when line.ArgData.Length > 0: line.ArgData[^1]++; break;
                case 9: ev.Instructions.Add(line); break;
                case 10 when param != null: param.InstructionIndex++; break;
                case 11 when param != null: param.TargetStartByte++; break;
                case 12 when param != null: param.SourceStartByte++; break;
                case 13 when param != null: param.ByteCount++; break;
                case 14 when param != null: param.UnkID++; break;
                case 15: ev.Parameters.Add(new EMEVD.Parameter(0, 0, 0, 4)); break;
            }
        }

        // ---- Lines ----

        /// <param name="ends">The ends of the blocks around it, the outermost first.</param>
        /// <param name="labels">The labels that end the blocks of gotos around it.</param>
        private void Block(List<object> code, int depth, List<Mark> ends, List<int> labels, int size)
        {
            var until = code.Count + size;
            while (code.Count < until)
            {
                var rest = until - code.Count;
                var isDeep = depth > 4;
                switch (Random.Next(26))
                {
                    case 0 or 1 or 2 when Conditions.Length > 0:
                        Evaluated(code, depth, ends, labels, rest);
                        break;
                    case 3 or 4 or 5 or 6 when Skips.Length > 0 && !isDeep:
                        SkipBlock(code, New(Any(Skips)), depth, ends, labels, rest);
                        break;
                    case 7 or 8 or 9 when HasGotos && !isDeep:
                        GotoBlock(code, New(Any(Gotos)), depth, ends, labels, rest);
                        break;
                    case 10 or 11 or 24 or 25 when HasGotos && !isDeep:
                        Switch(code, depth, ends, labels, rest);
                        break;
                    // Out of one of the blocks around it
                    case 12 or 13 when Skips.Length > 0:
                        code.Add(Chance(2) || labels.Count == 0 ? new Skip(New(Chance(3) ? Any(Skips) : Catalog.Find(1000, 3)), Any(ends)) : GotoLabel(Chance(2), Any(labels)));
                        break;
                    case 14 when Ends.Length > 0:
                        code.Add(New(Chance(2) ? Any(Ends) : Catalog.Find(1000, 4) ?? Any(Ends)));
                        break;
                    case 15 when Labels.Length > 0:
                        code.Add(New(Labels[Random.Next(Math.Min(4, Labels.Length))]));
                        break;
                    case 16 when HasGotos:
                        code.Add(GotoLabel(Chance(2), Random.Next(5)));
                        break;
                    // To anywhere, also past the end
                    case 17 when Skips.Length > 0:
                        code.Add(WithFirst(New(Any(Skips)), Chance(6) ? Random.Next(256) : Random.Next(9)));
                        break;
                    case 18 or 19:
                        code.Add(Call());
                        break;
                    case 20 when Others.Length > 0 || Waits.Length > 0:
                        code.Add(New(Any(Chance(2) || Others.Length == 0 ? Waits : Others)));
                        break;
                    case 21 when Flags.Length > 0:
                        code.Add(New(Any(Flags)));
                        break;
                    case 22 when Chance(2):
                        code.Add(Strange());
                        break;
                    default:
                        code.Add(New(Any(Commands)));
                        break;
                }
            }
        }

        /// <summary>Conditions, and the line that evaluates them or, now and then, another one.</summary>
        private void Evaluated(List<object> code, int depth, List<Mark> ends, List<int> labels, int size)
        {
            for (var i = Random.Next(1, 4); i > 0; i--)
                code.Add(New(Any(Conditions)));
            switch (Random.Next(6))
            {
                case 0: code.Add(New(Catalog.Find(1000, 0))); break;
                case 1: code.Add(New(Catalog.Find(1000, 2))); break;
                case 2 or 3: SkipBlock(code, New(Catalog.Find(1000, 1)), depth, ends, labels, size); break;
                case 4 when HasGotos: GotoBlock(code, New(Catalog.Find(1000, 101)), depth, ends, labels, size); break;
            }
        }

        private void SkipBlock(List<object> code, EMEVD.Instruction head, int depth, List<Mark> ends, List<int> labels, int size)
        {
            var (end, last) = (new Mark(), new Mark());
            var hasElse = Chance(2);
            code.Add(new Skip(head, end));
            Block(code, depth + 1, [.. ends, end], labels, Random.Next(size / 2 + 2));
            if (hasElse)
                code.Add(new Skip(New(Catalog.Find(1000, 3)), last));
            code.Add(end);
            if (hasElse)
                Block(code, depth + 1, [.. ends, last], labels, Random.Next(size / 2 + 2));
            code.Add(last);
        }

        private void GotoBlock(List<object> code, EMEVD.Instruction head, int depth, List<Mark> ends, List<int> labels, int size)
        {
            // The same few labels again and again
            var (label, last) = (Random.Next(5), Random.Next(5));
            var (end, over) = (new Mark(), new Mark());
            var hasElse = Chance(2);
            code.Add(WithFirst(head, label));
            Block(code, depth + 1, [.. ends, end], [.. labels, label], Random.Next(size / 2 + 2));
            if (hasElse)
                code.Add(GotoLabel(true, last));
            code.Add(end);
            code.Add(New(Labels[label]));
            if (!hasElse)
                return;
            Block(code, depth + 1, [.. ends, over], [.. labels, last], Random.Next(size / 2 + 2));
            code.Add(over);
            code.Add(New(Labels[last]));
        }

        private void Switch(List<object> code, int depth, List<Mark> ends, List<int> labels, int size)
        {
            var cases = Enumerable.Range(0, 6).OrderBy(_ => Random.Next()).Take(Random.Next(2, 5)).ToArray();
            var exit = Chance(4) ? cases[0] : 6;
            foreach (var label in cases.Concat(Chance(4) ? [cases[0]] : []))
            {
                var hasConditions = Chance(3);
                for (var i = hasConditions ? Random.Next(1, 3) : 0; i > 0; i--)
                    code.Add(New(Any(Conditions)));
                code.Add(WithFirst(New(hasConditions && !Chance(5) ? Catalog.Find(1000, 101) : Any(Gotos)), label));
            }
            var hasBreaks = !Chance(4);
            var over = new Mark();
            void Part(bool isLast)
            {
                var end = new Mark();
                Block(code, depth + 1, [.. ends, over, end], [.. labels, exit], Random.Next(size / 4 + 2));
                if (hasBreaks && !isLast)
                    code.Add(Chance(6) ? New(Catalog.Find(1000, 4)) : GotoLabel(true, exit));
                code.Add(end);
            }
            if (!Chance(3))
                Part(false);
            var order = Chance(2) ? cases : cases.OrderBy(_ => Random.Next()).ToArray();
            foreach (var label in order)
            {
                code.Add(New(Labels[label]));
                Part(label == order[^1]);
            }
            code.Add(over);
            if (!Chance(5))
                code.Add(New(Labels[exit]));
        }

        private EMEVD.Instruction GotoLabel(bool always, int label) => WithFirst(New(always ? Catalog.Find(1000, 103) : Any(Gotos)), label);

        private static EMEVD.Instruction WithFirst(EMEVD.Instruction line, int value)
        {
            line.ArgData[0] = (byte)value;
            return line;
        }

        private static List<EMEVD.Instruction> Flat(List<object> code)
        {
            var (lines, marks) = (new List<EMEVD.Instruction>(), new Dictionary<Mark, int>());
            foreach (var one in code)
            {
                if (one is Mark mark)
                    marks[mark] = lines.Count;
                else
                    lines.Add(one is Skip skip ? skip.Line : (EMEVD.Instruction)one);
            }
            foreach (var skip in code.OfType<Skip>())
                WithFirst(skip.Line, Math.Clamp(marks[skip.To] - lines.IndexOf(skip.Line) - 1, 0, 255));
            return lines;
        }

        private void Break(List<EMEVD.Instruction> lines)
        {
            var at = Random.Next(lines.Count);
            switch (Random.Next(6))
            {
                case 0: lines.RemoveAt(at); break;
                case 1: lines.Insert(at, New(Any(All))); break;
                case 2: (lines[at], lines[0]) = (lines[0], lines[at]); break;
                case 3 when lines[at].ArgData.Length > 0: lines[at].ArgData[0] += (byte)(Chance(2) ? 1 : 255); break;
                case 4: lines[at] = Strange(); break;
                default: lines[at].Layer = Chance(2) ? 0u : 5u; break;
            }
        }

        /// <summary>An instruction without a layout, or one whose bytes don't fit it.</summary>
        private EMEVD.Instruction Strange()
        {
            if (Chance(3))
                return new EMEVD.Instruction(Any(new[] { 7777, -5, 1000, 1014, 2000 }), Chance(3) ? -Random.Next(1, 120) : Random.Next(9999), Bytes(4 * Random.Next(3)));
            var line = New(Any(Chance(2) && Skips.Length > 0 ? Skips : All));
            line.ArgData = Chance(2) ? [.. line.ArgData, .. Bytes(Random.Next(1, 9))] : line.ArgData[..Random.Next(line.ArgData.Length + 1)];
            return line;
        }

        private byte[] Bytes(int count)
        {
            var bytes = new byte[count];
            Random.NextBytes(bytes);
            return bytes;
        }

        private EMEVD.Instruction Call()
        {
            var line = New(Any(Calls));
            var offset = EmevdControlFlow.Find(Catalog.Game, line.Bank, line.ID).ArgOffset;
            if (line.ArgData.Length >= offset + 4 && !Chance(12))
                BitConverter.GetBytes((uint)Any(Ids)).CopyTo(line.ArgData, offset);
            if (offset == 4 && Chance(2))
                BitConverter.GetBytes(Random.Next(-1, 3)).CopyTo(line.ArgData, 0);
            return line;
        }

        /// <summary>An instruction with values that its arguments could have.</summary>
        private EMEVD.Instruction New(EmevdInstrDef def)
        {
            var args = def.Args.ToList();
            if (def.RepeatLastArg)
                args.AddRange(Enumerable.Repeat(def.Args[^1], Random.Next(5)));
            else if (Chance(3))
                args = args.TakeWhile(a => !a.Optional).ToList();
            var (offsets, size) = EmevdDecoded.Offsets(args.Select(a => a.Type).ToList());
            var data = new byte[size];
            foreach (var (arg, offset) in args.Zip(offsets))
                Value(arg).CopyTo(data, offset);
            return new EMEVD.Instruction(def.Bank, def.ID, data);
        }

        private byte[] Value(EmevdArgDef arg)
        {
            if (arg.Type == EmevdArgType.F32)
                return EmevdDecoded.EncodeFloat(Any(new[] { 0, 1, -1, 0.5f, 100, 5000, 16777216, float.NaN }));
            var (min, max) = EmevdDecoded.Range(arg.Type);
            long value = arg.Name == "Target Event Flag Type" ? Random.Next(4) : arg.Role switch
            {
                EmevdArgRole.EventFlag => Any(new long[] { 0, -1, 3, 4, 299, 1000, 1001, 6001, 10002500, 10002501 }),
                EmevdArgRole.Param => Any(new long[] { 0, -1, 10, 5000 }),
                _ => EmevdDecoded.SizeOf(arg.Type) == 1 ? Random.Next(-1, 5) : Any(new[] { 0, 1, -1, 5, 1000, 5000, 100000, Random.NextInt64(min, max + 1) }),
            };
            if (value < min || value > max)
                value = value == -1 ? max : 0;
            EmevdDecoded.EncodeInt(arg.Type, value, out var bytes);
            return bytes;
        }

        private void AddParameters(EMEVD.Event ev)
        {
            if (Chance(3) || ev.Instructions.Count == 0)
                return;
            for (var i = Random.Next(1, 7); i > 0; i--)
            {
                var index = Random.Next(ev.Instructions.Count);
                var line = ev.Instructions[index];
                var decoded = EmevdDecoded.Decode(Catalog.Find(line.Bank, line.ID), line);
                var (target, size) = (Random.Next(12), Any(new[] { 1, 2, 4 }));
                if (decoded.Args.Count > 0 && !Chance(12))
                {
                    var arg = Any(decoded.Args);
                    (target, size) = (arg.Offset, Chance(10) ? size : arg.Size);
                }
                var source = Random.Next(5) * 4 + (Chance(8) ? Random.Next(4) : 0);
                // The file can say anything. What C# cuts to 32 bits is left out: see the Rust test
                var parameter = Random.Next(40) switch
                {
                    0 => new EMEVD.Parameter(ev.Instructions.Count + Random.Next(3), target, source, size),
                    1 => new EMEVD.Parameter(Any(new long[] { -1, -7, int.MinValue, int.MaxValue, long.MaxValue }), target, source, size),
                    2 => new EMEVD.Parameter(index, Any(new long[] { -1, -4, 1000, int.MaxValue }), source, size),
                    3 => new EMEVD.Parameter(index, target, Any(new long[] { -4, -3, 1 << 20, long.MaxValue / 2 }), size),
                    4 => new EMEVD.Parameter(index, target, source, Any(new[] { 0, -1, 3, 8, 1000, int.MaxValue })),
                    _ => new EMEVD.Parameter(index, target, source, size)
                };
                parameter.UnkID = Chance(2) ? 0 : i;
                ev.Parameters.Add(parameter);
                if (Chance(12))
                    ev.Parameters.Add(new EMEVD.Parameter(index, target, source + 4, size));
            }
        }

        // ---- What is asked and edited ----

        public int[] Selection(int count)
        {
            if (count == 0)
                return [];
            var first = Random.Next(count);
            return Random.Next(5) switch
            {
                0 => Enumerable.Range(0, Random.Next(2, 5)).Select(_ => Random.Next(count)).Distinct().Order().ToArray(),
                1 or 2 => Enumerable.Range(first, Math.Min(count - first, Random.Next(2, 7))).ToArray(),
                _ => [first]
            };
        }

        public long ValueIn(EMEVD.Event ev)
        {
            var args = ev.Instructions.SelectMany(l => EmevdDecoded.Decode(Catalog.Find(l.Bank, l.ID), l).Args).ToArray();
            if (args.Length == 0 || Chance(8))
                return Any(new[] { 0, -1, 5000, 16777217, 9007199791611905, long.MinValue / 2 });
            var arg = Any(args);
            return arg.IsFloat && float.IsFinite(arg.Float) ? (long)arg.Float : Chance(3) ? EmevdRoleLinks.ValueOf(arg) : arg.Int;
        }

        /// <summary>The key of an instruction in the event, or a part of its name, in another case.</summary>
        public string Filter(EMEVD.Event ev)
        {
            var line = EmevdScript.Build(Catalog, new EMEVD.Event { Instructions = [Any(ev.Instructions)] }).Lines[0];
            var from = Random.Next(line.Name.Length);
            var part = line.Name[from..Random.Next(from, line.Name.Length + 1)];
            return Random.Next(9) switch
            {
                0 or 1 => null,
                2 => Any(new[] { "", "  ", "ß", "ſ", "ı", "K", "ﬁ", "|"[..0] }),
                3 or 4 => $" {line.Key} ",
                5 => part.ToLowerInvariant(),
                6 => part.ToUpperInvariant(),
                _ => part
            };
        }

        public EmevdInstrDef Def() => Any(Random.Next(3) switch { 0 when Skips.Length > 0 => Skips, 1 when Labels.Length > 0 => Chance(2) ? Labels : Gotos, _ => All });

        /// <summary>The head of a new block, or an instruction that can't be one.</summary>
        public EmevdInstrDef Head() => Chance(8) || Skips.Length == 0 ? Any(All) : HasGotos && Chance(2) ? Any(Gotos) : Any(Skips);

        public List<EmevdClipLine> Clip() => Enumerable.Range(0, Random.Next(1, 4)).Select(_ =>
        {
            var line = Chance(10) ? Strange() : New(Def());
            var clip = new EmevdClipLine { Bank = line.Bank, ID = line.ID, Args = line.ArgData, Layer = Chance(6) ? 3 : null };
            while (Chance(3))
                clip.Params.Add((Random.Next(3) * 4, Random.Next(3) * 4, Any(new[] { 1, 4 }), Random.Next(3)));
            return clip;
        }).ToList();
    }

    private sealed class CaptureLog : ILoggerProvider, ILogger
    {
        public readonly List<string> Lines = [];
        public ILogger CreateLogger(string name) => this;
        public IDisposable BeginScope<T>(T state) => null;
        public bool IsEnabled(LogLevel level) => true;
        public void Log<T>(LogLevel level, EventId id, T state, Exception error, Func<T, Exception, string> format) => Lines.Add(format(state, error));
        public void Dispose() { }
    }
}
