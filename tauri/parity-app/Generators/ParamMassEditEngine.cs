using Andre.Formats;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using SoulsFormats.Util;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.ParamEditor;
using StudioCore.Interface;
using System.Globalization;
using System.IO.Compression;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text.RegularExpressions;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.ParamMassEditEngineFixtures;

/// <summary>
/// What mass edit scripts of the C# do in a small Elden Ring project beside its game and another project, with the text of
/// the result; what each operation makes of values of every type; its replacements; and its templates.
/// </summary>
public sealed class ParamMassEditEngine : IFixtureGenerator
{
    public string Crate => "ed-param";

    private const string A = "EquipParamAccessory", M = "EquipMtrlSetParam", S = "ShopLineupParam", G = "GrassTypeParam", P = "MenuPropertyLayoutParam", B = "BuddyParam", W = "SwordArtsParam";
    private const int Old = 10061000, New = 11601000;

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        fixtures.Json("mass_edit_engine/replace.json", new { Texts, Replacements = Replacements.Select(Replace).ToArray() });

        var root = typeof(ParamMassEditEngine).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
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

        var temp = Directory.CreateTempSubdirectory("ParamMassEditEngine").FullName;
        try
        {
            Packed(fixtures, "mass_edit_engine/operations.json", Operations(new(null)));
            Packed(fixtures, "mass_edit_engine/scripts.json", RunAll(temp, [A, M, S, G, P], (New, New, New), Scripts.Concat(BundledScripts.Select(s => ("", Bundled(s))))));
            Packed(fixtures, "mass_edit_engine/versions.json", VersionScripts.Select(v => RunAll(temp, [A, B, W], v.Versions, v.Texts.Select(t => ("param only", t)))).ToArray());
            Packed(fixtures, "mass_edit_engine/templates.json", Templates(temp).ToArray());
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    /// <summary>A crate's fixtures stay under 2 MB, and these repeat themselves a lot.</summary>
    private static void Packed(Fixtures fixtures, string name, object value)
    {
        fixtures.Json(name, value);
        var path = Path.Join(fixtures.Directory, name);
        using var packed = new MemoryStream();
        using (var gzip = new GZipStream(packed, CompressionLevel.SmallestSize, true))
            gzip.Write(File.ReadAllBytes(path));
        File.Delete(path);
        fixtures.Bytes(name + ".gz", packed.ToArray());
    }

    // ---- The project ----

    /// <summary>Runs scripts in a project with these params, beside a game and another project.</summary>
    private static object RunAll(string temp, string[] names, (int Game, int Project, int Other) versions, IEnumerable<(string Context, string Text)> scripts)
    {
        var files = new Dictionary<string, string>();
        foreach (var (folder, version) in new[] { ("game", versions.Game), ("project", versions.Project), ("other", versions.Other) })
        {
            var bytes = Regulation(folder, names, version);
            Directory.CreateDirectory(Path.Join(temp, folder));
            File.WriteAllBytes(Path.Join(temp, folder, "regulation.bin"), bytes);
            files[$"{folder}/regulation.bin"] = Convert.ToBase64String(bytes);
        }
        var view = View(temp);
        return new { Files = files, Scripts = scripts.Select(s => Run(view, s.Context, s.Text)).ToArray() };
    }

    private static ParamEditorView View(string temp)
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
        data.PrimaryBank = new("Primary", project, project.VFS.FS);
        data.VanillaBank = new("Vanilla", project, project.VFS.VanillaFS);
        data.AuxBanks["other"] = new("other", project, Entry("other").VFS.FS);
        foreach (var bank in new[] { data.PrimaryBank, data.VanillaBank, data.AuxBanks["other"] })
            bank.Load().Wait();
        data.RefreshAllParamDiffCaches(true);

        // The windows would draw, so only the parts are made that a script needs
        var screen = (ParamEditorScreen)RuntimeHelpers.GetUninitializedObject(typeof(ParamEditorScreen));
        screen.Project = project;
        screen.ActionManager = new ActionManager();
        screen.ViewHandler = (ParamViewHandler)RuntimeHelpers.GetUninitializedObject(typeof(ParamViewHandler));
        screen.ViewHandler.Project = project;
        screen.ViewHandler.ParamEditorViews = [];
        var view = (ParamEditorView)RuntimeHelpers.GetUninitializedObject(typeof(ParamEditorView));
        view.Project = project;
        view.Editor = screen;
        var edit = view.MassEdit = (MassEdit)RuntimeHelpers.GetUninitializedObject(typeof(MassEdit));
        edit.PSE = new(view);
        edit.RSE = new(view);
        edit.CSE = new(view);
        edit.VSE = new(view);
        edit.PARSE = new ParamAndRowSearchEngine(view, edit);
        edit.GlobalOps = new(view);
        edit.RowOps = new(view);
        edit.FieldOps = new(view);
        edit.OperationArgs = new(view);
        return view;
    }

    /// <summary>What a game, a project and another one have in the same params, with fields of every type that a param of this game has.</summary>
    private static byte[] Regulation(string folder, string[] names, int version)
    {
        var files = names.Select((name, index) =>
        {
            var def = PARAMDEF.XmlDeserialize(Path.Join("Assets", "PARAM", "ER", "Defs", $"{name}.xml"), true);
            var param = new Param(def, false, (ulong)version)
            {
                Format2D = Param.FormatFlags1.Flag01 | Param.FormatFlags1.LongDataOffset | Param.FormatFlags1.OffsetParamType,
                Format2E = Param.FormatFlags2.UnicodeRowNames | Param.FormatFlags2.Flag02 | Param.FormatFlags2.Flag04,
                ParamdefFormatVersion = 203
            };
            Add(param, name, folder);
            return new BinderFile(Binder.FileFlags.Flag1, index, $"N:/GAME/data/param/{name}.param", param.Write());
        }).ToList();
        var binder = new BND4 { Files = files, Version = version.ToString(), Compression = DCXType.DCX_ZSTD };
        return SFUtil.EncryptERRegulation(binder, new byte[16]);
    }

    private static void Add(Param param, string name, string folder)
    {
        void Row(int id, string rowName, params (string Field, object Value)[] values)
        {
            var row = new Param.Row(id, rowName, param);
            foreach (var (field, value) in values)
            {
                // Not every version has every field
                if (param[field] is not { } column)
                    continue;
                column.SetValue(row, value is byte[] ? value : Convert.ChangeType(value, column.ValueType, CultureInfo.InvariantCulture));
            }
            param.AddRow(row);
        }
        var (isProject, isOther) = (folder == "project", folder == "other");
        const string bytes = "disableParamReserve2";
        switch (name)
        {
            case A:
                Row(100, "Sword", ("weight", 1), (bytes, new byte[] { 1, 2, 3 }), ("refId", 300), ("sellValue", isOther ? 7 : 5), ("sortId", 10));
                Row(100, isProject ? "Sword of Night" : "Sword", ("weight", 0.1), (bytes, new byte[] { 1, 2, 3 }), ("sellValue", isProject ? 5 : 6), ("sortId", 30));
                Row(200, "Shield", ("weight", isProject ? -1.5 : isOther ? 0.25 : 1), ("refId", 300), ("sellValue", 1), ("sortId", 20));
                Row(300, "[Boss] Key 鍵", ("weight", 2.5), ("sellValue", -7), ("iconId", 65535), ("shopLv", -300), ("showDialogCondType", 3));
                if (isProject)
                    Row(400, "", ("weight", 1e-7), ("sellValue", int.MaxValue), ("sortId", 20));
                Row(500, "sword (old)", ("weight", isOther ? 3 : 1e10), (bytes, new byte[] { 0, 0, 9 }), ("compTrophySedId", -128));
                if (isOther)
                    Row(600, "Key", ("weight", 7));
                break;
            case M:
                Row(100, "first", ("materialId01", 100), ("itemNum01", 1), ("isDisableDispNum01", 1), ("materialId02", 500));
                Row(200, isProject ? "second" : "2", ("materialId01", isProject ? 300 : 200), ("itemNum01", 127), ("materialId02", -1));
                Row(300, "third", ("materialId01", 200), ("itemNum01", 100), ("materialId02", 77));
                break;
            case S:
                Row(1, "one", ("equipId", 100), ("value", 1000), ("eventFlag_forStock", uint.MaxValue), ("setNum", 1), ("sellQuantity", -1), ("value_Magnification", 0.1));
                Row(2, "two", ("equipId", 200), ("value", isProject ? 2500 : 2000), ("eventFlag_forStock", 7), ("setNum", 65535), ("sellQuantity", 32767), ("value_Magnification", 1.25));
                Row(3, "three", ("equipId", 300), ("value", 999), ("costType", 255), ("value_Magnification", 3));
                Row(4, isProject ? "four" : "4", ("equipId", 100), ("value", 2500));
                break;
            case G:
                Row(1, "grass", ("model0Name", "AEG001"), ("flatTextureName", "grass ü 鍵"), ("lodRange", 3), ("flatSlant", -5), ("baseDensity", 1.5));
                Row(2, "reeds", ("model0Name", isProject ? "AEG002_0123456789" : "AEG002"), ("billboardTextureName", "a.b"));
                break;
            case B:
                Row(1000, "wolf", ("npcParamId", isOther ? 7 : 5), ("x_offset", isProject ? 2 : 1), ("dopingSpEffect_lv0", isOther ? 100 : -1), ("arenaDopingSpEffect_1", 10), ("arenaHostileSpEffect_5", isProject ? 20 : 30));
                Row(2000, "jar", ("npcParamId", 6), ("y_angle", isOther ? 0.5 : 0));
                if (isOther)
                    Row(3000, "knight", ("npcParamId", 8), ("arenaHostileSpEffect_5", 40));
                break;
            case W:
                Row(100, "roar", ("textId", isProject ? 2 : 1), ("useMagicPoint_L1", isOther ? 9 : 4), ("shieldIconType", 3), ("swordArtsTypeNew", isProject ? 300 : 200), ("iconId", 60));
                Row(200, "kick", ("useMagicPoint_L1", isOther ? 8 : 5), ("shieldIconType", 1), ("swordArtsTypeNew", 201));
                break;
            default:
                Row(10, "layout", ("LayoutPath", "Menu/Path"), ("PropertyID", 5));
                Row(20, "other", ("LayoutPath", isOther ? "x" : ""), ("PropertyID", 6), ("HelpTextID", isProject ? 1 : 2));
                break;
        }
    }

    // ---- Scripts ----

    private sealed record Row(int Id, string Name, SortedDictionary<int, string> Fields);

    /// <param name="Params">For each changed param its IDs, when those are others, and then the rows that are new or changed.</param>
    /// <param name="Clipboard">Null when nothing else is copied than before, as with <paramref name="Variables"/>.</param>
    private sealed record Result(string Context, string Script, string Outcome, string Text, Dictionary<string, string[]> Params, string[] Clipboard, string[] Variables);

    private static Result Run(ParamEditorView view, string context, string script)
    {
        var data = view.Project.Handler.ParamData;
        var bank = data.PrimaryBank;
        view.Selection = new ParamSelection(view.Editor, view.Project);
        void Select(string param, params int[] rows)
        {
            view.Selection.SetActiveParam(param);
            foreach (var index in rows)
                view.Selection.AddRowToSelection(bank.Params[param].Rows[index]);
        }
        void Copy(string param, int count)
        {
            bank.ClipboardParam = param;
            bank.ClipboardRows.Clear();
            foreach (var row in bank.Params[param].Rows.Take(count))
                bank.ClipboardRows.Add(new Param.Row(row));
        }
        bank.ClipboardParam = null;
        bank.ClipboardRows.Clear();
        MassParamEdit.massEditVars.Clear();
        switch (context)
        {
            case "":
                Select(A, 3, 1);
                Copy(M, 2);
                MassParamEdit.massEditVars["x"] = 100;
                MassParamEdit.massEditVars["name"] = "Sword";
                MassParamEdit.massEditVars["half"] = 0.5;
                break;
            case "shop":
                Select(S, 0, 2, 1);
                Copy(S, 3);
                break;
            case "param only":
                Select(A);
                break;
        }

        var before = bank.Params.ToDictionary(p => p.Key, p => Rows(p.Value));
        string[] Clipboard() => bank.ClipboardRows.Select(r => Line(Read(r), before[bank.ClipboardParam])).Prepend(bank.ClipboardParam ?? "").ToArray();
        string[] Variables() => MassParamEdit.massEditVars.Select(v => $"{v.Key}:{v.Value.GetType().Name}={v.Value}").ToArray();
        string[] IfOther(string[] now, string[] then) => now.SequenceEqual(then) ? null : now;
        var (copied, defined) = (Clipboard(), Variables());
        view.Selection.SortSelection();
        var (result, child) = new MassParamEditRegex(view).PerformMassEdit(bank, script, view.Selection);
        var changed = bank.Params.Select(p => (Param: p.Key, Lines: Changes(before[p.Key], Rows(p.Value)))).Where(p => p.Lines.Length > 0).ToDictionary(p => p.Param, p => p.Lines);
        var (clipboard, variables) = (IfOther(Clipboard(), copied), IfOther(Variables(), defined));

        if (child != null && child.CanUndo())
            child.UndoAllAction();
        if (bank.Params.Any(p => Changes(before[p.Key], Rows(p.Value)).Length > 0))
            throw new InvalidOperationException($"\"{script}\" wasn't undone");
        return new(context, script, result.Type.ToString(), WithoutTraces(result.Information), changed, clipboard, variables);
    }

    /// <summary>
    /// An exception stands in the messages with its place in the source. Of those the engine throws itself, the message stays;
    /// of others, only the type.
    /// </summary>
    private static string WithoutTraces(string text)
    {
        const string start = @"(?:The type isn't correct: |Can't convert to the correct type: |Unknown error: )?";
        const string trace = @"(?:\r?\n   (?:at |--- )[^\n]*?)+?(?=\r?\n(?!   )|\) \(line \d+\)\.|$)";
        var found = new Regex(start + @"((?:\w+\.)+\w*Exception)(?: \(0x[0-9A-F]+\))?: (.*?)" + trace, RegexOptions.Singleline);
        return found.Replace(text, m => m.Groups[1].Value == "System.Exception" ? m.Groups[2].Value : $"<{m.Groups[1].Value}>");
    }

    private static Row Read(Param.Row row)
    {
        var fields = new SortedDictionary<int, string>();
        var index = 0;
        foreach (var column in row.Columns)
            fields[index++] = $"{column.Def.InternalName}={column.GetValue(row).ToParamEditorString()}";
        return new(row.ID, row.Name ?? "", fields);
    }

    private static Row[] Rows(Param param) => param.Rows.Select(Read).ToArray();

    /// <summary>The row, with the fields in which it differs from the first one with its ID, or else from the first one.</summary>
    private static string Line(Row row, Row[] before)
    {
        var other = before.FirstOrDefault(r => r.Id == row.Id) ?? before[0];
        return string.Join("|", row.Fields.Where(f => other.Fields[f.Key] != f.Value).Select(f => f.Value).Prepend(row.Name).Prepend(row.Id.ToString()));
    }

    private static string[] Changes(Row[] before, Row[] after)
    {
        var lines = new List<string>();
        var ids = string.Join(" ", after.Select(r => r.Id));
        if (ids != string.Join(" ", before.Select(r => r.Id)))
            lines.Add(ids);
        var old = before.Select(r => Line(r, before)).ToHashSet();
        lines.AddRange(after.Select((r, i) => (Index: i, Line: Line(r, before))).Where(r => !old.Contains(r.Line)).Select(r => $"{r.Index}: {r.Line}"));
        return [.. lines];
    }

    private static IEnumerable<(string Context, string Text)> Scripts =>
        from entry in new (string Context, string[] Texts)[]
        {
            ("",
            [
                // Commands and their parts
                "", ";", "  \n ; ;", "## only a comment", "##a;##b;", $"{A}: id 100: weight: = 2", $"{A}: id 100: weight: = 2;", $" {A} : id 100 : weight :  = 2;", $"param {A}: all: sellValue: + 1; ;##c;",
                $"\n{A}: id 200:\n weight:\n = 2;\n{A}: id 300: weight: = 3;", $"{A}", $"{A}:", $"{A}: ", $"{A}: id 100", $"{A}: id 100:", $"{A}: id 100: weight", $"{A}: id 100: weight:", $"{A}: id 100: weight: ", $"{A}: id 100: weight: foo 5",
                $"{A}: id 100: weight: =", $"{A}: id 100: weight: = ", $"{A}: id 100: weight: scale 2", $"{A}: id 100: weight: =5", ": id 100: weight: = 2", $"{A}:: weight: = 2", $"{A}: id 100:: = 2", "foo", "foo: bar", "foo: bar: baz: = 1",
                "selection", "selection:", "selection: weight", "selection: weight:", "selection:: = 1", "vars", "vars:", "vars:+ 1", "vars x: ?", "vars x: +", "vars: + 1", "vars y: + 1", "clear 1", "clear:", "newvar", "newvar a", "newvar a:1:2", "clearvars",
                $"{A}: all: copyN", $"{A}: all: copyN x", $"{A}: all: copyN -1", $"{A}: id 100: copy 5", $"{A}: id 100: copyn 2", $"{A}: all: weight: + 1:2",
                // Texts
                $"{A}: id 200: Name: = \"a b\"", $"{A}: id 200: Name: = \"field weight\"", $"{A}: id 200: Name: = a\\;b\\:c", $"{A}: id 200: Name: = $name", $"{A}: id 200: Name: + $name", $"{A}: id 200: Name: = \"$name\"", $"{A}: id 200: Name: = ",
                $"{A}: id 200: Name: =  two ", $"{A}: id 200: Name: + of Night", $"{A}: id 200: Name: + 5", $"{A}: id 200: Name: prepend Old ", $"{A}: id 200: Name: - 5", $"{A}: id 200: Name: replace Shi:Ki", $"{A}: id 200: Name: replace :x",
                $"{A}: name .*word.*: Name: replacex (\\w)word:$1WORD", $"{A}: id 200: Name: replacex (:x", $"{A}: id 200: Name: = $nothing", $"{A}: name \\[Boss\\\\: x.*: Name: = x", $"{A}: id 100: Name: = x; {A}: id 200: Name: = field ID",
                $"{A}: all && !id 100: Name: = \"A;B\"",
                // Types
                $"{A}: id 300: weight: = 0.1", $"{A}: id 300: weight: = 1e40", $"{A}: id 300: weight: = x", $"{A}: id 300: weight: = 1,000.5", $"{A}: id 300: weight: * 3", $"{A}: id 300: weight: + 0.1", $"{A}: id 300: weight: / 0", $"{A}: id 300: weight: round 0",
                $"{A}: id 300: weight: ceil 0", $"{A}: id 300: weight: floor 0", $"{A}: id 300: weight: = NaN", $"{A}: all: weight: max 1", $"{A}: all: weight: min 1", $"{A}: all: weight: round 1", $"{A}: all: weight: scale 2:1", $"{A}: id 500: weight: + 1",
                $"{A}: id 300: sellValue: / 2", $"{A}: id 300: sellValue: * 0.5", $"{A}: id 300: sellValue: % 4", $"{A}: id 400: sellValue: + 1", $"{A}: id 400: sellValue: = 2147483648", $"{A}: id 300: sellValue: = 1.0", $"{A}: id 300: sellValue: = 1 ",
                $"{A}: id 300: iconId: + 1", $"{A}: id 300: iconId: - 65535", $"{A}: id 300: iconId: - 65536", $"{A}: id 300: shopLv: * 100", $"{A}: id 300: shopLv: * 200", $"{A}: id 500: compTrophySedId: - 1", $"{A}: id 500: compTrophySedId: / 3",
                $"{A}: id 300: showDialogCondType: - 1", $"{A}: id 300: showDialogCondType: = 0", $"{A}: id 300: isDrop: = 1", $"{A}: id 100: disableParamReserve1: = 127", $"{A}: id 100: disableParamReserve2: = [9|8|7]",
                $"{A}: id 100: disableParamReserve2: = [9|8]", $"{A}: id 100: disableParamReserve2: = 9", $"{A}: id 100: disableParamReserve2: = [256|0|0]", $"{A}: id 100: disableParamReserve2: replace 2:20", $"{A}: id 100: disableParamReserve2: + 1",
                $"{A}: id 100: disableParamReserve2: replacex (\\d)\\|(\\d):$2|$1", $"{M}: all: itemNum01: + 1", $"{M}: id 100: itemNum01: + 1", $"{M}: id 100: itemNum0[12]: - 1", $"{M}: all: isDisableDispNum0.: = 1", $"{M}: all: pad_num: = [1|1]",
                $"{S}: all: eventFlag_forStock: - 1", $"{S}: id 1: eventFlag_forStock: + 1", $"{S}: id 2: eventFlag_forStock: - 7.4", $"{S}: all: setNum: max 7", $"{S}: all: value_Magnification: * 10", $"{S}: id 3: costType: + 0.4", $"{S}: id 3: costType: + 0.5",
                $"{G}: all: model0Name: = AEG100", $"{G}: id 2: model0Name: = 0123456789abcdefXYZ", $"{G}: all: flatTextureName: replace ü:y", $"{G}: id 1: flatSlant: * -1", $"{G}: id 1: .*Name: + _x", $"{G}: id 1: lodRange: / 2", $"{P}: all: LayoutPath: + /a",
                $"{P}: id 10: LayoutPath: = 0123456789abcdefXYZ", $"{P}: id 20: LayoutPath: = 日本", $"{P}: all: LayoutPath: replacex ^$:none",
                // ID, Name and several fields
                $"{A}: id 200: ID: = 250", $"{A}: id 200: ID: = 100", $"{A}: id 200: ID: + 0.5", $"{A}: id 200: ID: = x", $"{A}: id 400: ID: * 100000000", $"{A}: all: ID: + 1", $"{A}: id 200: ID: replace 2:3", $"{A}: id 200: Name: = $x", $"{A}: id 200: .*: = 1",
                $"{A}: id 200: sftype s32: = 5", $"{A}: id 200: sftype f32 && weight: = 5", $"{A}: id 200: !modified: = 5", $"{A}: all: modified: = vanilla", $"{A}: all: field_range 5 7: + 1", $"{A}: all: !sftype .* && Name: = x", $"{A}: id 200: field_value 1: + 1",
                // Which rows and params
                $"{A}: modified: sortId: = 1", $"{A}: added: sortId: = 1", $"{A}: selected: sortId: = 1", $"{A}: prop weight 0.1: sortId: = 1", $"{A}: !named: sortId: = 1", $"{A}: id 999: weight: = x", $"{A}: id 999: weight: = vanilla", $"{A}: id 999: nothing: = x",
                "Equip.*: id 100: .*: = 100", "Equip.*: all: weight: + 1", "param .*: all: Name: + !", ".*: id 1.*: Name: = x", "modified: modified: Name: + *", $"{A}: prop nothing 1: weight: = 1", $"{A}: id (: weight: = 1; {A}: id 200: weight: = 1",
                "param .*: prop weight 1: Name: = x", "param .*: prop a 1: Name: = x; param .*: prop b 1: Name: = x; param .*: prop c 1: Name: = x; param .*: prop d 1: Name: = x; param .*: prop e 1: Name: = x; param .*: prop f 1: Name: = x; param .*: prop g 1: Name: = x",
                $"{A}: all: field_value: = 1", $"{A}: auxmodified && !conflicts: weight: = aux other", $"{A}: mergeable: weight: = aux other", $"{A}: all: auxmodified other: = aux other", $"{A}: propwhere weight field_range 0 1: weight: = 0",
                $"{A}: semijoin ID {S} equipId prop value 2500: weight: = 9", $"{A}: unique sellValue: sortId: = 1",
                // Rows that are given
                "selection: weight: + 1", "selection && id 300: weight: + 1", "selection && nothing: weight: + 1", "!selection: ID: + 5", "clipboard: ID: + 5", "clipboard: ID: + 5; clipboard: paste", "clipboard: materialId0[12]: = 7; clipboard && id 100: Name: = x",
                "clipboard: paste", "clipboard: copyN 2", "clipboard: copyN 0", "selection: copy", "selection: copy; clipboard: ID: + 1000; clipboard: paste", "selection: paste", "selection: copy; selection: weight: = 9; clipboard: paste",
                "selection: sortId: = rowIndex", "clipboard: ID: = rowIndex", "clipboard: itemNum01: = 500", "clipboard && prop materialId01 ^300$: copy", "clear; clipboard: paste", "clipboard: isDisableDispNum02: = 1; clipboard: paste", "clipboard: pad_id: = [1|2|3|4|5|6|7|8]",
                // Copies
                $"{A}: id 200: copy", $"{A}: all: copy", $"{A}: id 200: copyN 3", $"{A}: id 200: copy; {A}: id 300: copy", $"{A}: id 200: copy; {A}: id 999: copy", $"{A}: id 200: paste", "param Equip.*: id 100: copy", $"{A}: id 200: copyN 2; clipboard: ID: + rowIndex; clipboard: ID: + 1; clipboard: paste",
                $"{A}: id 200: copyN 2; clipboard: ID: = 100; clipboard: paste", $"{A}: id 100: copy; clipboard: Name: + _new; clipboard: paste", $"{A}: id 200: copyN field sortId", $"{A}: id 200: copy; clear", $"{A}: id 200: copyN $half",
                $"auxparam other {A}: id 600: paste", $"auxparam other {A}: id 600: copy", $"auxparam other {A}: added: paste", $"auxparam other {A}: id 100: paste", $"auxparam other .*: modified && unique ID: paste", "auxparam nobody .*: all: paste",
                $"{A}: id 200: copy; clipboard: ID: = 201; clipboard: weight: = 7; clipboard: paste; {A}: id 201: weight: * 2",
                // Functions
                $"{A}: all: sortId: = self", $"{A}: all: sellValue: + self", $"{A}: id 300: sellValue: = field weight", $"{A}: id 200: weight: = field sellValue", $"{A}: id 200: weight: = field nothing", $"{A}: all: sortId: = field ID", $"{A}: id 200: sellValue: = field Name",
                $"{A}: id 200: refId: = field", $"{A}: id 200: refId: = field a b", $"{A}: id 200: .*: = vanilla", $"{A}: id 200: weight: = vanilla", $"{A}: id 400: weight: = vanilla", $"{A}: id 200: Name: = vanillafield weight", $"{A}: id 200: weight: = vanillafield nothing",
                $"{A}: id 400: weight: = vanillafield weight", $"{A}: id 200: weight: = aux other", $"{A}: id 400: weight: = aux other", $"{A}: id 200: weight: = aux nobody", $"{A}: id 200: sellValue: = auxfield other sortId", $"{A}: id 200: weight: = auxfield other nothing",
                $"{A}: id 200: weight: = auxfield nobody weight", $"{A}: id 400: weight: = auxfield other weight", $"{A}: id 200: weight: = paramlookup {S} 2 value_Magnification", $"{A}: id 200: weight: = paramlookup {S} 9 value", $"{A}: id 200: weight: = paramlookup {S} 2 nothing",
                $"{A}: id 200: Name: = paramlookup {G} 1 flatTextureName", $"{A}: id 200: weight: = paramlookup {S} $x value", $"{A}: id 200: weight: = paramlookup nothing 1 value", $"{A}: id 200: weight: = paramlookup {S} x value",
                $"{A}: id 200: weight: = average weight all", $"{A}: id 200: weight: = average sellValue !id 400", $"{A}: id 200: Name: = average weight id 100", $"{A}: id 200: Name: = average ID all", $"{A}: id 200: weight: = average Name all", $"{A}: id 200: weight: = average disableParamReserve2 all",
                $"{A}: id 200: weight: = average nothing all", $"{A}: id 200: weight: = average weight id 9", $"{A}: id 200: Name: = median weight all", $"{A}: id 200: Name: = median sortId id 100 && all", $"{A}: id 200: Name: = median Name all", $"{A}: id 200: Name: = median ID all",
                $"{A}: id 200: Name: = median nothing all", $"{A}: id 200: Name: = median weight id 9", $"{A}: id 200: Name: = mode sellValue all", $"{A}: id 200: Name: = mode sortId all", $"{A}: id 200: Name: = mode Name all", $"{A}: id 200: Name: = mode nothing all", $"{A}: id 200: Name: = mode weight id 9",
                $"{A}: id 200: Name: = min weight all", $"{A}: id 200: Name: = max weight all", $"{A}: id 200: Name: = min sellValue all", $"{A}: id 200: Name: = max iconId all", $"{A}: id 200: Name: = min nothing all", $"{A}: id 200: Name: = max weight id 9", $"{A}: id 200: Name: = max weight",
                $"{A}: id 200: Name: = max disableParamReserve2 all", $"{G}: id 1: Name: = max model0Name all", $"{G}: id 1: Name: = min model0Name all", $"{G}: id 1: Name: = min flatTextureName all", $"{A}: id 200: Name: = max weight !id 500 && !id 300",
                $"{A}: id 200: weight: = random 1", $"{A}: id 200: weight: = random 2 1", $"{A}: id 200: weight: = random a 1", $"{A}: id 200: weight: = random 1 1", $"{A}: id 200: weight: = randint 2 1", $"{A}: id 200: weight: = randint 1.5 3", $"{A}: id 200: weight: = randFrom {S} equipId id 2",
                $"{A}: id 200: weight: = randFrom nothing equipId id 2", $"{A}: id 200: weight: = randFrom {S} equipId id 9", $"{A}: id 200: Name: = randFrom {G} model0Name id 1", "Equip.*: all: Name: = paramIndex", $"{A}: !id 100: Name: = rowIndex", $"{A}: id 200: sftype s16: = fieldIndex",
                $"{A}: all: sortId: = \"rowIndex\"", $"{A}: id 200: weight: = $half", $"{A}: id 200: weight: = $x", $"{A}: id $x: weight: = 3", $"{A}: id 200: weight: = average weight id $x", $"{A}: id 200: Name: = Self", $"{A}: id 200: Name: = self made", $"{A}: id 200: weight: scale $half:$x",
                $"{A}: id 200: weight: = max weight id 100 && prop sortId 30",
                // Variables
                "newvar a:5", "newvar a:5.0", "newvar a:x y", "newvar a:", "newvar a: 7 ", "newvar x:1", "newvar a:1e3", "newvar a:2147483648", "newvar a:$x", "newvar a:self", "newvar a:rowIndex", "newvar a:field weight", "newvar a:average weight all", "newvar a:vanilla",
                $"newvar a:paramlookup {S} 2 value", "newvar a:max", "newvar a:\"max\"", "newvar $name:3", "newvar a:b\\:c", "vars .*: + 1", "vars x: + 0.5", "vars x: + 0.4", "vars x: = 7", "vars x: = y", "vars half: * 3", "vars name: + _1", "vars name: * 2", "vars x: / 0", "vars half: / 0",
                "vars name: replace S:s; vars name: prepend a ", "vars x|half: scale 2:1", "vars half: round 0", "vars $x: + 1", "vars x: = rowIndex", $"vars half: max paramlookup {S} 2 value_Magnification", "vars (: + 1", "vars x: - $half",
                $"newvar a:200; vars a: + 100; {A}: id $a: weight: = $a; clearvars", $"newvar a:1; {A}: id $b: weight: = 1", "newvar self:1", "newvar my name:1", $"newvar a:weight; {A}: id 200: $a: = 1",
                // One after the other, and failing in between
                $"{A}: id 200: weight: = 5; {A}: prop weight 5: sortId: = 9; {S}: id 1: value: = 1", $"{A}: id 200: weight: = 5; {A}: id 200: weight: = -1.5", $"{A}: id 200: weight: = 5; {A}: id 200: weight: = x; {A}: id 300: weight: = 1", $"{A}: id 200: weight: = 5; foo",
                $"{A}: id 200: weight: = 5; {A}: id 200: weight: = $nothing", $"{A}: id 200: weight: = -1.5; {A}: id 200: weight: = x", $"{A}: id 200: ID: = 450; {A}: id 200: weight: = 1; {A}: id 450: weight: = 1", $"{A}: id 200: weight: = \"{new string('y', 250)}\"",
                $"{A}: id 200: copyN 2; clipboard: ID: + 1; clipboard: paste; {A}: id 201: weight: = 5; {A}: id 201: weight: = x", "param .*: all: Name: = x;\n param .*: all: Name: = x", "selection: weight: = 1;\nselection: weight:\n = x"
            ]),
            ("shop",
            [
                "selection: value: * 2", "selection: value: = field equipId", "selection: value: = rowIndex", "clipboard: value: = average value all", "selection: setNum: + 1", "selection: copyN 2", "clipboard: ID: * 100; clipboard: paste", "clipboard: value: = paramIndex",
                "clipboard: value: = vanilla", "selection: value: = vanilla", "clipboard: ID: = 2; clipboard: paste", $"{S}: all: value: = value", "clipboard && prop value .*0: Name: = x; clipboard: paste", "selection: value: = median value selected"
            ]),
            ("param only", ["selection: weight: = 1", "clipboard: weight: = 1", "clipboard: paste", "selection: copy", "clear", "clearvars", "vars .*: + 1", $"{A}: selected: weight: = 1", ": all: weight: = 1"])
        }
        from text in entry.Texts
        select (entry.Context, text);

    private const string FieldMerge = "Common/FieldMerge.txt", QuickMerge = "Common/QuickMerge.txt";
    private static readonly string[] BundledScripts = [FieldMerge, QuickMerge, "DS2/Remove Names.txt"];

    /// <summary>With params of different game versions. The rows of B are larger in the new one, and in W a field took the place of two others.</summary>
    private static IEnumerable<((int Game, int Project, int Other) Versions, string[] Texts)> VersionScripts =>
    [
        ((New, New, Old),
        [
            Bundled(FieldMerge), Bundled(QuickMerge), $"auxparam other {B}: all: copyN 2", $"auxparam other {B}: added: copy; clipboard: arenaHostileSpEffect_5: = 9; clipboard: paste", $"auxparam other {W}: all: paste",
            $"{B}: id 1000: npcParamId: = aux other", $"{B}: id 1000: arenaHostileSpEffect_5: = aux other", $"{W}: id 100: swordArtsTypeNew: = aux other", $"{W}: id 100: iconId|swordArtsTypeNew|useMagicPoint_L1: + aux other", $"{B}: id 1000: x_offset: = auxfield other arenaHostileSpEffect_5"
        ]),
        ((Old, Old, New), [Bundled(FieldMerge), Bundled(QuickMerge), $"auxparam other {B}: added: copy; clipboard: paste", $"auxparam other {W}: all: paste", $"{W}: id 100: .*: = aux other"]),
        ((Old, New, New), [Bundled(FieldMerge), Bundled(QuickMerge), $"{B}: id 1000: modified: = vanilla", $"{W}: modified: modified: = vanilla", "param .*: modified: modified: = vanilla"])
    ];

    // ---- Operations ----

    private sealed record OperationResult(string Operation, string[] Args, string Results);

    /// <summary>The results are separated by tabs, in the order of the values.</summary>
    private static object Operations(MEValueOperation operations)
    {
        object[] values =
        [
            (sbyte)5, sbyte.MinValue, (byte)0, (byte)7, byte.MaxValue, (short)-300, (short)2, ushort.MaxValue, (ushort)3, int.MaxValue, -7, 0, uint.MaxValue, 5u, 0f, 0.1f, -2.5f, 1e10f, 16777216f, -0f, float.NaN, float.PositiveInfinity,
            0.1, 2.5, -1e300, 1234.5678, 1e16, new byte[] { 1, 2, 3 }, new byte[] { 0 }, "", "abc", "12", "1.50", "a.b|a"
        ];
        var all = (Dictionary<string, (string[], string, Func<object, string[], object>)>)typeof(MEOperation<object, object>).GetField("operations", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(operations);
        string Try(string name, object value, string[] args)
        {
            try
            {
                return all[name].Item3(value, args).ToParamEditorString();
            }
            catch (Exception)
            {
                return "<error>";
            }
        }
        var types = new Dictionary<Type, string> { [typeof(sbyte)] = "s8", [typeof(byte)] = "u8", [typeof(short)] = "s16", [typeof(ushort)] = "u16", [typeof(int)] = "s32", [typeof(uint)] = "u32", [typeof(float)] = "f32", [typeof(double)] = "f64", [typeof(byte[])] = "bytes", [typeof(string)] = "text" };
        return new
        {
            Values = values.Select(v => $"{types[v.GetType()]} {v.ToParamEditorString()}").ToArray(),
            Results = OperationArgs.Select(o => new OperationResult(o.Name, o.Args, string.Join("\t", values.Select(v => Try(o.Name, v, o.Args))))).ToArray()
        };
    }

    private static IEnumerable<(string Name, string[] Args)> OperationArgs =>
        from entry in new (string Name, string[] Args)[]
        {
            ("=", ["5", "-1", "5.0", "2.5", "abc", "", " 7 ", "1e3", "[4|5|6]", "[4]", "300", "NaN", "1,000", "0x5", "+3", "4294967296"]), ("+", ["1", "0.5", "-0.5", "0.49", "abc", "e3", "1,000", "|9]", "1e400", ""]),
            ("-", ["1", "2.5", "-0.1", "x", ""]), ("*", ["2", "0.5", "-1", "1e300", "0.1"]), ("/", ["2", "3", "0", "-0.5", "x"]), ("%", ["3", "2.5", "0", "-2"]), ("scale", ["2:100", "0.5:1", "x:1", "1:x", "-1:0"]),
            ("replace", ["1:2", "a:", ":x", "|:||", "2:9", ".:x", "0:00"]), ("replacex", [@"(\d):$1$1", "a|b:<$0>", "(:x", "[a:x", "^:1", @"\|:", @"(?<n>\d)\D:${n}|", ".*:7"]), ("max", ["10", "-3.5", "x", "NaN", "0.05", "-0"]), ("min", ["10", "-3.5", "x", "NaN", "0.05", "0"]),
            ("round", ["0", "1", "2", "15", "16", "-1", "x"]), ("ceil", ["0", "x"]), ("floor", ["0", ""]), ("prepend", ["1", "a", "-", "", "[0|"])
        }
        from args in entry.Args
        select (entry.Name, args.Split(':'));

    // ---- Replacements ----

    private sealed record Replacement(string Pattern, string With, string[] Results);

    private static readonly string[] Texts = ["", "abc", "abcabc", "a1b22", "Sword of Night +10", "[1|2|3]", "$5", "ünï 鍵", "x\ny\n", "aaa"];

    private static Replacement Replace((string Pattern, string With) entry)
    {
        try
        {
            var regex = new Regex(entry.Pattern);
            return new(entry.Pattern, entry.With, Texts.Select(t => regex.Replace(t, entry.With)).ToArray());
        }
        catch (ArgumentException)
        {
            return new(entry.Pattern, entry.With, null);
        }
    }

    private static readonly (string, string)[] Replacements =
    [
        ("b", "x"), ("b", ""), ("", "-"), ("x*", "-"), ("a*", "-"), ("a*?", "-"), ("^", "<"), ("$", ">"), (@"\b", "|"), ("(?=b)", "_"), ("(?m)^", "> "), ("(?m)$", "."), ("\n", " "), (".", "$0$0"), ("(a)(b)?", "$2$1"), ("(a)(b)?", "[$2]"), ("(a)", "$1$1"), ("(a)", "$10"),
        ("(a)", "${1}0"), ("(a)", "$2"), ("(a)", "$0"), ("(a)", "$00"), ("(a)", "$01"), ("(a)", "${01}"), ("(a)", "$$1"), ("(a)", "$$$1"), ("(a)", "$"), ("(a)", "$$"), ("(a)", "x$"), ("(a)", "$x"), ("(a)", "$ 1"), ("b", "$&$&"), ("b", "<$`>"), ("b", "<$'>"), ("b", "<$+>"),
        ("(a)(b)", "<$+>"), ("(a)(x)?", "<$+>"), ("(?<n>a)(b)", "<$+>"), ("b", "<$_>"), ("(?<n>b)", "${n}${n}"), ("(?<n>b)", "${m}"), ("(?<n>b)", "${n"), ("(?<n>b)", "${}"), ("(?<n>b)", "$n"), ("(?<n>a)(b)", "$1$2"), ("(?<n>a)(b)", "$2$1$n"), ("(?<3>a)(b)", "$3-$1-$2"),
        ("(a)(b)(c)(a)(b)(c)", "$6$5$4"), (@"(\w)(\w)", "$2$1"), (@"(\d+)", "<$1>"), (@"\d", "9$0"), (@"\$(\d)", "€$1"), (@"(?i)SWORD", "Axe"), ("(?<=a)b", "x"), ("a(?!b)", "x"), (@"(\w)\1", "$1"), (@"(a)|b", "[$1]"), ("[1|2]", ""), (@"\[|\]", ""), ("鍵", "Key"), ("ü|ï", "?"),
        ("(", "x"), ("b", "$1"), ("b", "$99999999999"), ("b", "${0}"), ("b", "${ 0}"), ("b", @"\n"), ("b", "\n"), ("(?n)(a)(?<x>b)", "$1$2"), ("(a)", "$1a$1b"), ("a{2}", "<$0>"), (@"\Ga", "x"), (@"\Aa", "x"), ("a|$", "x"), ("(a*)*", "<$1>"), ("(?<0>a)", "x"), ("(?<00>a)", "x")
    ];

    // ---- Templates ----

    private static readonly MassEditToolMenu Menu = (MassEditToolMenu)RuntimeHelpers.GetUninitializedObject(typeof(MassEditToolMenu));

    /// <summary>A script that comes with Smithbox, as the menu fills it in, for the other project here.</summary>
    private static string Bundled(string name) => Menu.GenerateMassedit(new MassEditTemplate(Path.Join("Assets", "Scripts", name), name)).Replace(":mod;", ":other;");

    /// <summary>Files of our own, and with a name those that come with Smithbox.</summary>
    private static IEnumerable<object> Templates(string temp)
    {
        string[] texts =
        [
            "", "##a", "##a\n", "newvar a:1;\nnewvar b:2;\n", "##a\n##b\nnewvar x:1;\n## not in front\nnewvar y:2;\nselection: weight: = $x;", "##a\r\nnewvar x:1:2;;\r\n\r\nclear;", "selection: weight: = 1;", "\n##a\nnewvar a:1;", "newvar a:1\nnewvar  b:2;\n newvar c:3;", "## a\nnewvar a:;\nselection"
        ];
        var scripts = Path.Join("Assets", "Scripts");
        var bundled = Directory.GetFiles(scripts, "*.txt", SearchOption.AllDirectories).Order(StringComparer.Ordinal).Select(f => (Path.GetRelativePath(scripts, f), File.ReadAllText(f)));
        foreach (var (name, text) in texts.Select(t => ("", t)).Concat(bundled))
        {
            var path = Path.Join(temp, "template.txt");
            File.WriteAllText(path, text);
            var template = new MassEditTemplate(path, "template");
            yield return new { Name = name, Text = text, Preamble = template.preamble, Inputs = template.args, Script = Menu.GenerateMassedit(template) };
        }
    }
}
