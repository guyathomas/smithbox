using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.TimeActEditor;
using StudioCore.Interface;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;

namespace Smithbox.Parity.ScriptTaeEditFixtures;

/// <summary>
/// Searches, mass edits, links and reverts in the small projects that ScriptTaeData made, one after another: what C# finds
/// and plans, and the time acts after each edit. The queries and edits are written as the Rust commands take them.
/// </summary>
public sealed class ScriptTaeEdit : IFixtureGenerator
{
    public string Crate => "ed-tae";

    private static readonly ProjectType[] Games = [ProjectType.DES, ProjectType.DS1, ProjectType.BB, ProjectType.SDT, ProjectType.ER, ProjectType.AC6];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ScriptTaeEdit).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        LOC.Setup();
        LOC.Load();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(b => b.AddProvider(new ErrorLog()));

        foreach (var game in Games)
        {
            var name = game.ToString().ToLowerInvariant();
            var temp = Directory.CreateTempSubdirectory("ScriptTaeEdit").FullName;
            try
            {
                using var project = JsonDocument.Parse(File.ReadAllText(Path.Join(fixtures.Directory, "tae_data", $"{name}.json")));
                foreach (var file in project.RootElement.GetProperty("Files").EnumerateObject())
                {
                    var path = Path.Join(temp, file.Name);
                    Directory.CreateDirectory(Path.GetDirectoryName(path));
                    File.WriteAllBytes(path, Convert.FromBase64String(file.Value.GetString()));
                }
                fixtures.Json($"tae_edit/{name}.json", new Session(game, temp).Run());
            }
            finally
            {
                Directory.Delete(temp, true);
            }
        }
        fixtures.Json("tae_edit/values.json", Values());
    }

    // ---- What needs no project ----

    private static object Values()
    {
        string[] texts = ["", " ", "1", "1.0", " 1 ", "10", "-1", "0.1", "1e1", "abc", "True", "weapon", "NaN", "Infinity", "inf"];
        (string Value, string Name)[] values = [("1", null), ("10", "Weapon"), ("0.1", null), ("-1", "One"), ("True", null), ("NaN", null), ("abc", null), ("", null)];
        var random = new Random(3);
        var compared = from comparison in Enum.GetValues<TimeActMassEditComparison>()
                       from text in texts
                       let text2 = texts[random.Next(texts.Length)]
                       select $"{comparison}|{text}|{text2}|" + string.Concat(values.Select(v =>
                           TimeActMassEditFilter.Compare(new TimeActMassEditCondition("", false, comparison, text, text2), v.Value, v.Name) ? 1 : 0));
        float[] times = [0, 1.5f, 0.1f, 0.05f, 1 / 3f, 0.0333333f, 100, 12345.678f, -0.25f, 0.00251f, 1e20f, 0.41666666f];
        return new
        {
            Values = values.Select(v => new[] { v.Value, v.Name }).ToArray(),
            Compared = compared.ToArray(),
            Times = times.Select(t => $"{t}|{TimeActMassEditPlanner.FormatTime(t)}|{t:0.###}").ToArray()
        };
    }

    // ---- One project ----

    private sealed class Session
    {
        private readonly ProjectType Game;
        private readonly Random Random;
        private readonly ProjectEntry Project;
        private readonly TimeActData Data;
        private readonly TimeActEditorView View;
        private readonly TimeActCommandQueue Links;
        private readonly TimeActQueryRunner Runner;
        private readonly TimeActMassEditPlanner Planner;
        private readonly TAE.Template.BankTemplate Template;
        private readonly TAE.Template.EventTemplate[] Layouts;
        private readonly List<object> Steps = [];
        private Dictionary<string, string> Hashes;

        public Session(ProjectType game, string temp)
        {
            Game = game;
            Random = new Random((int)game + 100);
            Project = Open(game, temp);
            Data = Project.Handler.TimeActData;
            Planner = new TimeActMassEditPlanner(Project);
            // The windows only draw, and what the actions ask of them is nothing without a selection
            View = (TimeActEditorView)RuntimeHelpers.GetUninitializedObject(typeof(TimeActEditorView));
            View.Project = Project;
            View.ViewportActionManager = new();
            View.Selection = new();
            View.SelectionWindow = (TimeActSelectionWindow)RuntimeHelpers.GetUninitializedObject(typeof(TimeActSelectionWindow));
            View.AnimationSelectionWindow = new TimeActAnimationSelectionWindow(View, Project);
            View.Playback = new TimeActPlayback(View, Project);
            Runner = new TimeActQueryRunner(View, Project);
            var handler = (TimeActEditorViewHandler)RuntimeHelpers.GetUninitializedObject(typeof(TimeActEditorViewHandler));
            handler.ActiveView = View;
            var screen = (TimeActEditorScreen)RuntimeHelpers.GetUninitializedObject(typeof(TimeActEditorScreen));
            screen.ViewHandler = handler;
            Links = new TimeActCommandQueue(screen, Project);
            Template = Data.GetTemplate(Source("c0000"));
            // Those that ScriptTaeData uses
            Layouts = Template.Values.Where(t => t.ID < 900 && t.GetAllParametersByteCount() > 0).OrderBy(t => t.ID).Take(4)
                .Concat(Template.Values.Where(t => t.ID == 129 && t.GetAllParametersByteCount() > 0)).ToArray();
            Hashes = GetHashes();
        }

        public object Run()
        {
            var start = Hashes;
            Searches();
            for (var i = 0; i < 60; i++)
                Edit();
            Searches();
            Filters();
            for (var i = 0; i < 12; i++)
                Create();
            for (var i = 0; i < 8; i++)
                Copy();
            for (var i = 0; i < 6; i++)
                Delete();
            FollowLinks();
            Reverts();
            var fields = Template.Values.OrderBy(t => t.ID).Select(t => $"{t.ID}|{Hash(Encoding.UTF8.GetBytes(DescribeFields(t)))}");
            return new { Start = start, Steps, Fields = fields.ToArray() };
        }

        private TimeActContainerWrapper Source(string name) => Data.PrimaryBank.GetModelSources().First(s => s.Name == name);

        private T Pick<T>(params T[] of) => of[Random.Next(of.Length)];

        private bool Chance(int percent) => Random.Next(100) < percent;

        // ---- Finding ----

        private readonly record struct Scope(TimeActMassEditScope Kind, TimeActContainerWrapper Source, TimeActEntry Entry, TAE.Animation Animation, List<TAE.Event> Events)
        {
            public bool ShowsSource => Kind is TimeActMassEditScope.AllSources;
            public bool ShowsTimeAct => Kind is TimeActMassEditScope.CurrentSource or TimeActMassEditScope.AllSources;
        }

        private Scope PickScope()
        {
            var kind = Pick(TimeActMassEditScope.AllSources, TimeActMassEditScope.CurrentSource, TimeActMassEditScope.CurrentSource, TimeActMassEditScope.CurrentTimeAct,
                TimeActMassEditScope.CurrentAnimation, TimeActMassEditScope.SelectedEvents);
            var source = Source(Pick("c0000", "c3000", "c3001"));
            var entry = Pick(source.TimeActs.Where(t => t.TimeAct?.Animations.Any(a => a.Events.Count > 1) == true).ToArray());
            var animation = Pick(entry.TimeAct.Animations.Where(a => a.Events.Count > 1).ToArray());
            return new Scope(kind, source, entry, animation, [animation.Events[^1], animation.Events[0]]);
        }

        private object Describe(Scope scope) => new
        {
            Kind = scope.Kind.ToString(),
            Source = scope.Source.Name,
            Entry = scope.Source.TimeActs.IndexOf(scope.Entry),
            Animation = scope.Entry.TimeAct.Animations.IndexOf(scope.Animation),
            Events = scope.Events.Select(e => scope.Animation.Events.IndexOf(e)).ToArray()
        };

        private List<TimeActQueryMatch> Find(ITimeActQueryFilter filter, Scope scope, int most)
        {
            var isGlobal = scope.Kind is TimeActMassEditScope.AllSources;
            var run = Runner.Start(filter, SourcesOf(scope), !isGlobal, most);
            while (!run.Done)
                Thread.Sleep(1);
            return [.. run.Found];
        }

        private List<TimeActQuerySource> SourcesOf(Scope scope) => scope.Kind is TimeActMassEditScope.AllSources
            ? Runner.GetGlobalSources()
            : [Runner.GetLocalSource(scope.Source, scope.Kind is TimeActMassEditScope.CurrentSource ? scope.Source.TimeActs.ToList() : [scope.Entry])];

        private static string Prefix(Scope scope, TimeActQueryMatch match, string label)
        {
            if (scope.ShowsTimeAct)
                label = $"{match.EntryName}  {label}";
            return scope.ShowsSource ? $"{match.Source.Name}  {label}" : label;
        }

        private string Name(Scope scope, TimeActQueryMatch match, bool withEvent = true)
        {
            var name = match.Source.GetAnimationName(match.Entry, match.Animation);
            return Prefix(scope, match, withEvent && match.Event != null
                ? $"{name}  {TimeActQueryMatcher.GetEventName(match.Event, Data.GetTemplate(match.Source))}" : name);
        }

        private string PickAnimation() => Pick("", "", "", "3000", "a000_003000", "A000", "_003", "hkt", "1", "walk");

        private string PickEvent() => Chance(50) ? "" : Pick(Layouts.Select(l => l.Name[..(l.Name.Length / 2)].ToLowerInvariant()).Concat(["[1", Layouts[0].Name, $"{Layouts[1].ID}"]).ToArray());

        /// <summary>The texts of bytes and gradients differ on purpose, so they aren't asked for.</summary>
        private TAE.Template.ParameterTemplate PickParameter(TAE.Template.EventTemplate layout, bool withAll = false)
        {
            var parameters = layout.Values.Where(p => p.ValueToAssert == null && (withAll || p.Type is not (TAE.Template.ParamType.aob or TAE.Template.ParamType.f32grad))).ToArray();
            return parameters.Length == 0 ? null : Pick(parameters);
        }

        private string PickNumber() => Pick("0", "0", "1", "1", "2", "3", "-1", "0.5", "1.5", "7", "100", "255", "1e3", " 4 ");

        private void Searches()
        {
            for (var i = 0; i < 25; i++)
            {
                var scope = PickScope();
                if (scope.Kind is TimeActMassEditScope.SelectedEvents or TimeActMassEditScope.CurrentAnimation)
                    scope = scope with { Kind = TimeActMassEditScope.CurrentTimeAct };
                var parameter = PickParameter(Pick(Layouts));
                var field = Chance(50) ? "" : Pick(parameter?.Name ?? "Time", "time", "ID", "a", "AnimFileName");
                var (animation, evt, value, exact) = (PickAnimation(), PickEvent(), Chance(50) ? "" : PickNumber(), Chance(30));
                // The search tool trims what is typed
                var query = new TimeActQuery(animation, evt, field, value.Trim(), exact);
                if (!query.HasAny)
                    continue;
                var found = Find(query, scope, 10000);
                Steps.Add(new
                {
                    Do = "search",
                    Scope = Describe(scope),
                    Query = new { animation, @event = evt, field, value, exact },
                    Labels = Shorten(found.Select(m => Prefix(scope, m, m.Label)))
                });
            }
        }

        /// <summary>All of a few, or else how many there are, some of them, and a hash of all.</summary>
        private static string[] Shorten(IEnumerable<string> texts)
        {
            var all = texts.ToArray();
            return all.Length <= 8 ? all : [$"{all.Length} {Hash(Encoding.UTF8.GetBytes(string.Join("\n", all)))}", .. all.Take(3)];
        }

        // ---- Mass edits ----

        private object Found;
        private Scope FoundIn;

        private List<TimeActQueryMatch> FindForEdit(TimeActMassEditTarget target, TAE.Template.EventTemplate type)
        {
            var scope = PickScope();
            if (target is TimeActMassEditTarget.Animations && scope.Kind is TimeActMassEditScope.SelectedEvents)
                scope = scope with { Kind = TimeActMassEditScope.CurrentAnimation };
            var (animation, evt, exact) = (PickAnimation(), PickEvent(), Chance(20));
            var conditions = Enumerable.Range(0, Pick(0, 0, 0, 1, 1, 2)).Select(_ =>
            {
                var isPicked = Chance(50);
                var name = PickParameter(type ?? Pick(Layouts))?.Name ?? "StartTime";
                var field = target is TimeActMassEditTarget.Animations ? Pick("ID", "AnimFileName", "ImportFromAnimID", "") : isPicked ? Pick(name, name, "StartTime", "EndTime") : Pick(name, "time", "");
                return new TimeActMassEditCondition(field, isPicked, Pick(Enum.GetValues<TimeActMassEditComparison>()), PickNumber(), Chance(50) ? "" : PickNumber());
            }).ToList();
            FoundIn = scope;
            Found = new
            {
                target = target.ToString(),
                animation,
                eventType = type?.ID,
                @event = evt,
                conditions = conditions.Select(c => new { field = c.Field, isPicked = c.PickedField, comparison = c.Comparison.ToString(), value = c.Value, value2 = c.Value2 }).ToArray(),
                exact
            };
            return Find(new TimeActMassEditFilter
            {
                Target = target,
                Animation = animation.Trim(),
                EventType = (int?)type?.ID,
                EventText = evt.Trim(),
                Conditions = conditions,
                Exact = exact,
                Templates = SourcesOf(scope).GroupBy(s => s.Source).ToDictionary(s => s.Key, s => s.First().Template),
                LimitAnimations = scope.Kind is TimeActMassEditScope.SelectedEvents or TimeActMassEditScope.CurrentAnimation ? new HashSet<TAE.Animation> { scope.Animation } : null,
                LimitEvents = scope.Kind is TimeActMassEditScope.SelectedEvents ? scope.Events.ToHashSet() : null
            }, scope, 0);
        }

        private TimeActMassEditStep PickStep(TimeActMassEditTarget target, TAE.Template.EventTemplate type)
        {
            if (target is TimeActMassEditTarget.Animations)
            {
                // The oldest format doesn't store this one, and only C# offers it there
                var field = Pick(TimeActAnimationFields.All.Where(f => Game is not ProjectType.DES || f.Name != "AllowDelayLoad").ToArray());
                return new(field.Name, Pick(TimeActMassEditFields.GetOperators(field.Kind).Where(o => o is not TimeActMassEditOperator.ResetToDefault).ToArray()),
                    field.Kind is TimeActMassEditFieldKind.Bool ? Pick("True", "false", "x") : Pick("5", "-3", "1.4", "a.hkt", "3e9"), false);
            }
            if (Chance(35))
            {
                var field = Pick("StartTime", "EndTime", "Times");
                return new(field, Pick(TimeActMassEditFields.GetOperators(TimeActMassEditFields.GetKind(field, null, null)).ToArray()), Pick("0", "1", "2", "0.5", "15", "-1", "x"), Chance(50));
            }
            var parameter = PickParameter(type ?? Pick(Layouts), true);
            if (parameter == null)
                return new("", TimeActMassEditOperator.Set, "", false);
            var kind = TimeActMassEditFields.GetKind(parameter.Name, parameter, type == null ? null : Data.GetFieldMeta(type, parameter.Name));
            // Another number of bytes can't be written, which only the plan of the Rust sees
            var value = parameter.Type is TAE.Template.ParamType.aob ? string.Join(" ", Enumerable.Range(0, parameter.AobLength).Select(_ => Random.Next(256).ToString("X2")))
                : parameter.EnumEntries != null && Chance(70) ? Pick(parameter.EnumEntries.Keys.ToArray())
                : Pick(PickNumber(), PickNumber(), "300", "-129", "1e10", "abc", "", "0x10", "True", "2.5");
            return new(Chance(5) ? "Nothing" : parameter.Name, Pick(TimeActMassEditFields.GetOperators(kind).ToArray()), value, false);
        }

        private List<TimeActMassEditStep> PickSteps(TimeActMassEditTarget target, TAE.Template.EventTemplate type) =>
            Enumerable.Range(0, Pick(1, 1, 1, 2, 3)).Select(_ => PickStep(target, type)).ToList();

        private static object[] Describe(IEnumerable<TimeActMassEditStep> steps) =>
            steps.Select(s => (object)new { field = s.Field, @operator = s.Operator.ToString(), value = s.Value, inFrames = s.Frames }).ToArray();

        /// <summary>With the places of their matches.</summary>
        private static string[] Shorten(List<TimeActQueryMatch> matches, IEnumerable<(TimeActQueryMatch Match, string Text)> rows)
        {
            var places = matches.Select((m, i) => (m, i)).ToDictionary(m => m.m, m => m.i, ReferenceEqualityComparer.Instance as IEqualityComparer<TimeActQueryMatch>);
            // Types are named as the templates do
            return Shorten(rows.Select(r => $"{places[r.Match]}|{r.Text.Replace("Int32", "s32")}"));
        }

        private void Edit()
        {
            var target = Chance(80) ? TimeActMassEditTarget.Events : TimeActMassEditTarget.Animations;
            var type = Chance(70) ? Pick(Layouts) : null;
            var matches = FindForEdit(target, type);
            var steps = PickSteps(target, type);
            var plan = Planner.Plan(matches, steps, Data.GetTemplate, []);
            var result = plan.TargetCount > 0 ? TimeActMassEditApplier.Apply(View, plan, Data.GetTemplate) : null;
            Add(matches, new { kind = "edit", steps = Describe(steps) }, plan.Changes.Select(c => (c.Match, $"{Name(FoundIn, c.Match)}  {c.Field}: {c.OldText} -> {c.NewText}")),
                plan.Skips, plan.Unchanged, plan.AnimationCount, result?.Applied, result?.Stale);
        }

        private void Add(List<TimeActQueryMatch> matches, object edit, IEnumerable<(TimeActQueryMatch, string)> rows, List<TimeActPlannedSkip> skips,
            int unchanged, int animations, int? applied, int? stale)
        {
            var (planned, skipped) = (Shorten(matches, rows), Shorten(matches, skips.Select(s => (s.Match, s.Reason))));
            var changes = Changes();
            // Half of them are taken back, which is also what the undo is tested with
            var isUndone = applied > 0 && Chance(30);
            if (isUndone)
            {
                View.ViewportActionManager.UndoAction();
                Hashes = GetHashes();
            }
            Steps.Add(new
            {
                Do = "massEdit",
                Scope = DescribedScope,
                Filter = Found,
                Labels = FoundLabels ?? Shorten(matches.Select(m => Prefix(FoundIn, m, m.Label))),
                Edit = edit,
                Rows = planned,
                Skips = skipped,
                Unchanged = unchanged,
                Animations = animations,
                Applied = applied ?? 0,
                Stale = stale ?? 0,
                Changes = changes,
                IsUndone = isUndone
            });
        }

        private object DescribedScope => Described ?? Describe(FoundIn);
        private object Described;
        private string[] FoundLabels;

        /// <summary>The places of the selection are those before the edit.</summary>
        private List<TimeActQueryMatch> Note(List<TimeActQueryMatch> matches)
        {
            Described = Describe(FoundIn);
            FoundLabels = Shorten(matches.Select(m => Prefix(FoundIn, m, m.Label)));
            return matches;
        }

        private void Create()
        {
            var isAlongside = Chance(50);
            var matches = Note(FindForEdit(isAlongside || Chance(50) ? TimeActMassEditTarget.Events : TimeActMassEditTarget.Animations, null));
            var layout = Pick(Layouts);
            var placement = isAlongside ? TimeActMassEditPlacement.AlongsideEachEvent : TimeActMassEditPlacement.InEachAnimation;
            var (start, end, skipsExisting) = (Pick(0f, 0.5f, 1f), Pick(0f, 1f, 2f), Chance(50));
            var steps = Chance(50) ? PickSteps(TimeActMassEditTarget.Events, layout).Where(s => !TimeActMassEditFields.IsTimeField(s.Field)).ToList() : [];
            var plan = Planner.PlanCreate(matches, new TimeActCreateSettings(layout, placement, start, end, skipsExisting), steps, Data.GetTemplate);
            // TimeActMassEditTool.ApplyCreate
            var groups = plan.Creates.GroupBy(c => (c.Match.Entry, c.Match.Animation));
            var action = new TimeActMassAddEventsAction(View.Selection, groups.Select(g => (g.Key.Entry, g.Key.Animation, g.Select(c => c.Event).ToList())), Data.GetGroupMap());
            if (action.EventCount > 0)
                View.ViewportActionManager.ExecuteAction(action);
            Add(matches, new { kind = "create", eventType = layout.ID, placement = placement.ToString(), start = $"{start}", end = $"{end}", skipExisting = skipsExisting, steps = Describe(steps) },
                plan.Creates.Select(c => (c.Match, $"{Name(FoundIn, c.Match, isAlongside)}  + [{layout.ID}] {layout.Name}  "
                    + $"{TimeActMassEditPlanner.FormatTime(c.Event.StartTime)} -> {TimeActMassEditPlanner.FormatTime(c.Event.EndTime)}")),
                plan.Skips, 0, plan.AnimationCount, action.EventCount, 0);
            (Described, FoundLabels) = (null, null);
        }

        private void Copy()
        {
            var matches = Note(FindForEdit(TimeActMassEditTarget.Animations, null));
            var (offset, takesNextFree) = (Pick(1L, 5, 100, -3001, 1000), Chance(50));
            var plan = Planner.PlanDuplicates(matches, offset, takesNextFree);
            var groups = plan.Duplicates.GroupBy(d => d.Match.Entry);
            var rows = plan.Duplicates.Select(d => (d.Match, Prefix(FoundIn, d.Match, $"{d.Match.Source.GetAnimationName(d.Match.Entry, d.Match.Animation)} -> "
                + d.Match.Source.FormatAnimationName(d.Match.Entry.GetFullAnimationID(d.NewID, d.Match.Source.AnimationCategorySize))))).ToList();
            // TimeActMassEditTool.ApplyDuplicates
            var action = new TimeActMassAddAnimationsAction(View, groups.Select(g => (g.Key, g.Select(d => g.Key.CloneAnimation(d.Match.Animation, d.NewID, d.FileName)).ToList())));
            if (action.AnimationCount > 0)
                View.ViewportActionManager.ExecuteAction(action);
            Add(matches, new { kind = "copy", offset = $"{offset}", takeNextFree = takesNextFree }, rows, plan.Skips, 0, plan.Duplicates.Count, action.AnimationCount, 0);
            (Described, FoundLabels) = (null, null);
        }

        private void Delete()
        {
            var isAboutEvents = Chance(50);
            var matches = Note(FindForEdit(isAboutEvents ? TimeActMassEditTarget.Events : TimeActMassEditTarget.Animations, Pick(Layouts)));
            // Not all of them, so that something is left
            if (matches.Count == 0 || matches.Count > 40)
            {
                (Described, FoundLabels) = (null, null);
                return;
            }
            if (isAboutEvents)
                View.ViewportActionManager.ExecuteAction(new TimeActMassDeleteEventsAction(View.Selection,
                    matches.GroupBy(m => (m.Entry, m.Animation)).Select(g => (g.Key.Entry, g.Key.Animation, g.Select(m => m.Event)))));
            else
                View.ViewportActionManager.ExecuteAction(new TimeActMassDeleteAnimationsAction(View, matches.GroupBy(m => m.Entry).Select(g => (g.Key, g.Select(m => m.Animation)))));
            Add(matches, null, [], [], 0, 0, matches.Count, 0);
            (Described, FoundLabels) = (null, null);
        }

        // ---- The rest ----

        private void Filters()
        {
            var filter = new TimeActEventFilter(Project);
            var source = Source("c0000");
            var events = source.TimeActs.Where(t => t.TimeAct != null).SelectMany(t => t.TimeAct.Animations).SelectMany(a => a.Events).ToArray();
            var names = Layouts.Select(l => PickParameter(l)?.Name).Where(n => n != null).ToArray();
            string[] texts = ["", " ", "0", "1", "1.0", "-1", "true", "[1", $"[{Layouts[1].ID}]", $"{Layouts[1].ID}", Layouts[2].Name, "=", "=1", "x=",
                .. names.SelectMany(n => new[] { $"{n} 1", $"{n}=0", $"{n.ToUpperInvariant()} = 1.0", $"{n}  0", n })];
            Steps.Add(new
            {
                Do = "filter",
                Texts = texts.Select(text =>
                {
                    filter.SetText(text);
                    return $"{text}|" + Hash(events.Select(e => (byte)(filter.IsMatch(e, TimeActQueryMatcher.GetEventName(e, Template)) ? 1 : 0))) + $"|{events.Count(e => filter.IsMatch(e, TimeActQueryMatcher.GetEventName(e, Template)))}";
                }).ToArray()
            });
        }

        private void FollowLinks()
        {
            var layout = Layouts.First(l => l.Values.First().Type is not (TAE.Template.ParamType.aob or TAE.Template.ParamType.f32grad));
            var early = Game is ProjectType.DES or ProjectType.DS1 ? 10000L : 1000000L;
            string[] links =
            [
                "retime/c0000/3000/1.5/0/4/0.033333335",
                "retime/C0000/3001/0.5/-0.8/1/0.016666668",
                "retimemap/c0000/3002/0:0;1:2;2:2.5;4:3/3/0.033333335",
                $"retime/c0000/{33 * early + 3002}/2/0/3/0.033333335",
                $"retime/c3000/{early + 3000}/1/0.7/2/0.05",
                $"addevent/c0000/3000/{layout.ID}/1/0.5/1.25",
                $"addevent/c0000/3001/{layout.ID}/300/0.5/0.25",
                $"addevent/c0000/3001/{layout.ID}/100000/0.5/1",
                "addevent/c0000/3001/98765/1/0.5/1",
                "copyanim/c0000/3000/3100",
                "copyanim/c0000/3000/3001",
                $"copyanim/c0000/{33 * early + 3002}/3101",
                $"copyanim/c0000/3000/{33 * early + 50}",
                $"copyanim/c0000/3000/{70 * early + 50}",
                $"copyanim/c3000/{early + 3005}/{early + 3006}",
                $"copyanim/c3000/3000/{2 * early + 1}",
            ];
            foreach (var link in links)
            {
                var parts = link.Split('/');
                var source = Source(parts[1].ToLowerInvariant());
                View.Selection = new TimeActSelection { SelectedTimeActContainerWrapper = source };
                ErrorLog.Errors.Clear();
                Links.Parse(parts);
                View.Selection = new();
                Steps.Add(new { Do = "link", Link = link, Changes = Changes(), Errors = ErrorLog.Errors.ToArray() });
            }
        }

        private void Reverts()
        {
            var source = Source("c0000");
            void Note(string what, int entry, int animation, Action act)
            {
                act();
                Steps.Add(new { Do = what, Entry = entry, Animation = animation, Changes = Changes() });
            }
            var (first, last) = (source.TimeActs[0], source.TimeActs.Count - 1);
            for (var i = 0; i < first.TimeAct.Animations.Count; i++)
            {
                var animation = first.TimeAct.Animations[i];
                if (i % 2 == 0)
                    Note("revertEvents", 0, i, () => TimeActRevert.RevertEvents(View, source, first, animation, animation.Events.ToArray()));
                else
                    Note("revertAnimation", 0, i, () => TimeActRevert.RevertAnimation(View, source, first, animation));
            }
            Note("restore", 0, 0, () => TimeActRevert.RestoreRemovedAnimations(View, source, first));
            first.TimeAct.Animations.Reverse(0, 2);
            first.TimeAct.Animations[0].Events.ForEach(e => e.Group = null);
            Note("disorder", 0, 0, () => { });
            Note("group", 0, 0, () =>
            {
                var action = new TimeActGroupEventsAction(first, first.TimeAct.Animations[0], Data.GetGroupMap());
                View.ViewportActionManager.ExecuteAction(action);
            });
            Note("sort", 0, 0, () => View.ViewportActionManager.ExecuteAction(new TimeActSortAnimationsAction(first)));
            Note("revertTimeAct", 0, 0, () => TimeActRevert.RevertTimeAct(View, source, first));
            Note("revertTimeAct", last, 0, () => TimeActRevert.RevertTimeAct(View, source, source.TimeActs[last]));
            Note("undoAll", 0, 0, () =>
            {
                while (View.ViewportActionManager.CanUndo())
                    View.ViewportActionManager.UndoAction();
            });
        }

        /// <summary>What can be done with each field of an event type.</summary>
        private string DescribeFields(TAE.Template.EventTemplate layout) => string.Join("\n", layout.Values.Where(p => p.ValueToAssert == null).Select(p =>
        {
            var kind = TimeActMassEditFields.GetKind(p.Name, p, Data.GetFieldMeta(layout, p.Name));
            return $"{p.Name} {p.Type} {kind} {string.Join(",", TimeActMassEditFields.GetOperators(kind))}";
        }));

        // ---- The state ----

        /// <summary>The time acts that aren't as after the step before, as hashes of the bytes that C# writes.</summary>
        private Dictionary<string, string> Changes()
        {
            var before = Hashes;
            Hashes = GetHashes();
            return Hashes.Where(h => before.GetValueOrDefault(h.Key) != h.Value).ToDictionary();
        }

        private Dictionary<string, string> GetHashes()
        {
            // A file pads the parameters of each event, and a layout takes that off. Which animations have been shown
            // decides whether it did, so that no longer matters here
            foreach (var source in Data.PrimaryBank.GetAllSources())
                foreach (var entry in source.TimeActs.Where(t => t.TimeAct != null))
                    foreach (var animation in entry.TimeAct.Animations)
                        entry.ApplyTemplate(animation, Data.GetTemplate(source));
            return Data.PrimaryBank.GetAllSources().SelectMany(s => s.TimeActs.Where(t => t.TimeAct != null)
                .Select(t => ($"{s.DisplayName}/{t.Name}", Hash(t.TimeAct.Write())))).ToDictionary(h => h.Item1, h => h.Item2);
        }
    }

    // As ScriptTaeData.Open
    private static ProjectEntry Open(ProjectType game, string temp)
    {
        var entry = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor
            {
                ProjectName = "Test", ProjectType = game, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game")
            }
        };
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        entry.Locator = new ProjectFileLocator(entry);
        entry.Locator.Initialize(null, true).Wait();
        entry.Handler = new ProjectEditorHandler(entry);
        entry.Handler.ProjectData = new ProjectData(entry);
        entry.Handler.ProjectData.SetupAliases().Wait();
        var data = entry.Handler.TimeActData = new TimeActData(entry);
        data.Setup().Wait();
        while (data.PrimaryBank.IsScanning)
            Thread.Sleep(5);
        foreach (var source in data.PrimaryBank.GetAllSources())
        {
            source.PopulateTimeActList();
            foreach (var timeAct in source.TimeActs)
                timeAct.Load();
            source.Vanilla.GetEntryDiff(source.TimeActs[0]);
            while (source.Vanilla.IsReading)
                Thread.Sleep(5);
        }
        return entry;
    }

    private static string Hash(IEnumerable<byte> data) => data.Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL).ToString("x16");

    /// <summary>Keeps what C# says is wrong.</summary>
    private sealed class ErrorLog : ILoggerProvider, ILogger
    {
        public static readonly List<string> Errors = [];
        public ILogger CreateLogger(string name) => this;
        public IDisposable BeginScope<T>(T state) => null;
        public bool IsEnabled(LogLevel level) => level >= LogLevel.Warning;
        public void Log<T>(LogLevel level, EventId id, T state, Exception error, Func<T, Exception, string> format)
        {
            if (!IsEnabled(level))
                return;
            Errors.Add(format(state, error));
            if (error != null)
                Console.Error.WriteLine($"{format(state, error)} {error}");
        }
        public void Dispose() { }
    }
}
