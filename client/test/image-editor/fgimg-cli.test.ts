import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { describe, expect, it } from "vitest";
import { SPAWN_TIMEOUT_MS } from "@bgforge/shared/spawn-timeout.ts";
import {
    exportPngDirectory,
    parseBamV1,
    decodeBamV2,
    readBamV2Structure,
    serializeBamV2,
    convertToRgba,
    type Animation,
} from "@bgforge/binary-editor/image";
import { createAnimationIndexResolver, drawnArmourLevels, setMembers } from "@bgforge/binary-editor/animation";
import { openGame } from "../../../binary/src/archive/game.ts";
import { ImageDocumentModel } from "../../src/image-editor/document-model.ts";
import { buildSetExport } from "../../src/image-editor/set-export.ts";

const root = path.resolve(import.meta.dirname, "../../..");
const binary = process.env.BGFORGE_FGIMG ?? path.join(root, "target/debug/fgimg");
const outputRoot = path.resolve(process.env.BGFORGE_IMAGE_TEST_OUTPUT ?? path.join(root, "tmp"));

function compare(bytes: Uint8Array, animation: Animation, pages: ReadonlyMap<string, Uint8Array> = new Map()): void {
    fs.mkdirSync(outputRoot, { recursive: true });
    const scratch = fs.mkdtempSync(path.join(outputRoot, "G-editor-parity-"));
    try {
        const input = path.join(scratch, "input");
        fs.writeFileSync(input, bytes);
        for (const [name, content] of pages) fs.writeFileSync(path.join(scratch, name), content);
        const output = path.join(scratch, "directory");
        execFileSync(binary, ["export", input, output, "--json"], { stdio: "pipe", timeout: SPAWN_TIMEOUT_MS });
        const expected = exportPngDirectory(animation);
        equalFiles(output, expected);
    } finally {
        fs.rmSync(scratch, { recursive: true });
    }
}

function equalFiles(output: string, expected: ReadonlyMap<string, Uint8Array>): void {
    const actual = fs
        .readdirSync(output, { recursive: true, withFileTypes: true })
        .filter((entry) => entry.isFile())
        .map((entry) => path.relative(output, path.join(entry.parentPath, entry.name)).split(path.sep).join("/"))
        .sort();
    expect(actual).toEqual([...expected.keys()].sort());
    for (const [name, content] of expected)
        expect(Buffer.compare(fs.readFileSync(path.join(output, name)), Buffer.from(content)), name).toBe(0);
}

function fixture(relative: string): Uint8Array {
    return Buffer.from(fs.readFileSync(path.join(root, relative), "utf8").replaceAll(/\s/g, ""), "hex");
}

describe.skipIf(!fs.existsSync(binary))("fgimg editor interchange parity", () => {
    it("writes byte-identical FRM manifests and PNGs", () => {
        const bytes = fixture("crates/image-fallout/tests/fixtures/aliased-tail.frm.hex");
        const animation = ImageDocumentModel.fromBytes(bytes, "input.frm").resolvedAnimation();
        if (!animation) throw new Error("FRM editor model did not resolve an indexed animation");
        compare(bytes, animation);
    });
    it("writes byte-identical BAM and BAMC manifests and PNGs", () => {
        for (const file of ["raw-rle.bam.hex", "stored.bamc.hex"]) {
            const bytes = fixture(`crates/image-ie/tests/fixtures/${file}`);
            compare(bytes, parseBamV1(bytes));
        }
    });
    it("writes byte-identical BAM v2 manifests and RGBA PNGs", () => {
        const source = fixture("crates/image-ie/tests/fixtures/raw-rle.bam.hex");
        const encoded = serializeBamV2(convertToRgba(parseBamV1(source)), { basePage: 4200 });
        const pages = new Map(
            encoded.pages.map((page) => [`MOS${String(page.page).padStart(4, "0")}.PVRZ`, page.bytes]),
        );
        const animation = decodeBamV2(encoded.bam, (page) => pages.get(`MOS${String(page).padStart(4, "0")}.PVRZ`));
        compare(encoded.bam, animation, pages);
    });
    it("writes the editor's exact set manifest, member paths and PNG bytes", () => {
        fs.mkdirSync(outputRoot, { recursive: true });
        const scratch = fs.mkdtempSync(path.join(outputRoot, "G-set-parity-"));
        try {
            fs.writeFileSync(
                path.join(scratch, "chitin.key"),
                fixture("crates/fgimg-cli/tests/fixtures/empty.key.hex"),
            );
            const overrides = path.join(scratch, "override");
            fs.mkdirSync(overrides);
            fs.writeFileSync(path.join(overrides, "ANIMATE.IDS"), "0xF123 TEST\n");
            fs.writeFileSync(
                path.join(overrides, "F123.INI"),
                "[general]\nanimation_type=F000\n[monster_icewind]\nresref=TEST\n",
            );
            const bytes = fixture("crates/image-ie/tests/fixtures/raw-rle.bam.hex");
            for (const suffix of ["G1", "G2", "G11", "G12", "G13", "G14", "G15", "G21", "G22", "G23", "G24", "G25"])
                fs.writeFileSync(path.join(overrides, `TEST${suffix}.BAM`), bytes);
            const output = path.join(scratch, "export");
            execFileSync(binary, ["export-set", scratch, "bgee", "F123", output, "--json"], {
                stdio: "pipe",
                timeout: SPAWN_TIMEOUT_MS,
            });
            const game = openGame(scratch);
            if (!game) throw new Error("Synthetic IE game did not open");
            const index = createAnimationIndexResolver({
                gameAt: () => ({ ...game, identity: { ...game.identity, flavour: "bgee" } }),
            })(scratch);
            const set = index?.find((s) => s.id === 0xf123);
            if (!set) throw new Error("Synthetic animation id was not declared");
            const members = drawnArmourLevels(set, (name) => game.canRead(name, "bam")).flatMap((armour) =>
                [
                    ...new Set(
                        setMembers(set, armour, (name) => game.canRead(name, "bam")).flatMap((member) => member.parts),
                    ),
                ].map((resref) => ({
                    resref,
                    armour,
                    model: ImageDocumentModel.fromBytes(game.read(resref, "bam"), `${resref}.bam`),
                })),
            );
            const plan = buildSetExport({
                members,
                target: "png-directory",
                destDir: output,
                source: { id: set.id, title: set.name, flavour: "bgee" },
            });
            equalFiles(
                output,
                new Map(
                    plan.writes.map((write) => [
                        path.relative(output, write.path).split(path.sep).join("/"),
                        write.bytes,
                    ]),
                ),
            );
        } finally {
            fs.rmSync(scratch, { recursive: true });
        }
    });
});

describe.skipIf(!fs.existsSync(binary) || !process.env.BGFORGE_IE_GAME)("fgimg install editor parity", () => {
    it("writes the editor's exact directory bytes for every installed BAM", () => {
        const gameDir = process.env.BGFORGE_IE_GAME;
        if (!gameDir) throw new Error("BGFORGE_IE_GAME is required");
        const game = openGame(gameDir);
        if (!game) throw new Error("IE game did not open");
        const resources = game.list().filter((r) => r.ext?.toLowerCase() === "bam");
        expect(resources.length).toBeGreaterThan(0);
        fs.mkdirSync(outputRoot, { recursive: true });
        const progress = path.join(outputRoot, "G-editor-install-progress.log");
        fs.writeFileSync(progress, `${resources.length} BAM resources\n`);
        let passed = 0;
        const failures: string[] = [];
        for (const [index, resource] of resources.entries()) {
            try {
                const bytes = game.read(resource.resref, "bam");
                if (Buffer.from(bytes.subarray(0, 8)).toString("ascii") === "BAM V2  ") {
                    const pages = new Map(
                        readBamV2Structure(bytes).requiredPages.map((page) => {
                            const name = `MOS${String(page).padStart(4, "0")}`;
                            return [`${name}.PVRZ`, game.read(name, "pvrz")] as const;
                        }),
                    );
                    const animation = decodeBamV2(bytes, (page) =>
                        pages.get(`MOS${String(page).padStart(4, "0")}.PVRZ`),
                    );
                    compare(bytes, animation, pages);
                } else compare(bytes, parseBamV1(bytes));
                passed++;
            } catch (error) {
                failures.push(`${resource.resref}: ${String(error)}`);
            }
            if ((index + 1) % 100 === 0)
                fs.appendFileSync(
                    progress,
                    `${index + 1}/${resources.length}; passed=${passed}; failures=${failures.length}\n`,
                );
        }
        console.log(`BAM editor parity: ${passed}/${resources.length}; failures: ${failures.length}`);
        expect(failures).toEqual([]);
    }, 1800000);
});
