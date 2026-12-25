using System.Reflection;
using Havok;
using Havok.Files;
using Havok.Formats;
using Havok.Reflection;
using Smithbox.Parity;
using StudioCore.Application;
using StudioCore.Editors.HavokEditor;
using StudioCore.Editors.MapEditor;
using StudioCore.Interface;

namespace Smithbox.ParityApp.HavokBehaviorTools;

/// <summary>
/// What Variable Assignment and Mass Edit of the Behavior Editor find in the files of HavokBehaviorFiles, and what they plan for
/// that. HavokBehaviorFiles has to run first. Left out is what the port does otherwise (docs/packages/havok-behavior-tools.md):
/// states as a category, conditions on fields that lead to other objects or have several numbers, and those on fractions that a
/// float doesn't hold, the property bags of all objects, which no game writes, and random steps. A text that becomes empty where
/// there was none is no change.
/// </summary>
public sealed class HavokBehaviorTools : IFixtureGenerator
{
    private static readonly (string Name, HavokProfile Profile)[] Games = [("er", HavokProfile.ER), ("ds3", HavokProfile.DS3), ("sdt", HavokProfile.SDT)];

    public string Crate => "ed-havok";

    public void Generate(Fixtures fixtures)
    {
        LinkAssets();
        Startup.Current ??= new Startup();
        Startup.Current.SetProgramLanguage = true;
        Startup.Current.Program_Language = "English";
        LOC.Setup();
        LOC.Load();

        foreach (var (name, profile) in Games)
            foreach (var variant in new[] { "", "_mod", "_odd" })
            {
                var data = File.ReadAllBytes(Path.Join(fixtures.Directory, "behavior", $"{name}{variant}.hkx"));
                var random = new Random(name[0] * 31 + variant.Length);
                var file = new BehaviorFile(data, profile, random);
                fixtures.Json($"behavior_tools/{name}{variant}.json", new
                {
                    Assign = Enumerable.Range(0, 30).Select(_ => file.Assign()).ToList(),
                    MassEdit = Enumerable.Range(0, 30).Select(_ => file.MassEdit()).ToList()
                });
            }
    }

    private static void LinkAssets()
    {
        var root = typeof(HavokBehaviorTools).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var assets = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data", "Assets"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside)) Directory.CreateSymbolicLink(beside, assets);
    }

    private sealed class BehaviorFile
    {
        private readonly HavokAssignFile _file;
        private readonly HavokTypeRegistry _registry;
        private readonly HavokPropertyCache _cache;
        private readonly Random _random;

        public BehaviorFile(byte[] data, HavokProfile profile, Random random)
        {
            _random = random;
            _cache = new HavokPropertyCache { ProfileSource = () => profile };
            _registry = HavokFile.ClassSetFor(profile).Registry;
            var wrapper = new HavokFileWrapper("behavior") { Document = HavokFile.Read(data, profile) };
            _file = new HavokAssignFile(null, "c9997.hkx", wrapper, HavokBehaviorSymbols.Build(wrapper.Document.Root, Saved));
        }

        private FieldInfo[] Saved(Type type)
        {
            var saved = _registry.GetType(type) is { } t ? t.Fields.Where(f => !f.NonSerializable).Select(f => "m_" + f.Name).ToHashSet() : [];
            return _cache.GetCachedHavokFields(type).Where(f => saved.Contains(f.Name)).ToArray();
        }

        /// <summary>The fields that the game has. The app's classes have those of all games.</summary>
        private bool Known(Type type, string name)
        {
            for (var t = _registry.GetType(type); t != null; t = t.Parent)
                if (t.Fields.Any(f => "m_" + f.Name == name)) return true;
            return false;
        }

        private T Any<T>(params T[] values) => values[_random.Next(values.Length)];

        private bool Rarely(int of = 4) => _random.Next(of) == 0;

        private string Part(string text)
        {
            if (string.IsNullOrEmpty(text)) return "x";
            var start = _random.Next(text.Length);
            return text.Substring(start, _random.Next(1, text.Length - start + 1)).Trim();
        }

        private string Name(object o) => HavokBehaviorSymbols.GetValue(o, "m_name") as string;

        /// <summary>What fits some object of the file, at least one of them for a while.</summary>
        private (string Name, string Animation, string Machine, List<HavokAssignCondition> Conditions, bool Exact) Terms(object like)
        {
            var exact = Rarely();
            string Text(string text) => exact ? Any(text?.ToUpperInvariant(), text, Part(text)) ?? "" : Part(text);
            var machine = _file.Symbols.FindOwningStateMachine(like);
            var animations = HavokVariableAssignmentPlanner.GetAnimationNames(_file.Symbols, like).ToArray();
            var animation = animations.Length == 0 ? "a0*" : Any(animations);
            animation = _random.Next(5) switch { 0 => animation, 1 => $"{animation[..Math.Min(4, animation.Length)]}*", 2 => animation.Replace('0', '?'), 3 => $"{Part(animation)}, a02?_*;A000_003000", _ => $"*{Part(animation)}*" };
            var conditions = Enumerable.Range(0, Any(0, 0, 0, 1, 1, 2)).Select(_ => Condition(like)).ToList();
            return (Rarely() ? Text(Name(like)) : "", Rarely() ? animation : "", Rarely() ? Text(machine == null ? "Root" : Name(machine)) : "", conditions, exact);
        }

        private HavokAssignCondition Condition(object like)
        {
            if (Rarely(10)) return new(Any("", " ", "nothing", "m_nothing"), HavokAssignComparison.Equals, "1");
            var fields = Saved(like.GetType()).Where(f => f.FieldType == typeof(string) || f.FieldType.IsPrimitive || f.FieldType.IsEnum).ToArray();
            if (fields.Length == 0) return new("m_name", HavokAssignComparison.Contains, "a");
            var field = Any(fields);
            var value = field.GetValue(like);
            var text = Convert.ToString(value, System.Globalization.CultureInfo.InvariantCulture) ?? "";
            var number = field.FieldType == typeof(float) || field.FieldType == typeof(double);
            if (number && double.Parse(text, System.Globalization.CultureInfo.InvariantCulture) != Convert.ToDouble(value)) text = "0.5";
            var comparison = Any(Enum.GetValues<HavokAssignComparison>());
            if (field.FieldType.IsEnum && Rarely(2)) text = $"{Convert.ToInt64(value) + _random.Next(2)}";
            else if (comparison is HavokAssignComparison.Contains) text = Part(text);
            else if (field.FieldType == typeof(bool) && Rarely(2)) text = Any("0", "1");
            else if (Rarely()) text = Any("0", "1", "-0.5", "1e2", " 3000 ", "abc", "");
            return new($"{Any("", " ")}{(Rarely(2) ? field.Name : field.Name[2..])}", comparison, text);
        }

        private object Describe(string kind, string type, (string Name, string Animation, string Machine, List<HavokAssignCondition> Conditions, bool Exact) terms) => new
        {
            InBinder = false, Kind = kind, Class = type, terms.Name, terms.Animation, terms.Machine, terms.Exact,
            Conditions = terms.Conditions.Select(c => new { c.Field, Comparison = c.Comparison.ToString(), c.Value })
        };

        public object Assign()
        {
            var target = Any(Enum.GetValues<HavokAssignTarget>());
            var objects = target switch { HavokAssignTarget.Clips => _file.Symbols.Clips.ToArray(), HavokAssignTarget.Selectors => _file.Symbols.Selectors.ToArray(), _ => _file.Symbols.Objects.Where(HavokBehaviorOperations.IsBindable).ToArray() };
            var like = objects.Length == 0 ? _file.Symbols.Objects.First() : Any(objects);
            var terms = Terms(like);
            var type = target is HavokAssignTarget.AnyBindable && Rarely(2) ? Part(like.GetType().Name) : "";
            var matches = HavokVariableAssignmentPlanner.Find(_file, new HavokAssignFilter
            {
                Target = target, Type = type, Name = terms.Name, Animation = terms.Animation, StateMachine = terms.Machine, Exact = terms.Exact, Conditions = terms.Conditions
            });
            var members = HavokVariableAssignmentPlanner.GetMembers(matches).Where(m => matches.Any(match => Known(match.Object.GetType(), m.Name) && HavokBehaviorOperations.GetBindableMembers(match.Object).Any(f => f.Name == m.Name))).ToList();
            // A member that is bound somewhere, for the rows that say so
            var bound = matches.SelectMany(m => HavokBehaviorOperations.GetOwnBindings(m.Object).Cast<object>().Select(b => (Member: "m_" + HavokBehaviorSymbols.GetMemberPath(b), Index: HavokBehaviorSymbols.GetBindingIndex(b)))).Where(b => members.Any(m => m.Name == b.Member)).ToArray();
            var member = members.Count == 0 || Rarely(9) ? "m_nothing" : Any(members.ToArray()).Name;
            var names = _file.Symbols.VariableNames.Cast<string>().Where(n => !string.IsNullOrEmpty(n)).ToArray();
            var variable = names.Length == 0 || Rarely(3) ? "New one" : Any(names);
            if (bound.Length > 0 && !Rarely())
            {
                var (path, index) = Any(bound);
                member = path;
                if (Rarely(2)) variable = HavokBehaviorSymbols.GetName(_file.Symbols.VariableNames, index) ?? variable;
            }

            var settings = new HavokAssignSettings($"{Any("", " ")}{variable}", members.FirstOrDefault(m => m.Name == member).FieldType is { } field && !Rarely(5) ? HavokVariableAssignmentPlanner.SuggestVariableType(field) : Any(HavokBehaviorOperations.VariableTypeNames.ToArray()),
                Any(0, 1.5), !Rarely(), member, Any(Enum.GetValues<HavokAssignWhenBound>()));
            var plan = HavokVariableAssignmentPlanner.Plan(matches, settings);
            return new
            {
                Query = Describe(target.ToString(), type, terms), Matches = matches.Select(m => m.Label),
                Members = members.Select(m => $"{m.Name[2..]} {m.FieldType.Name} {m.Count} {HavokVariableAssignmentPlanner.SuggestVariableType(m.FieldType)}"),
                Settings = new { Variable = settings.VariableName, Ty = settings.VariableType, Initial = settings.InitialValue, Create = settings.CreateMissing, Member = member[2..], Replace = settings.WhenBound is HavokAssignWhenBound.Replace },
                Rows = plan.SelectMany(p => p.Rows).Select(r => $"{r.Status}|{r.Detail}|{r.Match.Label}"), Changes = plan.Sum(p => p.ChangeCount)
            };
        }

        private MsbMassEditStep Step(List<HavokMassEditFieldInfo> fields)
        {
            var field = fields.Count == 0 || Rarely(15) ? new HavokMassEditFieldInfo("m_nothing", typeof(int), MsbMassEditFieldKind.Number, 0) : Any(fields.ToArray());
            var operators = MsbMassEditStep.GetOperators(field.Kind).Where(o => o is not (MsbMassEditOperator.SetRandom or MsbMassEditOperator.AddRandom)).ToArray();
            var (value, value2) = field.Kind switch
            {
                MsbMassEditFieldKind.Number => (Any("2", "0.5", "1", "0", "-3", "100000", "", "abc", " 7 "), ""),
                MsbMassEditFieldKind.Bool => (Any("True", "false", "1", "x"), ""),
                MsbMassEditFieldKind.Enum => (Any(Enum.GetNames(field.ValueType).Concat(["1", "9", "none", ""]).ToArray()), ""),
                MsbMassEditFieldKind.Text => (Any("a", "0", "Attack", "_"), Any("b", "")),
                _ => (Any("1, 2, 3, 4", "2", "1, 2"), "")
            };
            return new(field.Path, Any(operators), value, value2);
        }

        public object MassEdit()
        {
            var categories = Enum.GetValues<HavokMassEditCategory>().Where(c => c is not HavokMassEditCategory.States).ToArray();
            var category = Any(categories);
            var some = HavokMassEditPlanner.Find(_file, new HavokMassEditFilter { Category = category });
            var like = some.Count == 0 ? _file.Symbols.Objects.First() : Any(some.ToArray()).Object;
            var terms = Terms(like);
            var type = Rarely() ? terms.Exact ? like.GetType().Name.ToLowerInvariant() : Part(like.GetType().Name) : "";
            var matches = HavokMassEditPlanner.Find(_file, new HavokMassEditFilter
            {
                Category = category, Type = type, Name = terms.Name, Animation = terms.Animation, StateMachine = terms.Machine, Exact = terms.Exact, Conditions = terms.Conditions
            }).Where(m => m.Object.GetType().Name != "hkPropertyBag").ToList();
            var fields = HavokMassEditPlanner.GetFieldInfos(matches, Saved);
            var steps = Enumerable.Range(0, Any(1, 1, 2)).Select(_ => Step(fields)).ToList();
            var plan = HavokMassEditPlanner.Plan(matches, steps, Saved);
            var changes = plan.Changes.Where(c => c.OldValue != null || c.NewValue is not "").ToList();
            var objects = changes.Select(c => c.Match).Distinct().Count();
            return new
            {
                Query = Describe(category.ToString(), type, terms), Matches = matches.Select(m => m.Label),
                Fields = fields.Select(f => $"{f.Path[2..]} {f.ValueType.Name} {f.Kind} {f.Count}"),
                Steps = steps.Select(s => new { Field = s.Field[2..], Operator = s.Operator.ToString(), s.Value, s.Value2 }),
                Changes = changes.Select(c => $"{c.Match.Label}|{c.Field.Name}|{c.OldText}|{c.NewText}|{c.Bound}"),
                Skips = plan.Skips.GroupBy(s => s.Reason).Select(g => $"{g.Key} ({g.Count()})"), Unchanged = plan.Unchanged + plan.Objects.Count - objects, Objects = objects
            };
        }
    }
}
