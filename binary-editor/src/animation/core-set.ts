/** Typed model transport and artifact serialization for whole-set conversion. */
import { defaultCore } from "@bgforge/binary/core";
import {
    type Animation,
    type Facing,
    type IndexedAnimation,
    type RgbaAnimation,
    type LossKind,
    LossReport,
    isRgbaAnimation,
    splitIeBamBlocks,
    isBamV2,
    readBamV2Structure,
    pvrzResourceName,
    convertToIndexed,
} from "../image/index.ts";
import {
    modelInput,
    packetFrames,
    packetPalette,
    packArtifacts,
    unpackArtifacts,
    retainBamSource,
    composeRetained,
} from "../image/internal.ts";
import type { ConversionOptions, ConversionResult } from "./convert/convert";
import type { ConversionTarget } from "./convert/target";
import { conversionNotes } from "./convert/notes";
import type { NeutralSet } from "./neutral/model";
import { serializeMember, serializeAsFrm, type MemberWrite } from "./neutral/write";
import { armourLevels, type AnimationSet } from "./animation-index";
import { setMembers, type StanceIo } from "./set-stances";
import { noteSkipped, resourceName } from "./skipped";
import type { NeutralReadOptions } from "./neutral/read";

/** Compose selected member models without placing pixel arrays in JSON. */
export function composeSetMember(parts: readonly Animation[]): Animation | undefined {
    const first = parts[0];
    if (!first) return undefined;
    if (parts.length === 1) return first;
    const retained = composeRetained(parts);
    if (retained) return retained.animation;
    const artifacts = new Map<string, Uint8Array>();
    const files = parts.map((animation, index) => {
        const input = modelInput(animation, "bam");
        const key = `${index}.pixels`;
        artifacts.set(key, input.bytes);
        return { resref: String(index), key, model: input.options };
    });
    artifacts.set(
        "set.json",
        new TextEncoder().encode(
            JSON.stringify({ files, transparent: isRgbaAnimation(first) ? 0 : (first.meta.transparentIndex ?? 0) }),
        ),
    );
    const bytes = defaultCore().animationBytes(packArtifacts(artifacts), { op: "compose-member" });
    if (bytes[0] === 110) return undefined;
    const result = unpackArtifacts(bytes);
    const packet = result.get("pixels");
    const metadata = result.get("result.json");
    if (!packet || !metadata) throw new Error("Member composition omitted its model");
    // Native composition produces this metadata beside the packed model.
    const header = JSON.parse(new TextDecoder().decode(metadata)) as {
        model: "indexed" | "rgba";
        sequences: number[][];
    };
    const common = {
        frames: packetFrames(packet),
        sequences: header.sequences.map((frameRefs) => ({ frameRefs, facing: "none" as const })),
    };
    return header.model === "rgba"
        ? { ...common, colorModel: "rgba", meta: isRgbaAnimation(first) ? first.meta : { sourceFormat: "bamv2" } }
        : {
              ...common,
              palette: packetPalette(packet) ?? [],
              meta: isRgbaAnimation(first) ? { sourceFormat: "bam", transparentIndex: 0 } : first.meta,
          };
}

interface NeutralReadHeader {
    identity: NeutralSet["identity"];
    variants: { armour?: number; files: string[]; actions: NeutralSet["variants"][number]["actions"] }[];
    files: {
        resref: string;
        key: string;
        sourceKey: string;
        sequences: number[][];
        transparent: number;
        compressed: boolean;
        directionLayout: IndexedAnimation["meta"]["directionLayout"];
        rle: boolean[];
        model: "indexed" | "rgba";
        pages: [number, string][];
        sourceBlocks?: RgbaAnimation["frames"][number]["sourceBlocks"][] | null;
    }[];
    inventory: { armour: number; resref: string; error: string | null }[];
    pictures: { armour?: number; key: string }[];
}

/** Read one owned native bundle; resource access and skipped-resource presentation stay with the host. */
export function readNeutralSetCore(declaration: AnimationSet, io: StanceIo, options: NeutralReadOptions) {
    const input = new Map<string, Uint8Array>();
    for (const level of armourLevels(declaration)) {
        for (const member of setMembers(declaration, level, io.exists)) {
            for (const name of member.parts) {
                if (!input.has(name)) {
                    const bytes = io.read(name) ?? new Uint8Array();
                    input.set(name, bytes);
                    if (isBamV2(bytes))
                        for (const page of readBamV2Structure(bytes).requiredPages) {
                            const key = pvrzResourceName(page);
                            if (!input.has(key)) {
                                const pageBytes = io.readPage?.(page);
                                if (pageBytes) input.set(key, pageBytes);
                            }
                        }
                }
            }
        }
    }
    input.set(
        "declaration.json",
        new TextEncoder().encode(JSON.stringify({ ...declaration, prefixByArmour: [...declaration.prefixByArmour] })),
    );
    const artifacts = unpackArtifacts(
        defaultCore().animationBytes(packArtifacts(input), { op: "neutral-read", flavour: options.flavour }),
    );
    const metadata = artifacts.get("result.json");
    if (!metadata) throw new Error("Core set read omitted metadata");
    // The shared core build defines these metadata records and their packet keys.
    const header = JSON.parse(new TextDecoder().decode(metadata)) as NeutralReadHeader;
    const files = new Map<string, Animation>();
    const writes: MemberWrite[] = [];
    for (const file of header.files) {
        const packet = artifacts.get(file.key);
        const source = artifacts.get(file.sourceKey);
        if (!packet || !source) throw new Error(`Core set read omitted ${file.resref}`);
        const frames = packetFrames(packet);
        frames.forEach((frame, index) => {
            frame.rleEncoded = file.rle[index] ?? false;
        });
        const palette = packetPalette(packet);
        const indexed: IndexedAnimation = {
            frames,
            palette: palette ?? [],
            sequences: file.sequences.map((frameRefs) => ({ frameRefs, facing: "none" })),
            meta: {
                sourceFormat: file.compressed ? "bamc" : "bam",
                transparentIndex: file.transparent,
                directionLayout: file.directionLayout,
                fps: 15,
            },
        };
        const sourcePages = new Map(
            file.pages.map(([page, key]) => {
                const bytes = artifacts.get(key);
                if (!bytes) throw new Error(`Core set read omitted page ${page}`);
                return [page, bytes];
            }),
        );
        const animation: Animation =
            file.model === "rgba"
                ? {
                      colorModel: "rgba",
                      sequences: indexed.sequences,
                      frames: frames.map((frame, index) => ({ ...frame, sourceBlocks: file.sourceBlocks?.[index] })),
                      meta: { ...indexed.meta, sourceFormat: "bamv2" },
                      sourcePages,
                      sourceBytes: source,
                  }
                : indexed;
        if (!isRgbaAnimation(animation)) {
            if (!palette) throw new Error(`Core set read omitted ${file.resref}'s palette`);
            retainBamSource(animation, source);
        }
        files.set(file.resref, animation);
        writes.push({ resref: file.resref, extension: "BAM", bytes: source });
        for (const [page, bytes] of sourcePages) {
            const resref = pvrzResourceName(page).replace(/\.PVRZ$/, "");
            if (!writes.some((write) => write.extension === "PVRZ" && write.resref === resref))
                writes.push({ resref, extension: "PVRZ", bytes });
        }
    }
    const set: NeutralSet = {
        identity: header.identity,
        variants: header.variants.map((variant) => ({
            armour: variant.armour,
            actions: variant.actions,
            files: new Map(
                variant.files.map((name) => {
                    const animation = files.get(name);
                    if (!animation) throw new Error(`Core set read omitted member ${name}`);
                    return [name, animation];
                }),
            ),
        })),
    };
    for (const member of header.inventory) {
        if (member.error !== null) noteSkipped(io.skipped, resourceName(member.resref, "bam"), new Error(member.error));
    }
    const pictures = header.pictures.map((picture) => {
        const packet = artifacts.get(picture.key);
        if (!packet) throw new Error("Core set read omitted its picture");
        return {
            armour: picture.armour,
            frames: packetFrames(packet).map((frame) => [
                frame.width,
                frame.height,
                frame.offsetX,
                frame.offsetY,
                frame.pixels,
            ]),
        };
    });
    return { set, writes, inventory: header.inventory, pictures };
}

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
        let animation: Animation =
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
        if (isRgbaAnimation(animation)) {
            const indexed = convertToIndexed(
                animation,
                target.files === "frm-rotations" ? "frm" : (options.container ?? "bam"),
            );
            report.absorb(indexed.report);
            animation = indexed.animation;
        }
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
