namespace Smithbox.Parity.MsbTables;

/// <summary>A step of a layout. Reading and writing are parsed into the same steps, then compared.</summary>
public sealed class Op
{
    /// <summary>The step in the layout macro, such as <c>fields(part_name)</c>.</summary>
    public string Text;

    /// <summary>What the step does to the file. A step in the reader and one in the writer belong together when these are equal.</summary>
    public string Key;

    public List<Op> Body;

    /// <summary>The constants joined into one step.</summary>
    public List<Op> Parts;

    /// <summary>The C# it comes from.</summary>
    public string Source;

    /// <summary>Not recognised: it needs a hook.</summary>
    public bool Unknown;

    /// <summary>Only moves the writer, so the reader has no counterpart.</summary>
    public bool WriteOnly;

    /// <summary>The value and size of a constant.</summary>
    public (string Type, string Value, byte[] Bytes)? Const;

    /// <summary>The integer type of a value the reader ignores.</summary>
    public string Ignored;

    /// <summary>The offset an <c>offset</c> or <c>at</c> step is about, and what decides whether there is one.</summary>
    public string Label, Condition;

    /// <summary>The same in the reader, if it is another.</summary>
    public string ReadCondition;

    public static Op Of(string text, string source, string key = null) => new() { Text = text, Key = key ?? text, Source = source };

    public static Op UnknownOf(string source) => new() { Text = "?", Key = "?" + source, Source = source, Unknown = true };

    public bool Is(string name) => Text.StartsWith(name + "(");
}
