/** Component 5, "Remove bonus merchants": the area scripts no longer spawn Joluv and Deidre. */

import type { Component } from "./lib.ts";

const SPAWNS = [
    {
        who: "Joluv",
        script: "ar0406",
        block: `IF
\tGlobal("wmSpawnJoluv","GLOBAL",0)
\t!Exists("walmart1")
THEN
\tRESPONSE #100
\t\tCreateCreature("wmart1",[1337.1751],4)
\t\tSetGlobal("wmSpawnJoluv","GLOBAL",1)
END
`,
    },
    {
        who: "Deidre",
        script: "ar0702",
        block: `IF
\tGlobal("wmSpawnDeidre","GLOBAL",0)
THEN
\tRESPONSE #100
\t\tCreateCreature("wmart2",[498.456],12)
\t\tSetGlobal("wmSpawnDeidre","GLOBAL",1)
END
`,
    },
];

const removeBonus: Component = (_game, _vars, host) => {
    let bcs = 0;
    for (const { who, script, block } of SPAWNS) {
        if (host.replaceScriptBlock(script, block, "")) bcs++;
        // Another mod may have changed the block already: UA reports it and goes on.
        else console.error(`ua: ${who} not found`);
    }
    return { counts: { bcs } };
};
export default removeBonus;
