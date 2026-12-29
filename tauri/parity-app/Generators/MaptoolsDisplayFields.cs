using System.Text.Json;
using SoulsFormats;
using StudioCore.Editors.MapEditor;
using Fields = StudioCore.Editors.MapEditor.DisplayGroupFields;

namespace Smithbox.Parity;

/// <summary>Loader choices for a real MSBE collision, including the separately stored display bit.</summary>
public sealed class MaptoolsDisplayFields : IFixtureGenerator
{
    public string Crate => "ed-maptools";

    public void Generate(Fixtures fixtures)
    {
        var cases = new List<object>();
        for (int n = 0; n < 24; n++)
        {
            var part = new MSBE.Part.Collision();
            var data = part.DisplayDataStruct;
            data.UseAltGroups = (byte)(n % 3);
            data.NoAltGroupMerge = (byte)(n / 3 % 2);
            part.DisplayGroupStruct.Condition = (n * 13) % 256;
            for (int i = 0; i < 8; i++)
            {
                data.DisplayGroups[i] = 0x12345678u ^ (uint)(n + i);
                data.DrawGroups[i] = 0x0000aaaa;
                data.AltDisplayGroups[i] = 0xfedcba98u ^ (uint)(n * i);
                data.AltDisplayGroupsMask[i] = 0xf0f00f0f;
                part.DisplayGroupStruct.DispGroups[i] = 1u << i;
            }
            var mode = (DisplayGroupLoaderMode)(n / 6);
            var (a,b) = Fields.GroupArrays(part,true);
            var (draw,display) = Fields.ApplyLoader(part,true,a,b,mode) ?? (a,b);
            cases.Add(new { n, draw, display, hidden = Fields.ZeroGroupsHidden(part,mode), ground = Fields.GroundMask(part,draw,display) });
        }
        fixtures.Json("display/fields.json", cases);
        var list = new DisplayGroupPresetList
        {
            Presets = [new() { Name = "Door", Groups = [1, 0, 125, 0x80000001] },
                       new() { Name = "地下", Groups = [uint.MaxValue, 2, 3, 4] }],
            LastUsed = "地下"
        };
        fixtures.Bytes("display/presets.json", JsonSerializer.SerializeToUtf8Bytes(list));
    }
}
