using System.Text;

namespace Smithbox.Parity.MsbTables;

public static class Names
{
    private static readonly HashSet<string> Keywords = ["type", "loop", "move", "ref", "in", "use", "box", "final", "match", "self"];

    /// <summary>EntityGroupIDs becomes entity_group_ids, NPCParamID npc_param_id, Unk1C unk1c and UnkT0C unk_t0c.</summary>
    public static string Snake(string name)
    {
        var text = name.Replace("IDs", "Ids").Replace("GParam", "Gparam").Replace("_", "");
        if (name.Contains('_'))
            return string.Join("_", name.Split('_', StringSplitOptions.RemoveEmptyEntries).Select(Snake));

        var result = new StringBuilder();
        for (var i = 0; i < text.Length; i++)
        {
            var c = text[i];
            var afterLower = i > 0 && char.IsLower(text[i - 1]);
            var beforeLower = i + 1 < text.Length && char.IsLower(text[i + 1]);
            if (char.IsUpper(c) && i > 0 && (afterLower || beforeLower))
                result.Append('_');
            result.Append(char.ToLowerInvariant(c));
        }
        var snake = result.ToString();
        return Keywords.Contains(snake) ? snake + "_" : snake;
    }

    public static string Quote(string text) => "\"" + text.Replace("\\", "\\\\").Replace("\"", "\\\"") + "\"";
}
