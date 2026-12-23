using Andre.Formats;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using SoulsFormats.Util;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.ParamEditor;
using StudioCore.Interface;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text.RegularExpressions;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.ParamSearchEngineFixtures;

/// <summary>
/// What the search engines of the C# find in a small Elden Ring project, its game and another project, and why they fail.
/// And which patterns its regular expressions take, and what those match.
/// </summary>
public sealed class ParamSearchEngine : IFixtureGenerator
{
    public string Crate => "ed-param";

    private static readonly string[] Params = ["EquipMtrlSetParam", "EquipParamAccessory", "ActionButtonParam"];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        fixtures.Json("param_search_engine/patterns.json", new { Texts, Patterns = Patterns.SelectMany(p => new[] { Try(p, false), Try(p, true) }).ToArray() });

        var root = typeof(ParamSearchEngine).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(b => { });
        LOC.Setup();
        LOC.Load();

        var temp = Directory.CreateTempSubdirectory("ParamSearchEngine").FullName;
        try
        {
            var files = new Dictionary<string, string>();
            foreach (var folder in new[] { "game", "project", "other" })
            {
                var bytes = Regulation(folder);
                Directory.CreateDirectory(Path.Join(temp, folder));
                File.WriteAllBytes(Path.Join(temp, folder, "regulation.bin"), bytes);
                files[$"{folder}/regulation.bin"] = Convert.ToBase64String(bytes);
            }
            fixtures.Json("param_search_engine/searches.json", new { Files = files, Cases = Run(temp) });
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private sealed record Result(string Kind, string Param, bool Lenient, string Text, string[] Found, string Error);

    private static Result[] Run(string temp)
    {
        ProjectEntry Entry(string folder)
        {
            var entry = new ProjectEntry
            {
                Descriptor = new ProjectDescriptor { ProjectName = folder, ProjectType = ProjectType.ER, ProjectPath = Path.Join(temp, folder), DataPath = Path.Join(temp, "game") }
            };
            entry.VFS = new ProjectVFS(entry);
            entry.VFS.Initialize();
            return entry;
        }
        var project = Entry("project");
        project.Handler = new ProjectEditorHandler(project);
        var data = project.Handler.ParamData = new ParamData(project);
        data.SetupParamDefs().Wait();
        // The META files are found by what is behind the last backslash, so only on Windows
        data.ParamDefsByFilename = data.ParamDefsByFilename.ToDictionary(d => d.Key.Replace('/', '\\'), d => d.Value);
        data.SetupParamMeta().Wait();
        data.SetupParamAnnotations().Wait();
        data.PrimaryBank = new("Primary", project, project.VFS.FS);
        data.VanillaBank = new("Vanilla", project, project.VFS.VanillaFS);
        data.AuxBanks["other"] = new("other", project, Entry("other").VFS.FS);
        foreach (var bank in new[] { data.PrimaryBank, data.VanillaBank, data.AuxBanks["other"] })
            bank.Load().Wait();
        data.RefreshAllParamDiffCaches(true);

        // The view would draw, so only the parts are made that a search looks at
        var view = (ParamEditorView)RuntimeHelpers.GetUninitializedObject(typeof(ParamEditorView));
        view.Project = project;
        view.Selection = new ParamSelection(null, project);
        view.MassEdit = (MassEdit)RuntimeHelpers.GetUninitializedObject(typeof(MassEdit));
        view.MassEdit.PSE = new(view);
        view.MassEdit.RSE = new(view);
        view.MassEdit.CSE = new(view);
        view.MassEdit.VSE = new(view);
        view.MassEdit.PARSE = new ParamAndRowSearchEngine(view, view.MassEdit);
        MassParamEdit.massEditVars["x"] = 100;
        MassParamEdit.massEditVars["name"] = "Sword";
        MassParamEdit.massEditVars["half"] = 0.5;

        var accessories = data.PrimaryBank.Params["EquipParamAccessory"];
        view.Selection.SetActiveParam("EquipParamAccessory");
        foreach (var index in new[] { 3, 1 })
            view.Selection.AddRowToSelection(accessories.Rows[index]);
        data.PrimaryBank.ClipboardParam = "EquipMtrlSetParam";
        foreach (var row in data.PrimaryBank.Params["EquipMtrlSetParam"].Rows.Take(3))
            data.PrimaryBank.ClipboardRows.Add(new Param.Row(row));

        var results = new List<Result>();
        void Add(string kind, string param, string text, Func<bool, IEnumerable<string>> search)
        {
            foreach (var lenient in new[] { false, true })
            {
                using var errors = SearchErrors.Begin();
                var found = search(lenient).ToArray();
                results.Add(new(kind, param, lenient, text, found, errors.FirstError));
            }
        }
        string BankName(StudioCore.Editors.ParamEditor.ParamBank bank) => bank == data.PrimaryBank ? "project" : "other";
        foreach (var text in ParamSearches)
            Add("params", null, text, lenient => view.MassEdit.PSE.Search(false, text, lenient, false).Select(p => $"{BankName(p.Item1)}/{p.Item1.GetKeyForParam(p.Item2)}"));
        foreach (var text in VarSearches)
            Add("vars", null, text, lenient => view.MassEdit.VSE.Search(false, text, lenient, false));
        foreach (var text in GivenSearches)
            Add("given", null, text, lenient => view.MassEdit.PARSE.Search(view.Selection, text, lenient, false).Select(r => $"{r.Item1}/{r.Item2.ID}"));
        foreach (var (param, text) in RowSearches)
        {
            foreach (var (name, bank) in new[] { ("project", data.PrimaryBank), ("other", data.AuxBanks["other"]) })
                Add($"rows of {name}", param, text, lenient => view.MassEdit.RSE.Search((bank, bank.Params[param]), text, lenient, false).Select(r => $"{bank.Params[param].Rows.ToList().IndexOf(r)}"));
        }
        foreach (var (param, index, text) in FieldSearches)
        {
            var row = data.PrimaryBank.Params[param].Rows[index];
            Add($"fields of {index}", param, text, lenient => view.MassEdit.CSE.Search((param, row), text, lenient, false).Select(c => c.Item2?.Def.InternalName ?? c.Item1.ToString()));
        }
        return [.. results];
    }

    private static readonly string[] ParamSearches =
    [
        "", "Equip", "equip.*", "Equip.*", "!Equip.*", "param Equip.*", "!param Equip.*", "param EquipParamAccessory", "param", "modified", "!modified", "paramtype .*_ST",
        "paramtype EQUIP_PARAM_ACCESSORY_ST", "auxparam other .*", "auxparam other Action.*", "auxparam nobody .*", "auxparam other", "Equip.* && modified", "Equip.* && && nothing",
        "Equip.*&&!param .*Accessory.*", "Action(", "param $name", "param $nothing", "modified and more", "System", ".*_System"
    ];

    private static readonly string[] VarSearches = ["vars .*", "vars x", "vars .*a.*", "vars", "!vars x", "vars X", "something", "", "vars (", "vars $half"];

    private static readonly string[] GivenSearches =
    [
        "selection", "clipboard", "selection && id 300", "selection && name Sword.*", "clipboard && id 100", "clipboard && prop materialId01 ^10", "selection && modified",
        "clipboard && unique ID", "selection && prop nothing 1", "clipboard && propwhere ID ID", "selection && ", "!clipboard && id .*"
    ];

    private static IEnumerable<(string, string)> RowSearches =>
        from entry in new (string Param, string[] Texts)[]
        {
            ("EquipParamAccessory",
            [
                "", "all", "all of them", "!all", "modified", "!modified", "auxmodified", "named", "!named", "selected", "!selected", "added", "!added", "mergeable", "conflicts", "!conflicts",
                "id 100", "id 1", "id 1.*", @"id \d00", @"id \D", "!id 100", "id", "id (", "id $x", "id $y", "idrange 100 300", "idrange 1e2 3e2", "idrange 300 100", "idrange a 5", "idrange 5",
                "idrange 100  300", "idrange -5 $x", "idrange 1,00 300", "name Sword", "name sword", "name .*sword.*", "name $name", "name $name of", @"name \[.*", "name [Boss", "name ", "name .*鍵", "name ^$", "name Sword|Key",
                "prop weight 0.1", "prop weight 1", "prop weight -1.5", "prop weight -?0", "prop weight .*E.*", "prop nothing 1", "prop weight", "prop disableParamReserve2 [1|2|3]", @"prop disableParamReserve2 \[1\|2\|3\]",
                "prop ID 100", "prop WEIGHT 1", "!prop weight 1", "prop  weight 1", "proprange weight 0.1 1", "proprange weight 0 0.1", "proprange weight -10 0", "proprange weight 0 NaN", "proprange weight -Infinity Infinity",
                "proprange disableParamReserve2 1 2", "proprange nothing 1 2", "proprange weight 1", "proprange weight $half 2", "positive weight", "negative weight", "positive nothing", "negative disableParamReserve2", "positive",
                "propwhere weight modified", "propwhere weight weight", "propwhere weight field_range 0 1", "propwhere ID ID", "propwhere ID modified", "propwhere weight sftype f32", "propwhere weight sftype s32",
                "propwhere weight !modified", "propwhere weight auxmodified other", "propwhere weight auxmodified nobody", "propwhere nothing weight", "propwhere weight", "propwhere weight field_value 0.1",
                "vanillaprop weight 1", "vanillaprop weight .*", "vanillaprop nothing .*", "vanillaproprange weight 0 1", "vanillaproprange weight 0 x", "auxprop other weight 1", "auxprop other weight .*", "auxprop nobody weight .*",
                "auxprop other nothing .*", "!auxprop other weight .*", "auxproprange other weight 0 1", "auxproprange nobody weight 0 1", "auxproprange other weight 0", "semijoin ID EquipMtrlSetParam materialId01 all",
                "semijoin ID EquipMtrlSetParam materialId01 id 100", "semijoin ID Nothing materialId01 all", "semijoin ID EquipMtrlSetParam nothing all", "semijoin nothing EquipMtrlSetParam materialId01 all",
                "semijoin ID EquipMtrlSetParam materialId01 prop nothing 1", "!semijoin ID EquipMtrlSetParam materialId01 prop nothing 1", "semijoin ID EquipMtrlSetParam materialId01", "semijoin Name EquipParamAccessory Name id 100",
                "unique weight", "unique ID", "unique Name", "unique disableParamReserve2", "unique nothing", "unique", "Sword", "sword", "!sword", "100", "(", "modifiedfilter", "modifiedx", "id 100 && name Sword.*", "id 100&&modified",
                "id 100 && && id 200", "&& id 100", "id 300 && prop nothing 1", "id 999 && prop nothing 1", "id 999 && name (", "!", "!!id 100", "id  100", "  id 100  ", "id\t100", "ALL", @"name Sword\", "name a**"
            ]),
            ("EquipMtrlSetParam",
            [
                "propref materialId01 Sword.*", "propref materialId01 sword", "propref materialId01 .*", "propref materialId01 ^$", "propref itemNum01 .*", "propref nothing .*", "propref materialId02 .*", "!propref materialId01 .*", "propref pad_id .*",
                "prop isDisableDispNum01 1", "prop itemNum01 -1", "prop itemNum01 -.*", "unique materialId01", "proprange materialId01 100 200", "modified", "added", "semijoin materialId01 EquipParamAccessory ID name Sword.*"
            ])
        }
        from text in entry.Texts
        select (entry.Param, text);

    private static IEnumerable<(string, int, string)> FieldSearches =>
        from entry in new (string Param, int[] Rows, string[] Texts)[]
        {
            ("EquipParamAccessory", [0, 2, 4],
            [
                "", "ID", "Name", "id", "weight", "WEIGHT", "wei", "!weight", "disableParam.*", "Weight", "field_value 1", "field_value 0.1", "field_value 1.0", "field_value x", "field_value 300", "field_value -1", "field_value",
                "field_value 1,0", "field_range 1 5", "field_range 5 1", "field_range -2 -1", "field_range 0.05 0.5", "field_range 1", "modified", "!modified", "auxmodified other", "auxmodified nobody", "auxmodified", "sftype f32", "sftype F32",
                "sftype s.*", "sftype _.*", "sftype [", "sftype s32 && modified", ".*Id.* && field_range 1 1000", "$name", "weight$", "weight && nothing"
            ]),
            ("ActionButtonParam", [0, 1], ["default_value", "default_value && !field_value 0", "!default_value"]),
            ("EquipMtrlSetParam", [1], ["Name && modified", "modified", "materialId0[12]", "field_value -1", "sftype dummy8"])
        }
        from row in entry.Rows
        from text in entry.Texts
        select (entry.Param, row, text);

    /// <summary>Three versions of the same params. Rows have what their ID and the folder say, so that some differ.</summary>
    private static byte[] Regulation(string folder)
    {
        var files = Params.Select((name, index) =>
        {
            var def = PARAMDEF.XmlDeserialize(Path.Join("Assets", "PARAM", "ER", "Defs", $"{name}.xml"), true);
            var param = new Param(def, false, 11601000)
            {
                Format2D = Param.FormatFlags1.Flag01 | Param.FormatFlags1.LongDataOffset | Param.FormatFlags1.OffsetParamType,
                Format2E = Param.FormatFlags2.UnicodeRowNames | Param.FormatFlags2.Flag02 | Param.FormatFlags2.Flag04,
                ParamdefFormatVersion = 203
            };
            Add(param, name, folder);
            return new BinderFile(Binder.FileFlags.Flag1, index, $"N:/GAME/data/param/{name}.param", param.Write());
        }).ToList();
        var binder = new BND4 { Files = files, Version = "11601000", Compression = DCXType.DCX_ZSTD };
        return SFUtil.EncryptERRegulation(binder, new byte[16]);
    }

    private static void Add(Param param, string name, string folder)
    {
        void Row(int id, string rowName, params (string Field, object Value)[] values)
        {
            var row = new Param.Row(id, rowName, param);
            foreach (var (field, value) in values)
            {
                var column = param[field];
                column.SetValue(row, value is byte[] ? value : Convert.ChangeType(value, column.ValueType, CultureInfo.InvariantCulture));
            }
            param.AddRow(row);
        }
        var (isProject, isOther) = (folder == "project", folder == "other");
        const string bytes = "disableParamReserve2";
        switch (name)
        {
            case "EquipParamAccessory":
                Row(100, "Sword", ("weight", 1), (bytes, new byte[] { 1, 2, 3 }), ("refId", 300), ("sellValue", isOther ? 7 : 5));
                Row(100, isProject ? "Sword of Night" : "Sword", ("weight", 0.1), (bytes, new byte[] { 1, 2, 3 }), ("sellValue", -1));
                Row(200, null, ("weight", isProject ? -1.5 : isOther ? 0.25 : 1), ("refId", 300), ("sellValue", 1));
                Row(300, "[Boss] Key 鍵", ("weight", 0));
                if (isProject)
                    Row(400, "", ("weight", 1e-7), ("sellValue", 300));
                Row(500, "sword (old)", ("weight", isOther ? 3 : -0.0f), (bytes, new byte[] { 0, 0, 9 }));
                if (isOther)
                    Row(600, "Key", ("weight", 1e10));
                Row(-5, "10% up", ("weight", 0.5));
                break;
            case "EquipMtrlSetParam":
                Row(100, "first", ("materialId01", 100), ("itemNum01", 1), ("isDisableDispNum01", 1), ("materialId02", 500));
                Row(200, isProject ? "second" : "2", ("materialId01", isProject ? 300 : 200), ("itemNum01", -1), ("materialId02", -1));
                Row(300, null, ("materialId01", 200), ("itemNum01", 100), ("materialId02", 77));
                Row(400, "fourth", ("materialId01", isOther ? 100 : 12345));
                break;
            default:
                Row(1, "zero");
                Row(2, isProject ? "x" : "y", ("regionType", 1), ("radius", 1.5), ("angle", 180), ("height", 2), ("depth", isProject ? 1 : 0));
                break;
        }
    }

    private sealed record PatternResult(string Pattern, bool IgnoreCase, string Matches);

    private static PatternResult Try(string pattern, bool ignoreCase)
    {
        try
        {
            var regex = new Regex(pattern, ignoreCase ? RegexOptions.IgnoreCase : RegexOptions.None, TimeSpan.FromSeconds(5));
            return new(pattern, ignoreCase, string.Concat(Texts.Select(t => regex.IsMatch(t) ? "1" : "0")));
        }
        catch (ArgumentException)
        {
            return new(pattern, ignoreCase, null);
        }
    }

    private static readonly string[] Texts =
    [
        "", "a", "A", "abc", "ABC", "aa", "aab", "abab", "b", "bcd", "123", "-1", "0.1", "1E-05", "[1|2|3]", "[Boss] Key", "Key 鍵", "Sword (old)", "sword", "Sword of Night +10", "a\n", "a\nb", "a\n\n", "\n", " ", "a b",
        "a-b", "a_b", "<tag>", "a{2}", "a{,3}", "^$", @"C:\x", "aeiou", "xyz", "Ünïcödé", "ß", "É", "é", "٣", "\t", "&&", "a&&b", "--", "~~", "a,b", "100%", "#1", "z]", "K", "\u001b", "\n1", "q!", "\u000112", "J2"
    ];

    private static readonly string[] Patterns =
    [
        "", "a", "^a$", "a$", "^$", "a|b", "^a|b$", "^(a|b)$", "a*", "a+?", "a??", "a{2}", "a{2,}", "a{1,2}?", "a{,3}", "a{", "a{x}", "a{2", "{2}", "a{3,2}", "a**", "a++", "a?+", "a{2}{3}", "a*??", "*a", "+", "|*", "(*a)", "(?:a*)*b",
        "a|", "|", "()", "(", ")", "a)", "(a", "((a)b)", "[", "]", "[]", "[]]", "[^]]", "[^]", "[a", "[a-c]", "[c-a]", "[a-]", "[-a]", "[a-c-e]", "[a-c-[b]]", "[a-z-[aeiou]]", "^[a-z-[aeiou]]+$", "[^a-z-[b]]", "^[^a-c-[A]]$", "[a-z-[a-m-[c]]]",
        "[a-[b]]", "[a-c-[b]x]", "[-[a]]", "[[]", "[[a]", "[[a]]", "[[:alpha:]]", "[a&&b]", "[&&]", "[--]", "[a--b]", "[~~]", "[+--]", @"[\d-z]", @"[a-\d]", @"[\w-]", @"[\]]", @"[\[]", @"[\-a]", @"[\b]", @"[a\-z]", @"[\x41-\x43]", @"[^\d]", @"[\s\S]", @"[\D]", @"[\W]",
        @"\d", @"\D", @"\w", @"\W", @"\s", @"\S", @"^\w+$", @"^\d+$", @"\b", @"\bKey\b", @"\Ba", @"\Aa", @"a\z", @"a\Z", @"\Z", @"\Ga", @"\n", @"\t", @"\e", @"\a", @"\cA", @"\c1", @"\ca2", @"\cJ", @"\x41", @"\x4", @"\x{41}", @"\u0041", @"\u41", @"\0", @"\01", @"\0012",
        @"\101", @"\1", @"\12", @"(a)\1", @"(a)\12", @"(a)(b)\1\2", @"(ab)\1", @"(?<x>a)(b)\1", @"(?<x>a)(b)\2", @"(?<x>a)\k<x>", @"(?'x'a)\k'x'", @"(?<x>a)\k<y>", @"\k<x>", @"\k", @"(a)\2", @"\8", @"\18", @"(a)\k<1>", @"[\1]", @"[\101]", @"[\8]",
        @"\q", @"\_", @"\-", @"\<", @"\>", @"\<tag\>", @"\h", @"\H", @"\K", @"\R", @"\X", @"\Q", @"\E", @"\C", @"\i", @"\g", @"\y", @"\é", @"\ ", @"\#", @"\", @"a\", @"\\", @"C:\\", @"\.", @"0\.1", "0.1", @"\{2\}", @"\[1\|2\|3\]", "[1|2|3]", @"\(old\)", "(old)",
        @"\p{L}", @"\P{L}", @"\p{Lu}", @"^\p{Ll}+$", @"\p{Nd}", @"\p{Letter}", @"\p{Foo}", @"\pL", @"\p{IsGreek}", @"\p", @"\p{L", @"[\p{Lu}]", @"[^\p{L}]", @"\p{^L}",
        "(?:a)b", "(?=a)", "(?=a)ab", "a(?!b)", "(?<=a)b", "(?<!a)b", "(?<=a*)b", "(?<=^|-)b", "(?>a*)b", "(?>a*)a", "(?i)a", "(?-i)a", "(?i:a)b", "a(?i)B", "(a(?i)b)c", "a(?i)b|C", "(?s)a.b", "a.b", "(?m)^b", "(?m)a$", "(?m)^$", "(?x)a b", "(?x)a # c", "(?x) a + b", "(?x)a {2}",
        "(?x)[a b]", "(?n)(a)(b)", @"(?n)(a)\1", @"(?n)(a)(?<x>b)\1", "(?imnsx-imnsx)a", "(?I)a", "(?U)a", "(?u)a", "(?R)a", "(?)", "(?-)", "(?q)a", "(?i", "(?", "(?a)", "(?#x)a", "a(?#x)*", "(?#x", "(?P<x>a)", "(?P=x)", "(?|a|b)", "(?&x)", "(?1)", "(?<>a)", "(?<x", "(?<x>", "(?<x-y>a)", "(?<1>a)", "(?<x>a)(?<x>b)", "(?<é>a)",
        "(a)?(?(1)b|c)", "^(a)?(?(1)b|A)", "(?<x>a)?(?(x)b|c)", "(?(a)ab|b)", "(?(?=a)ab|b)", "(?(1)a)", "(?(x)a|b)", "(?(a)b|c|d)", "(?(?!a)b|ab)", "a(?=b)*", "^*a", "$a", "a$b", "a$\n", "$", "^", "$$", "^^a", @"a\n$", @"\n$", @"a$\n", "(a$)", "a$|b", ".", "^.$", "^..$", "é", "É", "ü", "ß", "k", "鍵", "s", "^[^a]$", "[^a-c]", "[k]", "[É]",
        "<tag>", "a&&b", "#1", "&", "~", "- ", "%", ",", "a-b", "[ -~]", "[!-/]", "1E-05", "^-?1$", "(a+)+$", @"^(\w+\s?)*$", @"(?=.*b)(?=.*a)", @"^(?!.*Boss).*$", @"\u00e9", @"\ud83d", @"[\ud800-\udfff]", "a{0}", "a{0}b", "^a{1,}$", "(?:)*a", "(?:a|b){2}", "(ab){2}", "a{2147483648}"
    ];
}
