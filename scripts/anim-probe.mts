/** Probe animation metadata with the native image executable. */
import { openGame } from "../binary/src/archive/game.ts";
import { runImageCommand } from "./fgimg.mts";

const [directory, query, ...tokens] = process.argv.slice(2);
if (!directory || !query) throw new Error("usage: anim-probe GAME set|members|cycles|ini|exists|files ARG...");
const game = openGame(directory);
try {
    runImageCommand(["probe", directory, game.identity.flavour, query, ...tokens]);
} finally {
    game.close();
}
