namespace Smithbox.Parity.MsbTables;

/// <summary>A place the layout macro can't describe, with the C# to port by hand.</summary>
public sealed record Hook(string Name, string Type, string Read, string Write);

/// <summary>Makes one list of steps out of what the reader and the writer do. Whatever doesn't match becomes a hook.</summary>
public sealed class Merge(string place, string typeName, List<Hook> hooks, Action<string> report, Action<string> use)
{
    private int _count;

    public List<Op> Run(List<Op> read, List<Op> write)
    {
        read = [.. read.Where(op => op.Text != "")];
        write = [.. write.Where(op => op.Text != "")];
        Label(read, write);
        return Sequence(read, write);
    }

    /// <summary>Names the offsets as the writer does: the reader's are only variables.</summary>
    private void Label(List<Op> read, List<Op> write)
    {
        // An offset the writer writes as a plain number is a field
        for (var i = 0; i < read.Count; i++)
            if (read[i].Is("offset") && write.FirstOrDefault(op => op.Key == $"f:{read[i].Label}:8" || op.Key == $"f:{read[i].Label}:4") is { } plain)
                read[i] = plain;
        var (a, b) = (read.Where(op => op.Is("offset")).ToList(), write.Where(op => op.Is("offset")).ToList());
        if (a.Count != b.Count)
            report($"the reader has {a.Count} offsets, the writer {b.Count}");
        var labels = new Dictionary<string, string>();
        foreach (var (reader, writer) in a.Zip(b))
            labels[reader.Label] = Short(writer.Label);
        foreach (var op in read.Where(op => op.Label != null && !op.Label.StartsWith("item:")))
            op.Label = labels.GetValueOrDefault(op.Label, Short(op.Label));
        foreach (var op in write.Where(op => op.Label != null && !op.Label.StartsWith("item:")))
            op.Label = Short(op.Label);
        foreach (var op in read.Concat(write).Where(op => op.Is("at")))
            op.Key = $"at({op.Label})";
    }

    private static string Short(string label)
    {
        var name = Names.Snake(label).Replace("_offset", "").Replace("offset", "");
        return name == "" ? "offset" : char.IsDigit(name[0]) ? "offset" + name : name;
    }

    private List<Op> Sequence(List<Op> read, List<Op> write)
    {
        // The jumps say where they go, so their order in the file is the writer's
        if (read.Any(op => op.Is("at")) || write.Any(op => op.Is("at")))
            return Jumps(read, write);
        return Zip(read, write) ?? Zip(Runs(read), Runs(write)) ?? Common(read, write);
    }

    private List<Op> Jumps(List<Op> read, List<Op> write)
    {
        var first = write.FindIndex(op => op.Is("at"));
        var firstRead = read.FindIndex(op => op.Is("at"));
        if (first < 0 || firstRead < 0)
            return Common(read, write);
        var result = Sequence(read[..firstRead], write[..first]);
        var blocks = read[firstRead..].ToList();
        for (var i = first; i < write.Count; i++)
        {
            var op = write[i];
            if (!op.Is("at"))
            {
                // Between two jumps, where the writer pads
                result.AddRange(op.WriteOnly ? [op] : Common([], [op]));
                continue;
            }
            var counterpart = blocks.FirstOrDefault(b => b.Key == op.Key);
            if (counterpart == null)
            {
                result.AddRange(Common([], [op]));
                continue;
            }
            blocks.Remove(counterpart);
            var condition = op.Condition;
            if (condition != counterpart.Condition && !System.Text.RegularExpressions.Regex.IsMatch(counterpart.Condition ?? "", @"^(\w+ && )?\w+ != 0L?$"))
                report($"the reader and writer have different conditions for {op.Label}: {counterpart.Condition}, {condition}");
            result.Add(new Op { Text = "at", Label = op.Label, Condition = condition, ReadCondition = counterpart.Condition, Body = Sequence(counterpart.Body, op.Body), Source = op.Source });
        }
        if (blocks.Count > 0)
            result.AddRange(Common(blocks, []));

        // What decides whether an offset is there also comes with the checks of the reader
        foreach (var op in result.Where(op => op.Is("offset")))
        {
            var at = result.FirstOrDefault(o => o.Text == "at" && o.Label == op.Label);
            if (at == null)
                report($"nothing is written at the offset {op.Label}");
            else if (op.Condition != null && (at.Condition ?? "") != op.Condition)
                report($"the offset {op.Label} is checked with {op.Condition}, but written with {at.Condition}");
        }
        return result;
    }

    /// <summary>One step of the reader for each of the writer's, padding aside.</summary>
    private List<Op> Zip(List<Op> read, List<Op> write)
    {
        var result = new List<Op>();
        var i = 0;
        foreach (var op in write)
        {
            if (op.WriteOnly)
            {
                result.Add(op);
                continue;
            }
            if (i == read.Count || Pair(read[i], op) is not { } pair)
                return null;
            result.Add(pair);
            i++;
        }
        return i == read.Count ? result : null;
    }

    private Op Pair(Op read, Op write)
    {
        if (read.Unknown || write.Unknown)
            return null;
        if (read.Is("offset") && write.Is("offset"))
            return new Op { Text = $"offset({write.Label})", Label = write.Label, Condition = read.Condition, Source = read.Source };
        if (read.Body != null || write.Body != null)
        {
            if (read.Key != write.Key || read.Is("at"))
                return null;
            return new Op { Text = read.Text, Body = Sequence(read.Body, write.Body), Source = read.Source };
        }
        if (read.Ignored != null)
        {
            if (write.Is("id") || write.Is("kind"))
                return write;
            if (write.Const is { } value && Size(read.Ignored) == value.Bytes.Length && value.Value != null)
                return read.Is("any_of")
                    ? new Op { Text = $"{read.Text}, {value.Value})", Source = read.Source }
                    : new Op { Text = $"ignored({value.Type}: {value.Value})", Source = read.Source };
            return null;
        }
        // Shown, but numbered again when written
        if (read.Is("fields") && write.Is("id"))
            return Op.Of($"shown_{write.Text[..^1]}, {read.Text[7..]}", read.Source);
        if (read.Key != write.Key)
            return null;
        if (write.Is("own_id") || write.Is("raw_name") || write.Is("refs") || write.Is("refs_in"))
            return write;
        if (read.Text != write.Text && !write.Is("fields") && !write.Is("item") && !write.Is("cast"))
            report($"{read.Text} is written as {write.Text}");
        return read;
    }

    private static int Size(string rust) => rust switch { "i8" or "u8" or "bool" => 1, "i16" or "u16" => 2, "i64" or "u64" or "f64" => 8, "varint" => 0, _ => 4 };

    private static IEnumerable<string> Lines(Op op) => [op.Source, .. (op.Body ?? []).SelectMany(Lines)];

    /// <summary>Joins constants in a row, which the reader and the writer may divide differently.</summary>
    private static List<Op> Runs(List<Op> ops)
    {
        var result = new List<Op>();
        foreach (var op in ops)
        {
            if (op.Const is { } constant && result.Count > 0 && result[^1].Const is { } last)
                result[^1] = new Op
                {
                    Text = "run",
                    Key = result[^1].Key + op.Key[2..],
                    Const = ("run", null, [.. last.Bytes, .. constant.Bytes]),
                    Body = null,
                    Source = result[^1].Source + "; " + op.Source,
                    Parts = [.. result[^1].Parts ?? [result[^1]], op],
                };
            else
                result.Add(op);
        }
        return result;
    }

    /// <summary>Keeps the steps both have in the same order, and makes hooks of what is between them.</summary>
    private List<Op> Common(List<Op> read, List<Op> write)
    {
        var lengths = new int[read.Count + 1, write.Count + 1];
        bool Same(int i, int j) => !read[i].Unknown && !write[j].Unknown && read[i].Key == write[j].Key && !read[i].Is("at") && read[i].Key != "?";
        for (var i = read.Count - 1; i >= 0; i--)
            for (var j = write.Count - 1; j >= 0; j--)
                lengths[i, j] = Same(i, j) ? lengths[i + 1, j + 1] + 1 : Math.Max(lengths[i + 1, j], lengths[i, j + 1]);

        var result = new List<Op>();
        List<Op> gapRead = [], gapWrite = [];
        void Gap()
        {
            if (gapRead.Count == 0 && gapWrite.Count == 0)
                return;
            if (Zip(gapRead, gapWrite) is { } pairs)
                result.AddRange(pairs);
            else if (gapRead.Count == 0 && gapWrite.All(op => op.Is("fields") && op.Key.StartsWith("f:")))
            {
                foreach (var name in gapWrite.Select(op => op.Key.Split(':')[1]))
                {
                    report($"the reader leaves out {name}, so the C# moves what follows it each time it saves. It is read here");
                    use(name);
                }
                result.AddRange(gapWrite);
            }
            else
            {
                var name = _count++ == 0 ? place : $"{place}_{_count}";
                hooks.Add(new Hook(name, typeName, string.Join("\n", gapRead.SelectMany(Lines)), string.Join("\n", gapWrite.SelectMany(Lines))));
                result.Add(new Op { Text = $"hook({name})" });
            }
            gapRead = [];
            gapWrite = [];
        }

        int r = 0, w = 0;
        while (r < read.Count || w < write.Count)
        {
            if (r < read.Count && w < write.Count && Same(r, w))
            {
                Gap();
                result.Add(Pair(read[r++], write[w++]));
            }
            else if (w == write.Count || (r < read.Count && lengths[r + 1, w] >= lengths[r, w + 1]))
                gapRead.Add(read[r++]);
            else
                gapWrite.Add(write[w++]);
        }
        Gap();
        return result;
    }
}
