import fs from "node:fs";
import path from "node:path";
import { expect, it } from "vitest";
import { td, tbafWithSourceMap } from "../src/index";
import { td as reference } from "./frozen-reference";
import { REPO_ROOT } from "./repo-root";

const packages = [
    { name: "root-only package export", specifier: "values/private", manifest: { exports: "./value.ts" } },
    {
        name: "neutral import condition",
        specifier: "values",
        manifest: { exports: { ".": { node: "./wrong.ts", import: "./value.ts", default: "./wrong.ts" } } },
    },
    {
        name: "first matching default condition",
        specifier: "values",
        manifest: { exports: { ".": { default: "./value.ts", import: "./wrong.ts" } } },
    },
    {
        name: "specific package pattern",
        specifier: "values/specific/id",
        manifest: { exports: { "./*": "./wrong.ts", "./specific/*": "./value.ts" } },
    },
    { name: "package main field", specifier: "values", manifest: { main: "./value.ts" } },
    { name: "package module field", specifier: "values", manifest: { module: "./value.ts" } },
];
for (const item of packages) {
    it(`matches TypeScript package resolution: ${item.name}`, async () => {
        const directory = fs.mkdtempSync(path.join(REPO_ROOT, "tmp/S5A-resolution-"));
        try {
            const root = path.join(directory, "node_modules/values");
            fs.mkdirSync(root, { recursive: true });
            fs.writeFileSync(path.join(root, "package.json"), JSON.stringify(item.manifest));
            fs.writeFileSync(path.join(root, "value.ts"), "export const ID = 4;");
            fs.writeFileSync(path.join(root, "wrong.ts"), "export const ID = 99;");
            const file = path.join(directory, "hello.td");
            const source = `import { ID } from ${JSON.stringify(item.specifier)};\nfunction hello() { say(tra(ID)); exit(); }\nexport default begin('HELLO', [hello]);\n`;
            fs.writeFileSync(file, source);
            const capture = async (compile: typeof td) => {
                try {
                    return { success: true, ...(await compile(file, source)) };
                } catch (error) {
                    if (
                        !(error instanceof Error) ||
                        (!error.message.includes("Could not resolve") &&
                            !error.message.includes("Cannot resolve import"))
                    )
                        throw error;
                    return { success: false };
                }
            };
            const expected = await capture(reference);
            expect(await capture(td)).toEqual(expected);
        } finally {
            fs.rmSync(directory, { recursive: true });
        }
    });
}

it("appends source suffixes to dotted module basenames and prefers declarations", async () => {
    const directory = fs.mkdtempSync(path.join(REPO_ROOT, "tmp/S6-module-suffix-"));
    try {
        fs.writeFileSync(path.join(directory, "lib.part.ts"), "export const ID = 4;");
        fs.writeFileSync(path.join(directory, "engine.ids.d.ts"), "export declare function See(): boolean;");
        fs.writeFileSync(path.join(directory, "engine.ids.ts"), "export function See(){return false;}");
        fs.writeFileSync(path.join(directory, "actions.d.ts"), "export declare function Probe(n: number): void;");
        const tdFile = path.join(directory, "main.td");
        const tdSource = 'import {ID} from "./lib.part"; function s(){say(tra(ID));exit();} begin("D",[s]);';
        fs.writeFileSync(tdFile, tdSource);
        const dialog = await td(tdFile, tdSource);
        expect(dialog.output).toContain("SAY @4");
        const bafFile = path.join(directory, "main.tbaf");
        const bafSource =
            'import {ID} from "./lib.part"; import {See} from "./engine.ids"; import {Probe} from "./actions.d"; if(See()){Probe(ID);}';
        fs.writeFileSync(bafFile, bafSource);
        const result = await tbafWithSourceMap(bafFile, bafSource);
        expect(result.output).toContain("See()");
        expect(result.output).toContain("Probe(4)");
    } finally {
        fs.rmSync(directory, { recursive: true });
    }
});
