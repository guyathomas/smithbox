
    #region Hand-made projects, for what was found by reading

    private static readonly Dictionary<string, string[][]> Scripts = new();

    private static byte[] Patch(byte[] data, string chunk, int at, int value)
    {
        var copy = (byte[])data.Clone();
        int pos = 0;
        while (Encoding.ASCII.GetString(copy, pos, 4) != chunk) pos += 8 + BitConverter.ToInt32(copy, pos + 4);
        BitConverter.GetBytes(value).CopyTo(copy, pos + 8 + at);
        return copy;
    }

    private IEnumerable<Case> Hand()
    {
        byte[] W(int size, int samples = 96000) => Wem(0xFFFF, 48000, 2, samples, size);
        Case Make(string name, ProjectType game, Dictionary<string, byte[]> files, int rounds = 0, string[] searches = null, (long, int?)[] finds = null, params string[] notes)
            => new(name, game, files, searches ?? [], finds ?? [], rounds, notes.ToList());
        var info = BanksInfo(("cs_main", ["Play_s000806100"]));

        // One media number twice in the index of a bank
        {
            var bank = Bank(135, [(11, W(100)), (11, W(300)), (12, W(50))], [new(1000, 11, 0, 0), new(1001, 12, 0, 0)], [], [("Play_s000806100", [1000u])]);
            yield return Make("w9001", ProjectType.ER, new() { ["game/cs_main.bnk"] = bank, [Info] = info }, 0, null, null, "media 11 twice in DIDX");
        }
        // A sound that is partly behind the end of the file, and one that is wholly
        {
            var bank = Bank(135, [(11, W(100)), (12, W(50))], [new(1000, 11, 0, 0), new(1001, 12, 0, 0)], [], [("Play_s000806100", [1000u])]);
            yield return Make("w9002", ProjectType.ER, new() { ["game/cs_main.bnk"] = Patch(bank, "DIDX", 20, 100000), [Info] = info }, 0, null, null, "size of media 12 too large");
            yield return Make("w9003", ProjectType.ER, new() { ["game/cs_main.bnk"] = Patch(bank, "DIDX", 16, 100000), [Info] = info }, 0, null, null, "offset of media 12 too large");
        }
        // Two sounds, one for a language, with the same streamed file
        {
            var game = W(400);
            var own = W(900);
            byte[] B(byte[] start, int size) => Bank(135, [(500, start[..120])], [new(1000, 500, 2, 0, 0x00040001, size)], [], [("Play_s000806100", [1000u])]);
            Scripts["w9004"] = [["revert|/cs_main.bnk|0", "revert|/enus/cs_c3208.bnk|0"]];
            yield return Make("w9004", ProjectType.ER, new()
            {
                ["game/cs_main.bnk"] = B(game, game.Length), ["game/enus/cs_c3208.bnk"] = B(game, game.Length), ["game/wem/50/500.wem"] = game,
                ["project/sd/cs_main.bnk"] = B(own, own.Length), ["project/sd/enus/cs_c3208.bnk"] = B(own, own.Length), ["project/wem/50/500.wem"] = own, [Info] = info
            }, 1, null, null, "one streamed file for two languages");
        }
        // The bank is changed by another program after it was opened: the sound isn't in it any more
        {
            var with = Bank(135, [(11, W(100)), (12, W(50))], [new(1000, 11, 0, 0), new(1001, 12, 0, 0)], [], [("Play_s000806100", [1000u])]);
            var without = Bank(135, [(12, W(50))], [new(1001, 12, 0, 0)], [], [("Play_s000806100", [1001u])]);
            var ownWith = Bank(135, [(11, W(500)), (12, W(50))], [new(1000, 11, 0, 0), new(1001, 12, 0, 0)], [], [("Play_s000806100", [1000u])]);
            Scripts["w9005"] = [[$"write|project/sd/cs_main.bnk|{Convert.ToBase64String(without)}", "revert|/cs_main.bnk|0"]];
            yield return Make("w9005", ProjectType.ER, new() { ["game/cs_main.bnk"] = with, ["project/sd/cs_main.bnk"] = ownWith, [Info] = info }, 1, null, null, "the project's bank loses the sound while it is open");
        }
        // The same event in three shared projects
        {
            byte[] Shared(string bank, string ev) => Fev([bank], [new($"/def", ("a.wav", 0, 0))], (ev, [0]));
            yield return Make("f9006", ProjectType.BB, new()
            {
                ["game/sound/sprj_c1000.fsb"] = Fsb5(("a", 9, 1, 100)), ["game/sound/sprj_c1010.fsb"] = Fsb5(("a", 9, 1, 100)),
                ["project/sound/sprj_a.fev"] = Shared("sprj_c1000", "c100000001"), ["project/sound/sprj_b.fev"] = Shared("sprj_c1010", "c100000002"), ["project/sound/sprj_c.fev"] = Shared("sprj_c1000", "c100000002"),
            }, 0, ["100000002", "c1"], [(100000002, null)], "c100000002 in two shared projects");
        }
        // An event with the number 0
        {
            yield return Make("f9007", ProjectType.BB, new() { ["game/sound/sprj_c1000.fsb"] = Fsb5(("c000000000", 9, 1, 100)), ["game/sound/sprj_c1000.fev"] = Fev(["sprj_c1000"], [new("/def", ("c000000000.wav", 0, 0))], ("c000000000", [0])) },
                0, ["0", "c000000000"], [(0, null), (0, 1), (-1, null)], "an event with the number 0");
        }
        // A capital letter
        {
            yield return Make("f9008", ProjectType.BB, new() { ["game/sound/sprj_c1000.fsb"] = Fsb5(("C100000001", 9, 1, 100)), ["game/sound/sprj_c1000.fev"] = Fev(["sprj_c1000"], [new("/def", ("C100000001.wav", 0, 0))], ("C100000001", [0]), ("c100000002", [0])) },
                0, ["100000001", "c1"], [(100000001, null)], "C100000001 as the name of an event");
        }
        // Dark Souls II: two banks of one name in a binder
        {
            yield return Make("f9009", ProjectType.DS2S, new() { ["game/sound/frpg2_c1000.bnd"] = Binder4(DCX.Type.None, ("a\\frpg2_c1000.fsb", Fsb5(("one", 9, 1, 100))), ("b\\frpg2_c1000.fsb", Fsb5(("two", 9, 2, 200), ("three", 9, 2, 200)))) },
                0, [], [], "two .fsb of one name");
        }
        // A sound that two banks have whole, though it is streamed as well. The project's version is shorter than the game's
        {
            var (game, own) = (W(900), W(400));
            byte[] B(byte[] wem) => Bank(135, [(500, wem)], [new(1000, 500, 1, 0, 0x00040001, wem.Length)], [], [("Play_s000806100", [1000u])]);
            Scripts["w9011"] = [["revert|/cs_main.bnk|0"]];
            yield return Make("w9011", ProjectType.ER, new()
            {
                ["game/cs_main.bnk"] = B(game), ["game/cs_smain.bnk"] = B(game), ["game/wem/50/500.wem"] = game,
                ["project/sd/cs_main.bnk"] = B(own), ["project/sd/cs_smain.bnk"] = B(own), ["project/wem/50/500.wem"] = own, [Info] = info
            }, 1, null, null, "whole in two banks and streamed");
        }
        // Event names with two banks for all languages in several folders and a wem whose folder has the name of a language
        {
            var streamed = Bank(135, [], [new(1000, 500, 1, 0)], [], [("Play_s000806100", [1000u])]);
            yield return Make("w9010", ProjectType.ER, new()
            {
                ["game/enus/cs_c3208.bnk"] = streamed, ["game/cs_main.bnk"] = streamed, ["project/ja/vc100.bnk"] = streamed, ["project/JA/wem/50/500.wem"] = W(100), ["project/frfr/500.wem"] = W(200), ["project/mod/500.wem"] = W(300), [Info] = info
            }, 0, null, null, "streamed file by language");
        }
    }

    #endregion
