/** Typed model transport and artifact serialization for whole-set conversion. */
import { defaultCore } from "@bgforge/binary/core";
import {
    type Animation,
    type Facing,
    type LossKind,
    LossReport,
    isRgbaAnimation,
    splitIeBamBlocks,
} from "@bgforge/image";
import { modelInput, packetFrames, packetPalette, packArtifacts, unpackArtifacts } from "@bgforge/image/internal";
import type { ConversionOptions, ConversionResult } from "./convert/convert";
import type { ConversionTarget } from "./convert/target";
import { conversionNotes } from "./convert/notes";
import type { NeutralSet } from "./neutral/model";
import { serializeMember, serializeAsFrm, type MemberWrite } from "./neutral/write";

interface ConvertedModel {
    resref: string;
    sourceResref: string;
    key: string;
    directional: boolean;
    sequences: number[][];
    model: "indexed" | "rgba";
}
type ModelResult =
    | { outcome: "refused"; reason: string }
    | { outcome: "lossless" | "lossy"; files: ConvertedModel[]; losses: { kind: LossKind; detail: string }[] };

export function convertSetCore(
    set: NeutralSet,
    target: ConversionTarget,
    options: ConversionOptions,
): ConversionResult {
    const encoder = new TextEncoder();
    const packet = new Map<string, Uint8Array>();
    const sources = new Map(set.variants.flatMap((variant) => [...variant.files]));
    const files = [...sources].map(([resref, animation], index) => {
        const input = modelInput(animation, "bam");
        const key = `${index}.pixels`;
        packet.set(key, input.bytes);
        return { resref, key, model: input.options };
    });
    packet.set(
        "set.json",
        encoder.encode(
            JSON.stringify({
                identity: set.identity,
                variants: set.variants.map((variant) => ({ ...variant, files: [...variant.files.keys()] })),
                files,
            }),
        ),
    );
    const result = defaultCore().animationBytes(packArtifacts(packet), {
        op: "convert-set",
        target,
        naming: { scheme: options.scheme, prefix: options.prefix },
    });
    // A refusal carries no model artifacts.
    // The shared core emits the refusal record directly when there is no artifact bundle.
    if (result[0] === 123)
        return JSON.parse(new TextDecoder().decode(result)) as { outcome: "refused"; reason: string };
    const artifacts = unpackArtifacts(result);
    const metadata = artifacts.get("result.json");
    if (!metadata) throw new Error("Core conversion omitted its result metadata");
    // These records are produced by the same core build that defines this transport.
    const converted = JSON.parse(new TextDecoder().decode(metadata)) as ModelResult;
    if (converted.outcome === "refused") return converted;
    const report = new LossReport();
    for (const loss of converted.losses) report.add(loss.kind, loss.detail);
    const writes: MemberWrite[] = [];
    for (const file of converted.files) {
        const pixels = artifacts.get(file.key);
        const original = sources.get(file.sourceResref);
        if (!pixels || !original) throw new Error(`Core conversion omitted member ${file.resref}`);
        const frames = packetFrames(pixels);
        const sequences: { frameRefs: number[]; facing: Facing }[] = file.sequences.map((frameRefs) => ({
            frameRefs,
            facing: "none",
        }));
        const animation: Animation =
            file.model === "rgba"
                ? { colorModel: "rgba", frames, sequences, meta: { ...original.meta, sourceFormat: "bamv2" } }
                : {
                      frames,
                      sequences,
                      palette: packetPalette(pixels) ?? [],
                      meta: {
                          ...original.meta,
                          sourceFormat: isRgbaAnimation(original) ? "bam" : original.meta.sourceFormat,
                      },
                  };
        if (target.files === "frm-rotations") {
            const frm = serializeAsFrm(animation, file.resref, options.unevenRotations);
            for (const loss of frm.report.items) report.add(loss.kind, loss.detail);
            if (frm.quantized && !report.has("colours-quantized"))
                report.add(
                    "colours-quantized",
                    "colours the game's own palette does not hold were moved to their nearest match",
                );
            writes.push({ resref: file.resref, extension: "FRM", bytes: frm.bytes });
        } else if (target.pairEast && file.directional) {
            if (isRgbaAnimation(animation)) throw new Error("RGBA pairs require page allocation");
            const pair = splitIeBamBlocks(
                animation,
                target.stride === undefined || target.baseSlots === undefined
                    ? undefined
                    : { stride: target.stride, baseSlots: target.baseSlots },
            );
            if (!pair)
                return {
                    outcome: "refused",
                    reason: `${file.sourceResref} does not fit the eight-slot blocks the target's paired files take.`,
                };
            writes.push(
                {
                    resref: file.resref,
                    extension: "BAM",
                    bytes: serializeMember(pair.base, file.resref, options.container),
                },
                {
                    resref: `${file.resref}E`,
                    extension: "BAM",
                    bytes: serializeMember(pair.east, `${file.resref}E`, options.container),
                },
            );
        } else {
            writes.push({
                resref: file.resref,
                extension: "BAM",
                bytes: serializeMember(animation, file.resref, options.container),
            });
        }
    }
    const outcome = report.lossless ? "lossless" : "lossy";
    const notes = options.notes === false ? undefined : conversionNotes(set, target, { outcome, report }, options);
    return { outcome, report, writes, notes };
}
