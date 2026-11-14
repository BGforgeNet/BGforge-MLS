/** The synchronous parser API shares one instance per JS realm; each temporary document is freed by its caller. */
import moduleBase64 from "../../wasm/module";
import { instantiateCoreSync, type Core } from "./wasm";
// Node extension/server builds replace the flag and inject the installed-file loader.
// Library and browser builds retain their portable embedded module without a filesystem import.
declare const CORE_WASM_EXTERNAL: boolean;
declare function loadCoreBytes(): Uint8Array;
let core: Core | undefined;
function moduleBytes(): Uint8Array {
    const typedArray = Uint8Array as typeof Uint8Array & { fromBase64?: (text: string) => Uint8Array };
    if (typedArray.fromBase64) return typedArray.fromBase64(moduleBase64);
    const raw = atob(moduleBase64);
    const bytes = new Uint8Array(raw.length);
    // Base64 decodes to byte-valued code units. Avoid the string iterator's temporary array.
    for (let i = 0; i < raw.length; i++) bytes[i] = raw.codePointAt(i)!;
    return bytes;
}
export function defaultCore(): Core {
    if (!core) {
        const loaded = instantiateCoreSync(
            // oxlint-disable-next-line unicorn/no-typeof-undefined -- The build-time name is absent in portable libraries.
            typeof CORE_WASM_EXTERNAL !== "undefined" && CORE_WASM_EXTERNAL ? loadCoreBytes() : moduleBytes(),
        );
        // Compile the document paths during initialization, before a worker serves its first open.
        for (const format of loaded.info().formats) {
            const empty = loaded.create(format.id);
            if (!empty.ok) throw new Error(empty.diagnostics.map((d) => d.message).join("; "));
            const opened = loaded.open(empty.value.bytes(), format.id);
            empty.value.free();
            if (!opened.ok) throw new Error(opened.diagnostics.map((d) => d.message).join("; "));
            opened.value.free();
        }
        // Compile the TRA index path during setup, before the first source file is served.
        loaded.textRead("@1 = ~a~ [S] ~f~\n@2 = ~b~ ^ %c%\n@3 = @1\n@4 = #5\n@5 = (AT ~name~)\n/* c */".repeat(256), {
            format: "tra",
            profile: "index",
        });
        // Compile the table and selected-frame paths alongside the other document formats.
        const frm = new Uint8Array(75);
        frm[3] = 4;
        frm[9] = 1;
        frm[63] = 1;
        frm[65] = 1;
        frm[69] = 1;
        frm[74] = 1;
        const image = loaded.imageOpen(frm, "frm");
        if (!image.ok) throw new Error(image.diagnostics.map((d) => d.message).join("; "));
        try {
            loaded.imageFrames(image.value.handle, [0]);
            const source = loaded.imageFrmSource(frm);
            try {
                const combined = loaded.imageCombine(Array.from({ length: 6 }, () => source));
                loaded.imageFree(combined.handle);
            } finally {
                loaded.imageFree(source);
            }
        } finally {
            loaded.imageFree(image.value.handle);
        }
        // Compile IE table and selected-frame paths in the same realm as later image calls.
        const bam = new Uint8Array(47);
        bam.set([66, 65, 77, 32, 86, 49, 32, 32]);
        const bamView = new DataView(bam.buffer);
        bamView.setUint16(8, 1, true);
        bam[10] = 1;
        for (const [at, value] of [
            [12, 24],
            [16, 40],
            [20, 44],
            [32, 0x8000002e],
        ] as const)
            bamView.setUint32(at, value, true);
        for (const at of [24, 26, 36]) bamView.setUint16(at, 1, true);
        const bmp = new Uint8Array(58);
        bmp.set([66, 77]);
        const bmpView = new DataView(bmp.buffer);
        for (const [at, value] of [
            [2, 58],
            [10, 54],
            [14, 40],
            [18, 1],
            [22, 1],
        ] as const)
            bmpView.setUint32(at, value, true);
        bmpView.setUint16(26, 1, true);
        bmpView.setUint16(28, 24, true);
        for (const [bytes, format] of [
            [bam, "bam"],
            [bmp, "bmp"],
        ] as const) {
            const opened = loaded.imageOpen(bytes, format);
            if (!opened.ok) throw new Error(opened.diagnostics.map((d) => d.message).join("; "));
            try {
                loaded.imageFrames(opened.value.handle, [0]);
                if (format === "bam") loaded.imageBamRead(bam);
            } finally {
                loaded.imageFree(opened.value.handle);
            }
        }
        // Palette extraction shares the image write dispatcher. Compile it on demand so table-only
        // image opens do not initialize unrelated encoding paths.
        core = loaded;
    }
    return core;
}
