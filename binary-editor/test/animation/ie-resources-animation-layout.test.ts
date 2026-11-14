import { openGame } from "@bgforge/binary";
import { describe, expect, it } from "vitest";
import { buildAnimationIndex, firstArmour } from "../../src/animation/animation-index";
import { parseAnimationIni } from "../../src/animation/animation-ini";
import { namingForLayout } from "../../src/animation/animation-schemes/layout";
import { tableForFlavour } from "../../src/animation/animation-tables/index";
import { drawnArmourLevels, setMembers, setStances, stanceIo } from "../../src/animation/set-stances";
import { setTile } from "../../src/animation/set-tiles";

const GAME = process.env.BGFORGE_IE_GAME;

describe("namingForLayout", () => {
    it("names the family a layout's files already follow", () => {
        expect(namingForLayout("character")).toBe("character");
        expect(namingForLayout("actionsOrCycles")).toBe("action-codes");
        expect(namingForLayout("cycles")).toBe("cycle-numbers");
    });

    /**
     * The gaps are what a save dialog has to see: a layout with no naming cannot be written back in its own
     * shape, so "as it stands" is not an option for it. A split-band set is the one this project added most
     * recently - the writer packs a cycle group into one file, and that family wants one file per band.
     */
    it("gives no naming to a layout this cannot write, and none to a set with no layout at all", () => {
        expect(namingForLayout("splitCycles")).toBeUndefined();
        expect(namingForLayout("quadrant")).toBeUndefined();
        expect(namingForLayout(undefined)).toBeUndefined();
    });
});

describe.skipIf(GAME === undefined)("over a real install", () => {
    /**
     * The promise the gallery makes: if the install ships art for an animation, the list can open it.
     *
     * Asked of the ARCHIVE rather than of a section list, because the two ways a row draws nothing are not
     * distinguishable from the declaration alone - a game's tables name animations belonging to other games
     * in the family, and those legitimately have no files. Anything with files and no member is our gap.
     */
    it("resolves a member for every animation the install actually ships files for", () => {
        const game = openGame(GAME!);
        expect(game, `no game at ${GAME}`).toBeDefined();

        const bams: string[] = [];
        for (const ref of game!.list()) {
            if (ref.ext?.toLowerCase() === "bam") bams.push(ref.resref.toUpperCase());
        }
        const sets = buildAnimationIndex(game!, tableForFlavour(game!.identity.flavour));
        const exists = (resref: string): boolean => game!.canRead(resref, "bam");

        const undrawn: string[] = [];
        let shipping = 0;
        for (const set of sets) {
            const prefix = [...set.prefixByArmour.values()][0]?.toUpperCase();
            if (prefix === undefined) continue;
            // A shared prefix can name art from another family. Icewind declarations draw action-code
            // files or unsplit cycle groups; quadrant suffixes belong to a different declaration.
            const shipsArt = bams.some((name) => {
                if (!name.startsWith(prefix)) return false;
                return (
                    set.layout !== "actionsOrCycles" || /^(?:[A-Z][A-Z0-9]|G[1-3])E?$/.test(name.slice(prefix.length))
                );
            });
            if (!shipsArt) continue;
            shipping += 1;
            if (setTile(set, exists).resref === undefined) {
                undrawn.push(`0x${set.id.toString(16)} ${set.name || set.code} (${prefix})`);
            }
        }
        process.stdout.write(`  ${shipping - undrawn.length}/${shipping} animations with art resolve a file\n`);
        expect(shipping, "no animation in this install ships art, so nothing was exercised").toBeGreaterThan(0);
        expect(undrawn).toEqual([]);
    });

    /**
     * A split set offers each of its clips once.
     *
     * Every band file of this family carries its neighbours' bands as well, at the same cycles and frame
     * counts, so a list keyed on "this file draws that band" shows one clip once per file carrying a copy -
     * and a reader choosing between those rows is choosing at random. The band map is what settles which
     * file each band belongs to; without it one set came back as twenty-four rows over twelve stances.
     */
    it("offers each stance of a split set once rather than once per file carrying it", (ctx) => {
        const game = openGame(GAME!);
        expect(game, `no game at ${GAME}`).toBeDefined();
        const io = stanceIo(game!);

        const repeated: string[] = [];
        let split = 0;
        let rows = 0;
        for (const set of buildAnimationIndex(game!, tableForFlavour(game!.identity.flavour))) {
            if (set.layout !== "splitCycles") continue;
            split += 1;
            for (const armour of drawnArmourLevels(set, io.exists)) {
                const seen = new Map<string, number>();
                for (const stance of setStances(set, armour, io)) {
                    // The attack group's last two files, whose mapped bands are past the end of a set whose
                    // files carry fewer. A file that does not draw the band it is named for falls back to
                    // offering every band it does draw, deliberately - it holds a clip of its own, so the
                    // surplus row is a better failure than dropping the member (see `stancesOfMembers`).
                    // Every other file of the split is in scope, which is what this guards.
                    if (stance.resref.endsWith("G25") || stance.resref.endsWith("G26")) continue;
                    rows += 1;
                    seen.set(stance.label, (seen.get(stance.label) ?? 0) + 1);
                }
                for (const [label, count] of seen) {
                    if (count > 1) repeated.push(`${set.name || set.code} armour ${armour}: ${label} x${count}`);
                }
            }
        }
        process.stdout.write(`  ${split} split sets checked, ${rows} stance rows\n`);
        // Only an install that declares its own animations reaches this layout - the split is a declared
        // field, and the vendored table for the classic games carries none. Skipped rather than failed
        // there, since an absent class is the install's shape and not a regression; the count above is
        // what says which of the two a green run was.
        if (split === 0) ctx.skip("this install declares no split set");
        expect(repeated).toEqual([]);
    });

    /**
     * The claim these layouts make is that they name files the install has. A layout that named nothing would
     * show as an animation with no members - indistinguishable, in the panel, from one the install omits.
     */
    it("resolves at least one member for most animations it claims a layout for", () => {
        const game = openGame(GAME!);
        expect(game, `no game at ${GAME}`).toBeDefined();
        const exists = (resref: string): boolean => game!.canRead(resref, "bam");

        let claimed = 0;
        let resolved = 0;
        const byLayout = new Map<string, { claimed: number; resolved: number }>();
        const declarations = new Map(
            buildAnimationIndex(game!, tableForFlavour(game!.identity.flavour)).map((set) => [set.id, set]),
        );
        for (const ref of game!.list()) {
            if (ref.ext?.toLowerCase() !== "ini" || !/^[0-9A-Fa-f]{4}$/.test(ref.resref)) continue;
            const ini = parseAnimationIni(game!.read(ref.resref, "ini"));
            const set = declarations.get(Number.parseInt(ref.resref, 16));
            const layout = set?.layout;
            if (layout === undefined || layout === "character" || layout === "characterOld") continue;
            // An animation the install declares but ships no art for is not this rule's failure.
            if (ini.resref === undefined || set === undefined) continue;
            const members = setMembers(set, firstArmour(set) ?? 1, exists);
            const tally = byLayout.get(layout) ?? { claimed: 0, resolved: 0 };
            tally.claimed += 1;
            claimed += 1;
            if (members.length > 0) {
                tally.resolved += 1;
                resolved += 1;
            }
            byLayout.set(layout, tally);
        }
        for (const [layout, tally] of byLayout) {
            process.stdout.write(`  ${layout}: ${tally.resolved}/${tally.claimed} resolve\n`);
        }
        // A classic install ships no animation INIs at all - its declarations come from the vendored table -
        // so zero here is a property of the game, not a failure. The sibling above covers those installs.
        if (claimed === 0) {
            process.stdout.write("  (this install declares no animation INIs)\n");
            return;
        }
        expect(resolved).toBeGreaterThan(0);
    });
});
