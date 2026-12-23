using System.Collections;
using System.ComponentModel.DataAnnotations;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization.Metadata;
using StudioCore.Application;
using StudioCore.Editors.Viewport;
using StudioCore.Interface;
using StudioCore.Keybinds;
using Veldrid;

namespace Smithbox.Parity.CoreSettings;

/// <summary>
/// The settings, colours and bindings with their defaults, as Rust tables in sb-settings/src/settings, and the files the
/// C# application writes.
/// </summary>
public sealed class CoreSettings : IFixtureGenerator
{
    public string Crate => "sb-settings";

    private const string Header = "// Written by parity-app/Generators/CoreSettings.cs from the C# classes. Don't edit it.\n\n";

    private static readonly JsonSerializerOptions Json = (JsonSerializerOptions)typeof(CFG).Assembly
        .GetType("StudioCore.Application.ProjectJsonSerializerContext")
        .GetProperty("Default", BindingFlags.Public | BindingFlags.Static).GetValue(null)
        .GetType().GetProperty("Options").GetValue(typeof(CFG).Assembly
            .GetType("StudioCore.Application.ProjectJsonSerializerContext")
            .GetProperty("Default", BindingFlags.Public | BindingFlags.Static).GetValue(null));

    private Fixtures _fixtures;

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        _fixtures = fixtures;

        Source("sections.rs", new SettingsSource().Write());
        Source("colors.rs", Colors());
        Source("bindings.rs", Bindings());
        Source("escapes.rs", Escapes());

        Configuration();
        Interface();
        Keybindings();
        Dialect();
        Formats();
        Texts();
        Text("startup/default.json", JsonSerializer.Serialize(new Startup(), Json));
    }

    private void Source(string name, string text) => Text($"../../src/settings/{name}", text);

    private void Text(string name, string text)
        => _fixtures.Bytes(name.StartsWith("..") ? name : $"settings/{name}", Encoding.UTF8.GetBytes(text));

    private static string Quote(string text) => text == null ? "\"\"" : JsonSerializer.Serialize(text,
        new JsonSerializerOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping });

    ///------------------------------------------------------------
    /// Rust tables
    ///------------------------------------------------------------
    private static string Colors()
    {
        var text = new StringBuilder(Header);
        text.Append("/// Every colour of `UI.cs` with its default, in the order of the file.\n");
        text.Append("pub const DEFAULTS: &[(&str, [f32; 4])] = &[\n");

        foreach (var member in Json.GetTypeInfo(typeof(UI)).Properties)
        {
            var color = (Vector4)member.Get(UI.Default);
            text.Append($"    (\"{member.Name}\", [{Float(color.X)}, {Float(color.Y)}, {Float(color.Z)}, {Float(color.W)}]),\n");
        }

        return text.Append("];\n").ToString();
    }

    private static string Float(float value)
    {
        var text = value.ToString("R");
        return text.Contains('.') || text.Contains('E') ? text : text + ".0";
    }

    private static string Bindings()
    {
        DefaultKeyBindings.CreateDefaultBindings();
        DefaultMouseBindings.CreateDefaultBindings();

        var text = new StringBuilder(Header);
        text.Append("use super::{actions, Binding};\n\n");

        text.Append("actions! {\n    /// `InputCategory`, with the localization key of its name.\n    categories {\n");
        foreach (var category in Enum.GetValues<InputCategory>())
            text.Append($"        {category} {Quote(Display(category).Name)},\n");
        text.Append("    }\n");

        // In the order of the files, which is the one they are bound in. An action without a default is retired
        text.Append("    /// `KeybindID`. Retired actions, which have no default, are left out.\n    KeybindId {\n");
        foreach (var (id, bindings) in InputManager._defaultBindings.Entries)
            Action(text, id, KeybindMetadata.Category[id], ObsoleteKeybinds.Keybinds.Contains(id),
                bindings.Select(b => ((int)b.Key, b.Ctrl, b.Shift, b.Alt)));

        text.Append("    }\n    /// `MousebindID`\n    MousebindId {\n");
        foreach (var (id, bindings) in InputManager._defaultMouseBindings.Entries)
            Action(text, id, MousebindMetadata.Category[id], false, bindings.Select(b => ((int)b.Key, b.Ctrl, b.Shift, b.Alt)));

        return text.Append("    }\n}\n").ToString();
    }

    private static DisplayAttribute Display(Enum value)
        => value.GetType().GetField(value.ToString()).GetCustomAttribute<DisplayAttribute>();

    private static void Action(StringBuilder text, Enum id, InputCategory category, bool hidden,
        IEnumerable<(int Key, bool Ctrl, bool Shift, bool Alt)> bindings)
    {
        var display = Display(id);
        var list = string.Join(", ", bindings.Select(b =>
            $"Binding::new({b.Key}, {Lower(b.Ctrl)}, {Lower(b.Shift)}, {Lower(b.Alt)})"));
        text.Append($"        {id} {category} {Quote(display.Name)} {Quote(display.Description)} {Lower(hidden)} [{list}],\n");
    }

    private static string Lower(bool value) => value ? "true" : "false";

    private static string Escapes()
    {
        var text = new StringBuilder(Header);
        text.Append("/// First and last of the characters from U+0080 to U+FFFF that `UnsafeRelaxedJsonEscaping` escapes. It escapes all\n");
        text.Append("/// above these.\n");
        text.Append("pub const RELAXED: &[(u16, u16)] = &[\n");
        var start = -1;

        for (var i = 0x80; i <= 0x10000; i++)
        {
            var escaped = i <= 0xFFFF && !char.IsSurrogate((char)i) && Escaped(((char)i).ToString());

            if (escaped && start < 0)
                start = i;

            if (!escaped && start >= 0)
            {
                text.Append($"    (0x{start:X4}, 0x{i - 1:X4}),\n");
                start = -1;
            }
        }

        for (var i = 0x10000; i <= 0x10FFFF; i++)
        {
            if (!Escaped(char.ConvertFromUtf32(i)))
                throw new Exception($"U+{i:X} isn't escaped");
        }

        return text.Append("];\n").ToString();
    }

    private static bool Escaped(string text) => JavaScriptEncoder.UnsafeRelaxedJsonEscaping.Encode(text) != text;

    ///------------------------------------------------------------
    /// Files
    ///------------------------------------------------------------
    private void Configuration()
    {
        Text("configuration/default.json", CFG.ToJson(new CFG()));

        // Every setting different from its default
        var changed = new CFG();
        changed.Param_Export_Delimiter = "\t<é>";
        var number = 0;
        foreach (var section in typeof(CFG).GetFields().Where(f => typeof(ICfgSection).IsAssignableFrom(f.FieldType)))
        {
            var target = section.GetValue(changed);
            foreach (var member in Json.GetTypeInfo(section.FieldType).Properties)
                member.Set(target, Change(member.Get(target), member.PropertyType, ref number));
        }
        Text("configuration/changed.json", CFG.ToJson(changed));

        // Written by the C# application, but with settings this version doesn't know, and in another order
        var known = JsonNode.Parse(CFG.ToJson(changed))!.AsObject();
        var mixed = new JsonObject();
        mixed["Future_Number"] = JsonNode.Parse("1.50e+3");
        mixed["Future_Large"] = JsonNode.Parse("123456789012345678901234567890");
        foreach (var (key, value) in known.Reverse().ToList())
        {
            known.Remove(key);
            mixed[key] = value;
        }
        mixed["Future_Text"] = "ü 😀 \u2028 \"<&>'`+\" \\ \u007f \t";
        mixed["Future_ü"] = JsonNode.Parse("""{ "a": [], "b": {}, "c": [1, [null, true], { "d": 0.10 }] }""");
        Rewritten("unknown", mixed.ToJsonString(Json));

        Rewritten("grids", """
            {
              "MapEditor_DisplayPrimaryGrid": true,
              "MapEditor_PrimaryGrid_Size": 42,
              "MapEditor_PrimaryGrid_SectionSize": 2.5,
              "MapEditor_PrimaryGrid_Color": { "X": 0.25, "Z": 1 },
              "MapEditor_PrimaryGrid_Position_X": 1,
              "MapEditor_PrimaryGrid_Rotation_Y": 45.5,
              "MapEditor_SecondaryGrid_Configure_ApplyPosition_X": false,
              "MapEditor_SecondaryGrid_Configure_ApplyRotation_Z": false,
              "MapEditor_SecondaryGrid_Configure_RootAxis": 2,
              "MapEditor_TertiaryGrid_Configure_RootAxis": 9,
              "MapEditor_TertiaryGrid_Size": 1.5,
              "ModelEditor_DisplaySecondaryGrid": true,
              "ModelEditor_PrimaryGrid_Size": 7,
              "ModelEditor_PrimaryGrid_Configure_ApplyPosition_X": false
            }
            """);
        Rewritten("clamped", """{ "Interface_UI_Scale": 0, "Interface_Font_Size": 100, "Param_Export_Delimiter": "|" }""");
    }

    /// <summary>A file and what the C# application makes of it: loaded, corrected as CFG.Load does, and saved</summary>
    private void Rewritten(string name, string json)
    {
        json = json.ReplaceLineEndings("\n");
        Text($"configuration/{name}.json", json);
        CFG.Current = CFG.FromJson(json);
        ViewportGridSettingsMigration.Migrate(CFG.Current, json);
        typeof(CFG).GetMethod("ClampInterfaceScale", BindingFlags.NonPublic | BindingFlags.Static).Invoke(null, null);
        Text($"configuration/{name}.saved.json", CFG.ToJson(CFG.Current));
    }

    private static object Change(object value, Type type, ref int number)
    {
        number++;
        if (type == typeof(bool)) return !(bool)value;
        if (type == typeof(int)) return (int)value + number;
        if (type == typeof(uint)) return (uint)value + (uint)number;
        if (type == typeof(float)) return (float)value + number / 7f;
        if (type == typeof(string)) return $"C:\\Mods\\{number}\\Größe \"{value}\"";
        if (type == typeof(Vector3)) return (Vector3)value + new Vector3(number / 3f, 1e-7f, 1e10f);
        if (type == typeof(Vector4)) return (Vector4)value + new Vector4(number / 3f, 1e-7f, 1e10f, 1);
        if (type.IsEnum) return Enum.ToObject(type, Convert.ToInt32(value) + 1);
        if (value is IDictionary or IList)
        {
            var types = type.GetGenericArguments();
            for (var i = 0; i < 2; i++)
            {
                var item = Change(Empty(types[^1]), types[^1], ref number);
                if (value is IDictionary map) map[$"key {i} é"] = item;
                else ((IList)value).Add(item);
            }
            return value;
        }

        if (!type.IsClass) throw new Exception($"{type} would stay as it is");
        foreach (var member in Json.GetTypeInfo(type).Properties)
            member.Set(value, Change(member.Get(value), member.PropertyType, ref number));
        return value;
    }

    private static object Empty(Type type) => type == typeof(string) ? "" : Activator.CreateInstance(type);

    private void Interface()
    {
        Text("interface/default.json", JsonSerializer.Serialize(new UI(), Json));

        var changed = new UI();
        var number = 0;
        foreach (var member in Json.GetTypeInfo(typeof(UI)).Properties)
            member.Set(changed, Change(member.Get(changed), member.PropertyType, ref number));
        Text("interface/changed.json", JsonSerializer.Serialize(changed, Json));

        Migrated("no-vanilla", """
            {
              "ImGui_PrimaryChanged_Text": { "X": 0.1, "Y": 0.2, "Z": 0.3, "W": 1 },
              "ImGui_AuxAdded_Text": { "X": 0.4, "Y": 0.5, "Z": 0.6 }
            }
            """);
        Migrated("map-vanilla", """
            {
              "ImGui_PrimaryChanged_Text": { "X": 0.1, "Y": 0.2, "Z": 0.3, "W": 1 },
              "ImGui_MapEditor_VanillaModified_Text": { "X": 0.7, "Y": 0.8, "Z": 0.9, "W": 1 },
              "ImGui_MapEditor_VanillaAdded_Text": { "X": 0.6, "Y": 0.5, "Z": 0.4, "W": 0.5 }
            }
            """);

        foreach (var file in Directory.GetFiles(Path.Join(Assets(), "Themes")).Order(StringComparer.Ordinal))
            Digest(Path.GetFileNameWithoutExtension(file), JsonSerializer.Serialize(Load(File.ReadAllText(file)), Json));
        _fixtures.Json("settings/interface/themes.json", _digests);
    }

    private readonly SortedDictionary<string, string> _digests = new(StringComparer.Ordinal);

    private void Digest(string name, string text)
        => _digests[name] = Hash(text);

    /// <summary>FNV-1a, which the test can do without a library</summary>
    private static string Hash(string text)
        => Encoding.UTF8.GetBytes(text).Aggregate(0xCBF29CE484222325UL, (hash, b) => (hash ^ b) * 0x100000001B3UL).ToString("X16");

    private static UI Load(string json)
    {
        var ui = (UI)JsonSerializer.Deserialize(json, Json.GetTypeInfo(typeof(UI)));
        typeof(UI).GetMethod("MigrateVanillaColours", BindingFlags.NonPublic | BindingFlags.Static).Invoke(null, [ui, json]);
        return ui;
    }

    private void Migrated(string name, string json)
    {
        json = json.ReplaceLineEndings("\n");
        Text($"interface/{name}.json", json);
        Text($"interface/{name}.saved.json", JsonSerializer.Serialize(Load(json), Json));
    }

    private void Keybindings()
    {
        Text("keybinds/default.json", JsonSerializer.Serialize(InputManager._defaultBindings, Json));
        Text("mousebinds/default.json", JsonSerializer.Serialize(InputManager._defaultMouseBindings, Json));

        var keys = new KeybindStore();
        var number = 0;
        foreach (var (id, _) in InputManager._defaultBindings.Entries)
        {
            number++;
            keys.Entries[id] = Enumerable.Range(0, number % 3).Select(i => new InputManager.KeyBinding
            {
                Key = (Key)((number * 7 + i) % 131), Ctrl = number % 2 == 0, Shift = number % 5 == 0, Alt = i == 1
            }).ToList();
        }
        Text("keybinds/changed.json", JsonSerializer.Serialize(keys, Json));

        var mouse = new MousebindStore();
        foreach (var (id, _) in InputManager._defaultMouseBindings.Entries)
            mouse.Entries[id] = [new() { Key = MouseButton.Button2, Shift = true }, new() { Key = MouseButton.None }];
        Text("mousebinds/changed.json", JsonSerializer.Serialize(mouse, Json));

        _fixtures.Json("settings/keybinds/keys.json", Enumerable.Range(0, 133).Select(i => ((Key)i).ToString()));
        _fixtures.Json("settings/mousebinds/buttons.json",
            Enumerable.Range(0, 14).Append(99).ToDictionary(i => i.ToString(), i => ((MouseButton)i).ToString()));
    }

    ///------------------------------------------------------------
    /// JSON and text
    ///------------------------------------------------------------
    private void Dialect()
    {
        var relaxed = new JsonSerializerOptions { WriteIndented = true, Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };
        var strict = new JsonSerializerOptions { WriteIndented = true };
        var strings = new List<string>();
        for (var i = 0; i < 0x180; i += 16)
            strings.Add(string.Concat(Enumerable.Range(i, 16).Select(c => (char)c)));
        strings.AddRange(["", "日本語 にほんご", "😀 𠮷", "\u2028\u2029\u00a0\u200b\ufeff\ufffd", "</script>", "a\r\nb"]);

        var random = new Random(1);
        var singles = new List<float> { 0, -0f, 1, -1, 0.1f, 1e8f, 123456789, 1e9f, 1e10f, 1e-4f, 1e-5f, 12345.678f, float.MaxValue, float.Epsilon };
        var doubles = new List<double> { 0, -0d, 1, 0.1, 1e14, 1e15, 1e16, 1e17, 1e18, 123456789012345678, 1e-4, 1e-5, double.MaxValue, double.Epsilon };
        for (var i = 0; i < 300; i++)
        {
            var single = BitConverter.Int32BitsToSingle(random.Next(int.MinValue, int.MaxValue));
            if (float.IsFinite(single)) singles.Add(single);
            singles.Add(random.Next(-100000, 100000) / 1000f);
            var wide = BitConverter.Int64BitsToDouble(random.NextInt64(long.MinValue, long.MaxValue));
            if (double.IsFinite(wide)) doubles.Add(wide);
        }

        Text("json/strings.default.json", JsonSerializer.Serialize(strings, strict));
        Text("json/strings.relaxed.json", JsonSerializer.Serialize(strings, relaxed));
        Text("json/singles.json", JsonSerializer.Serialize(singles, strict));
        Text("json/doubles.json", JsonSerializer.Serialize(doubles, strict));
        _fixtures.Json("settings/json/single-bits.json", singles.Select(BitConverter.SingleToUInt32Bits));
    }

    private void Formats()
    {
        var lines = new List<object>();
        void Add(string kind, object value, string text, string format)
            => lines.Add(new { kind, value = text, format, expected = string.Format("<{0" + format + "}>", value) });

        string[] real = ["", ":0", ":0.0", ":0.00", ":0.##", ":0.###", ":F0", ":F1", ":F2", ":F3", ",12:F2", ",-8"];
        double[] values = [0, 1, -1, 0.125, 0.375, 2.5, 3.5, -2.5, 0.005, 1.005, 1234.5678, -0.001, -0.004, 99.995, 0.045, 1e10, 123456789.987654321, 1e-9];
        foreach (var format in real)
        foreach (var value in values)
        {
            Add("double", value, value.ToString("R"), format);
            Add("single", (float)value, value.ToString("R"), format);
        }

        foreach (var format in new[] { "", ":D4", ":D6", ":X", ":X2", ":x8", ":0", ":0.00", ":0.##", ":F1", ",6:D4" })
        foreach (var value in new[] { 0, 7, -7, 255, 123456, -123456789, int.MinValue })
            Add("int", value, value.ToString(), format);

        _fixtures.Json("settings/localization/formats.json", lines);
        object[] args = ["a", 5];
        _fixtures.Json("settings/localization/templates.json", new[] { "{0}{1}{0}", "{{{0}}}", "{{0}} }}{{", "{1,4}|{0,-4}|", "no {0 }" }
            .Select(t => new { template = t, expected = string.Format(t, args) }));
    }

    /// <summary>Every text the application finds for a key, in each language</summary>
    private void Texts()
    {
        var folder = Path.Join(Assets(), "Localization");
        var files = new SortedDictionary<string, object>();
        var context = typeof(LOC).Assembly.GetType("StudioCore.Interface.LOCSerializerContext");
        var options = (JsonSerializerOptions)context.GetProperty("Options")
            .GetValue(context.GetProperty("Default", BindingFlags.Public | BindingFlags.Static).GetValue(null));

        foreach (var language in new[] { "English", "Chinese" })
        {
            // As on Windows, where a folder lists its files by name
            var texts = new SortedDictionary<string, string>(StringComparer.Ordinal);
            var conflicts = 0;
            foreach (var file in Directory.GetFiles(Path.Join(folder, language)).OrderBy(Path.GetFileName, StringComparer.OrdinalIgnoreCase))
            {
                var entries = (LocalizationEntry)JsonSerializer.Deserialize(File.ReadAllText(file), options.GetTypeInfo(typeof(LocalizationEntry)));
                foreach (var entry in entries.Entries)
                {
                    if (!texts.TryAdd(entry.Key, entry.Text) && texts[entry.Key] != entry.Text)
                        conflicts++;
                }
            }

            var all = string.Concat(texts.Select(t => $"{t.Key}\0{t.Value}\0"));
            files[language] = new { count = texts.Count, conflicts, hash = Hash(all) };
        }
        _fixtures.Json("settings/localization/texts.json", files);
    }

    private static string Assets()
    {
        var project = typeof(Fixtures).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        return Path.GetFullPath(Path.Join(project, "..", "..", "src", "Smithbox.Data", "Assets"));
    }

    ///------------------------------------------------------------
    /// The settings as Rust
    ///------------------------------------------------------------
    private sealed class SettingsSource
    {
        private readonly SortedDictionary<string, string> _types = new(StringComparer.Ordinal);

        public string Write()
        {
            var sections = new StringBuilder();
            foreach (var section in typeof(CFG).GetFields().Where(f => typeof(ICfgSection).IsAssignableFrom(f.FieldType)))
            {
                var defaults = section.GetValue(CFG.Default);
                sections.Append($"    /// `CFG.Current.{section.Name}`\n");
                sections.Append($"    {Snake(section.Name)}: {section.FieldType.Name} {{\n");
                foreach (var member in Json.GetTypeInfo(section.FieldType).Properties)
                    sections.Append($"        {member.Name}: {Type(member.PropertyType)} = {Value(member.Get(defaults), member.PropertyType)},\n");
                sections.Append("    }\n");
            }

            return Header + "use indexmap::IndexMap;\n\nuse super::types::*;\nuse super::{enums, os_path, sections, structs};\n\n"
                + "sections! {\n" + sections + "}\n\n" + string.Join("\n", _types.Values);
        }

        private static string Snake(string name)
            => string.Concat(name.Select((c, i) => char.IsUpper(c) && i > 0 ? "_" + char.ToLower(c) : char.ToLower(c).ToString()));

        private string Type(Type type)
        {
            if (type == typeof(bool)) return "bool";
            if (type == typeof(int)) return "i32";
            if (type == typeof(uint)) return "u32";
            if (type == typeof(float)) return "f32";
            if (type == typeof(string)) return "String";
            if (type == typeof(Vector3) || type == typeof(Vector4)) return type.Name;
            if (type.IsGenericType)
            {
                var arguments = type.GetGenericArguments();
                if (type.GetGenericTypeDefinition() == typeof(List<>)) return $"Vec<{Type(arguments[0])}>";
                if (type.GetGenericTypeDefinition() == typeof(Dictionary<,>)) return $"IndexMap<{Type(arguments[0])}, {Type(arguments[1])}>";
            }
            if (type.IsEnum) AddEnum(type);
            else if (type.IsClass && type.Namespace.StartsWith("StudioCore")) AddStruct(type);
            else throw new Exception($"No Rust type for {type}");
            return type.Name;
        }

        private void AddEnum(Type type)
        {
            if (_types.ContainsKey(type.Name)) return;
            var number = Enum.GetUnderlyingType(type) == typeof(int) ? "i32" : Enum.GetUnderlyingType(type) == typeof(uint) ? "u32"
                : throw new Exception($"{type} isn't an int");
            var text = new StringBuilder($"enums! {{\n    {type.Name}: {number} {{\n");
            foreach (var name in Enum.GetNames(type))
                text.Append($"        {name} = {Convert.ToInt64(Enum.Parse(type, name))},\n");
            _types[type.Name] = text.Append("    }\n}\n").ToString();
        }

        private void AddStruct(Type type)
        {
            if (_types.ContainsKey(type.Name)) return;
            _types[type.Name] = "";
            var defaults = Activator.CreateInstance(type);
            var text = new StringBuilder($"structs! {{\n    {type.Name} {{\n");
            foreach (var member in Json.GetTypeInfo(type).Properties)
                text.Append($"        {member.Name}: {Type(member.PropertyType)} = {Value(member.Get(defaults), member.PropertyType)},\n");
            _types[type.Name] = text.Append("    }\n}\n").ToString();
        }

        private string Value(object value, Type type)
        {
            switch (value)
            {
                case null when type == typeof(string): return "String::new()";
                case bool b: return Lower(b);
                case int or uint: return value.ToString();
                case float f: return Float(f);
                case string s when s == "": return "String::new()";
                case string s when s.StartsWith("Assets"): return $"os_path({Quote(s)})";
                case string s: return $"{Quote(s)}.to_owned()";
                case Vector3 v: return $"Vector3::new({Float(v.X)}, {Float(v.Y)}, {Float(v.Z)})";
                case Enum when Enum.IsDefined(type, value): return $"{type.Name}::{value}";
                case Enum: return $"{type.Name}({Convert.ToInt64(value)})";
                case IDictionary { Count: 0 }: return "IndexMap::new()";
                case IList { Count: 0 }: return "Vec::new()";
                case IList list: return $"vec![{string.Join(", ", list.Cast<object>().Select(i => Value(i, i.GetType())))}]";
            }

            // Only what differs from the type's own defaults
            var defaults = Activator.CreateInstance(type);
            var fields = Json.GetTypeInfo(type).Properties
                .Select(m => (m.Name, Text: Value(m.Get(value), m.PropertyType), Default: Value(m.Get(defaults), m.PropertyType)))
                .Where(m => m.Text != m.Default)
                .Select(m => $"{m.Name}: {m.Text}")
                .ToList();
            var rest = fields.Count < Json.GetTypeInfo(type).Properties.Count ? ", ..Default::default()" : "";
            return fields.Count == 0 ? $"{type.Name}::default()" : $"{type.Name} {{ {string.Join(", ", fields)}{rest} }}";
        }
    }
}
