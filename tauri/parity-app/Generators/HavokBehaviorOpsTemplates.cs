using System.Collections;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.RegularExpressions;
using Havok;
using Havok.Files;
using Havok.Formats;
using Havok.Reflection;
using Smithbox.Parity;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.HavokEditor;
using StudioCore.Interface;

namespace Smithbox.ParityApp.HavokBehaviorOpsTemplates;

/// <summary>
/// How the templates of the Behavior Editor are read, and what they and Register in Behavior plan for the files of HavokBehaviorFiles
/// and make of them. HavokBehaviorFiles has to run first. Before each case some fields get other values, so that the templates of the
/// app find something in the files.
/// </summary>
public sealed class HavokBehaviorOpsTemplates : IFixtureGenerator
{
    private static readonly (string Name, HavokProfile Profile, ProjectType Project)[] Games =
    [
        ("er", HavokProfile.ER, ProjectType.ER), ("ds3", HavokProfile.DS3, ProjectType.DS3), ("sdt", HavokProfile.SDT, ProjectType.SDT)
    ];

    /// <summary>The templates of a project. One with utf16 in its name is written in that.</summary>
    private static readonly (string Name, string Text)[] Files =
    [
        ("ashofwar.json", """{ "NAME": "Own Ash", "kind": "category", "offsetTypes": ["swordartscategory", "99"], "CATEGORY": { "default": 700 }, "groups": [ { "name": "One", "ids": [40000, 3000, 40000] }, { "Name": "Two", "Default": false, "Ids": [40005, 3000, 40010] } ] }"""),
        ("Any.json", """
            // A comment
            {
              "Name": "Any", /* one more, with "text" // in it */
              "Description": "// no comment, /* nor this */ \"[1,]\" \\", // "x"
              "File": null,
              "Reference": { "Default": 20, },
              "Groups": [
                { "Name": "Low", "Description": "a", "Ids": [ 0, 3000, 3001, 9000, -1, 100, ] },
                { "Name": "High", "Ids": [ 3000, 60000, 2101, 60001, 3000000000 ], "Default": true, },
                { "Default": false, "Ids": null }, /**/
              ],
              "Notes": [ "{Category}, {Reference}", ],
              "Unknown": { "Name": [ null, 1.5e3, true, { "a": [ ] } ] },
            } // the end
            """),
        ("Partial.json", """{ "Name": "Partial", "Description": null, "Kind": "Category", "Category": null, "Reference": {}, "Id": {}, "Count": { "Max": 7 }, "Step": null, "Groups": null, "OffsetTypes": null, "Notes": null, "Snippet": null }"""),
        ("Reference.json", """{ "Name": "_reference", "Reference": { "Default": 3, "Min": 0, "Required": true }, "OffsetTypes": [ "OffsetNone" ], "Step": { "Default": -2 } }"""),
        ("Slot.json", """{ "Name": "a_b", "Kind": "STATE", "StateMachine": "Attack_SM", "TemplateMatch": "^(?<kind>[A-Z][a-z]+)(\\d+)$", "Snippet": "f{Id}()\n", "Id": { "Default": 3040, "Max": 9999 }, "Count": { "Default": 2, "Min": 1, "Max": 4 } }"""),
        ("Named.json", """{ "Name": "aBc", "Kind": "state", "StateMachine": "Event_SM", "TemplateMatch": "Event(?<id>[0-9]+)" }"""),
        ("Odd.json", """{ "Name": "Zeta", "Kind": "State", "StateMachine": "Twice", "TemplateMatch": "^S(-?\\d*)$" }"""),
        ("NoGroup.json", """{ "Name": "äb", "Kind": "State", "StateMachine": "Attack_SM", "TemplateMatch": "^Attack\\d+$" }"""),
        ("Twice.json", """{ "Name": "first", "name": "Äa", "Notes": [ "a" ], "NOTES": [], "D\u0065scription": "x" }"""),
        ("Wide.utf16.json", """{ "Name": "Wide 日本", "Category": { "Default": -5, "Min": -5, "Max": 2147483647, "Required": false } }"""),
        ("Bom.json", "\uFEFF{ \"Name\": \"Bom\" }"),
        ("Minus.json", """{ "Name": "Minus", "Kind": "State", "StateMachine": "Attack_SM", "TemplateMatch": "^Attack([0-9-[6]]+)$" }"""),
        ("Nulls.json", """{ "Name": "Nulls", "OffsetTypes": [ null, "OffsetNone" ], "Category": { "Default": 45 }, "Groups": [ { "Ids": [ 0, 3000, 40000 ] } ] }"""),
        ("Unknown.json", """{ "Name": "Unknown", "Other": [ 1e999, "\ud800", -0, 1e-0, -0.5 ], "Id": { "Default": -0, "Max": 5, "Other": "\udc00" }, "Groups": [ { "Ids": [ -0,-0, 9000 ] } ] }"""),
        ("Again.json", """{ "Name": "Again", "Id": { "Default": 5 }, "ID": null, "Category": { "Default": 3, "default": 4 }, "category": { "Min": 2 }, "Notes": [ "a" ], "notes": null, "KIND": null, "Kind": "Category", "Description": "x", "description": null }"""),
        ("other.txt", """{ "Name": "No template" }"""),
        // What can't be used
        ("bad-null.json", "null"), ("bad-name.json", "{}"), ("bad-blank.json", """{ "Name": " \t" }"""), ("bad-kind.json", """{ "Name": "x", "Kind": "Other" }"""),
        ("bad-machine.json", """{ "Name": "x", "Kind": "State", "TemplateMatch": "a" }"""), ("bad-match.json", """{ "Name": "x", "Kind": "State", "StateMachine": "a", "TemplateMatch": " " }"""),
        ("bad-pattern.json", """{ "Name": "x", "Kind": "State", "StateMachine": "a", "TemplateMatch": "^(a" }"""),
        ("bad-list.json", "[]"), ("bad-end.json", """{ "Name": "x" """), ("bad-commas.json", """{ "Name": "x",, }"""), ("bad-comma.json", """{ "Name": "x", "Notes": [ , ] }"""),
        ("bad-first.json", """{ , "Name": "x" }"""), ("bad-more.json", """{ "Name": "x" }, """), ("bad-behind.json", """{ "Name": "x" } y"""), ("bad-comment.json", """{ "Name": "x" } /* """),
        ("bad-slash.json", """{ "Name": "x" / }"""), ("bad-fraction.json", """{ "Name": "x", "Id": { "Default": 1.5 } }"""), ("bad-text.json", """{ "Name": "x", "Id": { "Default": "1" } }"""),
        ("bad-number.json", """{ "Name": 1 }"""), ("bad-large.json", """{ "Name": "x", "Id": { "Default": 3000000000 } }"""), ("bad-null-number.json", """{ "Name": "x", "Id": { "Min": null } }"""),
        ("bad-ids.json", """{ "Name": "x", "Groups": [ { "Ids": [ null ] } ] }"""), ("bad-groups.json", """{ "Name": "x", "Groups": {} }"""), ("bad-empty.json", ""),
        ("bad-list-number.json", """{ "Name": "x", "Step": [ 1, 2 ] }"""), ("bad-list-group.json", """{ "Name": "x", "Groups": [ [] ] }"""), ("bad-list-empty.json", """{ "Name": "x", "Category": [] }"""),
        ("bad-again.json", """{ "Name": "x", "name": null }"""), ("bad-null-kind.json", """{ "Name": "x", "Kind": null }"""), ("bad-long-s.json", """{ "Name": "x", "Kind": "ſtate" }"""),
        ("bad-zero.json", """{ "Name": "x", "Id": { "Default": -0.0 } }"""), ("bad-half.json", """{ "Name": "\ud800" }"""), ("bad-class.json", """{ "Name": "x", "Kind": "State", "StateMachine": "a", "TemplateMatch": "[a-[b]c](1)" }""")
    ];

    /// <summary>What may be a TemplateMatch, and names for it.</summary>
    private static readonly (string Pattern, string Names)[] Patterns =
    [
        (@"^Attack(\d+)$", "Attack3000 attack3000 Attack 3Attack3000"), (@"Event([0-9]+)", "Event60000 AEvent5b"), (@"^a$", "a"), (@"^(?<kind>[A-Z][a-z]+)(\d+)$", "Attack3000"), (@"(?<id>[0-9]+)", "a30"), ("^b(1)?", "b b1"),
        (@"^Attack([0-9-[5]]+)$", "Attack3500 Attack3000"), (@"^([\d-[3]]+)$", "124 134"), (@"^[^a-z-[AEI]](\d)", "a1 b1 A1 B1 -1"), (@"^[a-z-[b-y-[m]]](\d)", "a1 b1 m1 z1 -1"), (@"^[-[a]](\d)", "-1 a1 -]1 a]1"),
        (@"[[](\d+)", "[30 30"), (@"\[(\d+)\]", "[12] 12"), (@"^[]a](\d)", "]1 a1 b1"), (@"^[^]a](\d)", "]1 a1 b1"), (@"^[[:alpha:]](\d)", "a1 a]1 b]1 :]1"), (@"^[a-z&&[ae]](\d)", "a1 b]1 &]1 []1"),
        (@"^[a&&b](\d)", "&1 a1 c1"), (@"^[a~~b](\d)", "~1 a1 c1"), (@"^[+--](\d)", "+1 ,1 -1 .1"), (@"^[--/](\d)", "-1 .1 ,1"), (@"^[a-](\d)", "a1 -1 b1"), (@"^[a-c-e](\d)", "b1 d1 -1 e1"),
        (@"^[\w-.](\d)", "x1 -1 .1 ,1"), (@"^[\p{Lu}-.](\d)", "X1 x1 -1 .1"), (@"^[\x41-\x43\-\]\&\&](\d)", "B1 D1 -1 ]1 &1"), (@"^[é-ü](\d)", "ê1 e1"),
        ("[a-[b]c](1)", "a1"), ("[a-[b](1)", "a1"), ("[z-a](1)", "a1"), ("(1)[a", "1a"), ("(1)[", "1"), (@"(1)\", "1"), (@"(1)[\", "1"), (@"[\p{L](1)", "a1"), ("^(a", "a")
    ];

    public string Crate => "ed-havok";

    public void Generate(Fixtures fixtures)
    {
        LinkAssets();
        Startup.Current ??= new Startup();
        Startup.Current.SetProgramLanguage = true;
        Startup.Current.Program_Language = "English";
        LOC.Setup();
        LOC.Load();

        var folder = Directory.CreateTempSubdirectory("havok-templates").FullName;
        var project = Project(ProjectType.ER);
        project.Descriptor.ProjectPath = Path.Join(folder, "nothing");
        var app = HavokBehaviorTemplates.Load(project, out var none);
        if (app.Count != 6 || none.Count > 0) throw new InvalidOperationException();
        project.Descriptor.ProjectPath = folder;
        Directory.CreateDirectory(HavokBehaviorTemplates.ProjectFolder(project));
        foreach (var (name, text) in Files)
            File.WriteAllText(Path.Join(HavokBehaviorTemplates.ProjectFolder(project), name), text, name.Contains("utf16") ? Encoding.Unicode : new UTF8Encoding(false));
        var all = HavokBehaviorTemplates.Load(project, out var errors);
        var names = from name in new[] { "W_Attack3000", "3000_30003000", "", "Attack300", "a" }
            from id in new[] { "3000", "", "300" }
            select new { Name = name, Template = id, Id = 41, Result = HavokBehaviorOperations.ReplaceTemplateId(name, id, 41) };
        var patterns = Patterns.Select(p =>
        {
            Regex regex = null;
            try { regex = new Regex(p.Pattern); } catch (ArgumentException) { }
            var all = p.Names.Split(' ');
            return new { p.Pattern, Names = all, Ids = regex == null ? null : all.Select(n => regex.Match(n).Groups[1]).Select(g => g.Success ? g.Value : null) };
        });
        // What the tool shows of a category, and the last that it lets the user choose
        var categories = new[] { ProjectType.DES, ProjectType.DS1, ProjectType.DS1R, ProjectType.BB, ProjectType.ER }.Select(type =>
        {
            var tool = new HavokBehaviorTemplatesTool(null, new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = type } });
            object Get(string name, params object[] arguments) => typeof(HavokBehaviorTemplatesTool).GetMethod(name, BindingFlags.NonPublic | BindingFlags.Instance).Invoke(tool, arguments);
            return string.Join(" ", new[] { type, Get("get_MaxCategory") }.Concat(new[] { 0, 5, 20, 650, -1 }.Select(c => Get("Format", c))));
        });
        fixtures.Json("behavior_ops_templates/templates.json", new
        {
            Files = Files.Select(f => new { f.Name, f.Text }),
            Templates = all.Select(Describe),
            // The order is that of the disk, and the reasons of the reader are its own
            Errors = errors.Select(e => e.Replace(HavokBehaviorTemplates.ProjectFolder(project) + "/", "").Split("couldn't be read:")[0]).Order(StringComparer.Ordinal),
            Names = names,
            Patterns = patterns,
            Categories = categories
        });
        Directory.Delete(folder, true);

        var templates = app.Concat(all.Where(t => t.FromProject && t.Name is not ("Bom" or "Partial" or "Äa" or "Unknown" or "Again"))).ToList();
        foreach (var (name, profile, projectType) in Games)
        {
            var game = Project(projectType);
            foreach (var (variant, count) in new[] { ("", 39), ("_mod", 12), ("_odd", 12) })
            {
                var data = File.ReadAllBytes(Path.Join(fixtures.Directory, "behavior", $"{name}{variant}.hkx"));
                var random = new Random(name[0] * 29 + variant.Length);
                fixtures.Json($"behavior_ops_templates/{name}{variant}.json", Enumerable.Range(0, count).Select(i => new Case(data, profile, game, random, templates).Make(i % 3)).ToList());
            }
        }
    }

    private static object Describe(HavokBehaviorTemplate t)
    {
        static object Number(HavokTemplateNumber n) => $"{n.Default} {n.Min} {n.Max} {n.Required}";
        return new
        {
            Name = t.Name ?? "", Description = t.Description ?? "", t.Kind, t.IsState, File = t.File ?? "", OffsetTypes = t.OffsetTypes.Select(o => o ?? ""), Category = Number(t.Category), Reference = Number(t.Reference),
            Groups = t.Groups.Select(g => $"{g.Name}|{g.Description}|{g.Default}|{string.Join(",", g.Ids ?? [])}"), t.Notes, StateMachine = t.StateMachine ?? "", TemplateMatch = t.TemplateMatch ?? "",
            Id = Number(t.Id), Count = Number(t.Count), Step = Number(t.Step), Snippet = t.Snippet ?? "", t.FromProject
        };
    }

    private static void LinkAssets()
    {
        var root = typeof(HavokBehaviorOpsTemplates).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var assets = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data", "Assets"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside)) Directory.CreateSymbolicLink(beside, assets);
    }

    private static ProjectEntry Project(ProjectType type)
    {
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = type } };
        project.Handler = (ProjectEditorHandler)RuntimeHelpers.GetUninitializedObject(typeof(ProjectEditorHandler));
        project.Handler.CommonData = new CommonData(project);
        if (!project.Handler.CommonData.SetupHavokMeta().Result) throw new InvalidOperationException();
        return project;
    }

    /// <summary>Objects are called by their number in the file, as in HavokBehaviorFiles.</summary>
    private sealed class Case
    {
        private const int CategorySize = 1000000;
        private static readonly Dictionary<string, int> OffsetTypes = new() { ["WeaponCategoryRight"] = 13, ["WeaponCategoryLeft"] = 14, ["WeaponCategoryHandStyle"] = 16, ["SwordArtsCategory"] = 18 };

        private readonly HavokDocument _document;
        private readonly HavokBehaviorSymbols _symbols;
        private readonly List<object> _objects;
        private readonly HavokBehaviorContext _context;
        private readonly Random _random;
        private readonly List<HavokBehaviorTemplate> _templates;
        private readonly List<string> _character;
        private readonly List<string> _set = [];

        public Case(byte[] data, HavokProfile profile, ProjectEntry project, Random random, List<HavokBehaviorTemplate> templates)
        {
            _random = random;
            _templates = templates;
            _document = HavokFile.Read(data, profile);
            var cache = new HavokPropertyCache { ProfileSource = () => profile };
            var registry = HavokFile.ClassSetFor(profile).Registry;
            FieldInfo[] Saved(Type type)
            {
                var saved = registry.GetType(type) is { } t ? t.Fields.Where(f => !f.NonSerializable).Select(f => "m_" + f.Name).ToHashSet() : [];
                return cache.GetCachedHavokFields(type).Where(f => saved.Contains(f.Name)).ToArray();
            }

            _objects = HavokTreeSearch.FindAll<object>(_document.Root, Saved).Where(value => value?.GetType() is { IsClass: true, Name: not "hkPropertyBag" } type &&
                type.Namespace?.StartsWith("Havok.hk", StringComparison.Ordinal) == true).ToList();
            _symbols = HavokBehaviorSymbols.Build(_document.Root, Saved);
            var file = new HavokFileWrapper("behavior") { Document = _document };
            var character = new HavokFileWrapper("character") { Document = _document };
            // Some binders of Dark Souls 3 have no character file
            _character = _random.Next(5) == 0 ? null : ["a000_000000", "A020_003000", "a650_040000"];
            _context = new HavokBehaviorContext(file, _symbols, project) { Character = () => _character == null ? null : new HavokCharacterAnimationList(character, _character) };
        }

        public object Make(int kind) => kind switch { 0 => Register(), 1 => Category(), _ => States() };

        private T Any<T>(params T[] values) => values[_random.Next(values.Length)];

        private int Number(object o) => o == null ? -1 : _objects.FindIndex(other => ReferenceEquals(other, o));

        private static object Get(object o, string field) => HavokBehaviorSymbols.GetValue(o, field);

        private static List<object> List(object o, string field) => (Get(o, field) as IList)?.Cast<object>().Where(e => e != null).ToList() ?? [];

        private void Set(object o, string name, object value)
        {
            var field = HavokBehaviorSymbols.GetField(o.GetType(), name);
            _set.Add($"{Number(o)} {name} {value}");
            // A text of its own, since a file has a text that two objects share once
            field.SetValue(o, value is string text ? new string(text.AsSpan()) : field.FieldType.IsEnum ? Enum.ToObject(field.FieldType, value) : Convert.ChangeType(value, field.FieldType));
        }

        /// <summary>Gives some selectors other animations of these categories.</summary>
        private void Change(long[] animations, int[] offsetTypes, int[] categories)
        {
            foreach (var selector in _symbols.Selectors.Where(_ => _random.Next(2) == 0))
            {
                if (_random.Next(4) > 0) Set(selector, "m_animId", (int)Any(animations));
                Set(selector, "m_offsetType", Any(offsetTypes));
                foreach (var clip in List(selector, "m_generators").Where(g => g.GetType().Name == "hkbClipGenerator" && _random.Next(4) > 0))
                    Set(clip, "m_animationName", _random.Next(12) == 0 ? "strange" : $"{Any("a", "a", "A")}{Any(categories):D3}_{Get(selector, "m_animId"):D6}");
            }
        }

        private object Register()
        {
            Change([0, 3000, 3005, 9000, 40000], [0, 0, 13, 99], [0, 20, 30]);
            var ids = Enumerable.Range(0, _random.Next(1, 9)).Select(_ => (long)Any(0, 20, 20, 30, 45, 1234) * CategorySize + Any(0, 3000, 3000, 3001, 3005, 9000, 60000, 40000, 77)).Append(Any(-1L, 20003000L)).ToList();
            var rows = HavokRegistrationPlanner.Plan(_symbols, ids, CategorySize);
            var flip = Flip(rows.Count);
            foreach (var row in flip) rows[row].Include ^= true;
            var all = _random.Next(3) == 0;
            var action = HavokRegistrationPlanner.Apply(_context, rows, all, out var added, out var errors);
            return Result(new { Ids = string.Join(" ", ids), All = all, Adds = HavokRegistrationPlanner.CountAdds(rows, all) }, rows.Select(r =>
                $"{r.FullId} {r.Category} {r.AnimationId} {r.AnimationName} {r.Status}" + string.Concat(r.Targets.Select(t => $" {Number(t.Selector)}:{t.OffsetType}:{t.Admitted}:{t.HasClip}"))), flip, action, added, errors);
        }

        private object Category()
        {
            var template = Any(_templates.Where(t => !t.IsState).ToArray());
            var reference = _random.Next(4) == 0 ? Any(-1, 0, 20) : template.Reference.Default;
            var category = _random.Next(4) == 0 ? Any(0, 20, 30) : template.Category.Default;
            var inputs = new HavokTemplatePlanner.Inputs { Category = category, Reference = reference, FromReference = template.Groups.Count == 0 || _random.Next(4) == 0 };
            for (var i = 0; i < template.Groups.Count; i++)
                if (_random.Next(5) == 0 ? !template.Groups[i].Default : template.Groups[i].Default) inputs.Groups.Add(i);
            var animations = inputs.Groups.SelectMany(i => template.Groups[i].Ids ?? []).Where(i => i <= int.MaxValue).Append(3000).ToArray();
            var offsetTypes = template.OffsetTypes.Select(t => OffsetTypes.TryGetValue(t ?? "", out var value) ? value : t == "99" ? 99 : t == "swordartscategory" ? 18 : 0).Append(0).ToArray();
            Change(animations, offsetTypes.Concat(offsetTypes).Append(14).ToArray(), [0, Math.Max(reference, 0), Math.Max(reference, 0), Math.Max(category, 0)]);
            foreach (var group in template.Groups) group.Ids ??= [];

            var rows = HavokTemplatePlanner.Plan(_symbols, template, inputs, CategorySize);
            var flip = Flip(rows.Count);
            foreach (var row in flip) rows[row].Include ^= true;
            var count = typeof(HavokBehaviorTemplatesTool).GetMethod("CountCategoryClips", BindingFlags.NonPublic | BindingFlags.Static);
            var inUse = new[] { category, reference }.Select(c => count.Invoke(null, [_symbols, template, c]));
            var action = HavokTemplatePlanner.Apply(_context, rows, category, out var added, out var errors);
            return Result(new { Template = template.Name, Category = category, Reference = reference, inputs.FromReference, Groups = string.Join(" ", inputs.Groups), Adds = HavokTemplatePlanner.CountAdds(rows), InUse = string.Join(" ", inUse) },
                rows.Select(r => $"{r.AnimationId} {r.AnimationName} {r.Group} {r.Status}" + string.Concat(r.Targets.Select(t => $" {Number(t.Selector)}:{t.OffsetType}:{t.HasClip}:{Number(t.Template)}"))), flip, action, added, errors);
        }

        private object States()
        {
            var template = Any(_templates.Where(t => t.IsState).ToArray());
            // One of the file with selectors, which gets the name that the template asks for
            var machines = _symbols.Objects.Where(o => o.GetType().Name == "hkbStateMachine" && List(o, "m_states").Any(s => HavokBehaviorOperations.FindStateSelector(_symbols, s, out var _, out var _) != null)).ToList();
            var machine = HavokStateTemplatePlanner.FindMachine(_symbols, template.StateMachine);
            if (_random.Next(12) > 0 && !machines.Contains(machine))
            {
                machine = Any(machines.ToArray());
                Set(machine, "m_name", template.StateMachine);
            }

            machine = HavokStateTemplatePlanner.FindMachine(_symbols, template.StateMachine);
            var states = List(machine, "m_states");
            var wildcards = List(Get(machine, "m_wildcardTransitions"), "m_transitions");
            var category = Any(0, 0, 20, 21, 30);
            foreach (var state in states)
            {
                if (HavokBehaviorOperations.FindStateSelector(_symbols, state, out _, out _) is not { } selector || _random.Next(4) == 0) continue;
                if (_random.Next(6) == 0) Set(selector, "m_animId", Any(3000, 0, 60001));
                // One without a clip of a category is no template
                var strange = _random.Next(5) == 0;
                var name = template.TemplateMatch[(template.TemplateMatch[0] == '^' ? 1 : 0)..].Split('(', '\\')[0];
                Set(state, "m_name", $"{(name == "" ? "Attack" : name)}{Any("", "", "", "0")}{Get(selector, "m_animId")}");
                foreach (var clip in List(selector, "m_generators").Where(g => g.GetType().Name == "hkbClipGenerator" && strange)) Set(clip, "m_animationName", "strange");
                foreach (var wildcard in wildcards.Where(_ => _random.Next(states.Count * 2) == 0)) Set(wildcard, "m_toStateId", Get(state, "m_stateId"));
            }

            foreach (var wildcard in wildcards.Where(_ => _random.Next(9) == 0)) Set(wildcard, "m_eventId", _random.Next(-1, 30));

            var candidates = HavokStateTemplatePlanner.FindCandidates(_symbols, template, machine);
            var usual = HavokStateTemplatePlanner.DefaultCandidate(candidates, category);
            var picked = candidates.Count == 0 ? -1 : _random.Next(3) == 0 ? _random.Next(candidates.Count) : usual;
            var candidate = picked < 0 ? null : candidates[picked];
            var (first, count, step) = (Any(3000, 3040, 3001, 60001, 60001, 70000), Any(1, 2, 3, 5, 0), Any(1, 1, 1, 10, 0, -1));
            var rows = HavokStateTemplatePlanner.Plan(_symbols, machine, candidate, first, count, step, category, CategorySize);
            var flip = Flip(rows.Count);
            foreach (var row in flip) rows[row].Include ^= true;
            var before = states.Count;
            EditorAction action = null;
            List<string> errors = [];
            if (candidate != null) action = HavokStateTemplatePlanner.Apply(_context, candidate, rows, category, out _, out errors);
            action?.Execute();
            // The app counts those that couldn't be added as well
            var added = List(machine, "m_states").Count - before;
            action?.Undo();
            return Result(new
            {
                Template = template.Name, Machine = Number(machine), Candidates = candidates.Select(c => $"{Number(c.State)} {c.Name} {c.IdText} {string.Join(",", c.Events)} {string.Join(",", c.Categories)}"),
                Usual = candidates.Count == 0 ? -1 : usual, Picked = picked, First = first, Count = count, Step = step, Category = category
            }, rows.Select(r => $"{r.Id} {r.StateName} {r.AnimationName} {r.Status} {r.IdUsers}" + string.Concat(r.Events.Select(e => $" {(r.ExistingEvents.Contains(e) ? "=" : "+")}{e}"))), flip, action, added, errors);
        }

        private List<int> Flip(int count) => count == 0 || _random.Next(3) == 0 ? [] : Enumerable.Range(0, _random.Next(1, 3)).Select(_ => _random.Next(count)).Distinct().ToList();

        private object Result(object plan, IEnumerable<string> planned, List<int> flip, EditorAction action, int added, List<string> errors)
        {
            // Written only as far as there is something in the file for them
            var rows = planned.ToList();
            var hasCharacter = _character != null;
            var hadNames = hasCharacter ? 3 : 0;
            action?.Execute();
            return new
            {
                Set = string.Join("\n", _set), HasCharacter = hasCharacter, Plan = plan, Rows = string.Join("\n", rows.Where(r => !r.EndsWith("NoSelector", StringComparison.Ordinal))), RowHash = Hash(Encoding.UTF8.GetBytes(string.Join("\n", rows))),
                Flip = string.Join(" ", flip), Added = added, Errors = errors, Hash = action == null ? null : Hash(HavokFile.Write(_document)), Character = string.Join(" ", _character?.Skip(hadNames) ?? [])
            };
        }
    }

    private static string Hash(byte[] data)
    {
        var hash = 2166136261;
        foreach (var b in data) hash = (hash ^ b) * 16777619;
        return hash.ToString("x8");
    }
}
