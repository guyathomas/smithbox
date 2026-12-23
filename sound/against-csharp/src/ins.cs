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
