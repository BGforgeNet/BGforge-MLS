/** Image handle metadata contains tables only. Pixel and palette data use the owned IMG1 packet. */
export interface ImageMetadata {
    /** Owned table geometry, seven little-endian words per frame. */
    readonly frameTable?: DataView;
    readonly handle: number;
    readonly format: "frm" | "pal" | "png" | "bam" | "bmp";
    readonly transparentIndex?: number;
    readonly compressed?: boolean;
    readonly paletteLength?: number;
    readonly frameEntryOffset?: number;
    readonly model: "indexed" | "rgba" | null;
    readonly fps?: number;
    readonly actionFrame?: number;
    readonly directionX?: readonly number[];
    readonly directionY?: readonly number[];
    readonly sequences: readonly (readonly number[])[];
    readonly frames: readonly {
        readonly width: number;
        readonly height: number;
        readonly offsetX: number;
        readonly offsetY: number;
        readonly readable: boolean;
        readonly start?: number;
        readonly length?: number;
        readonly rleEncoded?: boolean;
    }[];
    readonly diagnostics: readonly { readonly code: string; readonly frame: number | null; readonly message: string }[];
    readonly paletteRevision: number;
    readonly manifest?: unknown;
}
export type ImageOperation =
    | { readonly op: "compose"; readonly handles: readonly number[]; readonly transparent: number }
    | { readonly op: "metadata" | "encode" | "bytes" | "split" | "inner-bytes" | "raw-frames" }
    | { readonly op: "raw-frame"; readonly index: number }
    | { readonly op: "bam-combine"; readonly east: number }
    | { readonly op: "bam-split"; readonly stride: number; readonly baseSlots: number }
    | { readonly op: "offset"; readonly index: number; readonly x: number; readonly y: number }
    | { readonly op: "fps"; readonly fps: number }
    | { readonly op: "combine"; readonly handles: readonly (number | null)[] };
/** Binary input contains palette RGBA bytes and frame spans; metadata never embeds pixel arrays. */
export interface ImageEncode {
    readonly format:
        | "frm"
        | "pal"
        | "png"
        | "apng"
        | "directory"
        | "bam"
        | "bamc"
        | "bmp"
        | "bmp-palette"
        | "bamc-wrapper"
        | "bamc-inner"
        | "bamc-header"
        | "gradients"
        | "creature-colours"
        | "pvrz-read"
        | "pvrz"
        | "bamv2-tables"
        | "bamv2-frames"
        | "bamv2-source"
        | "bamv2"
        | "bc1-read"
        | "bc3-read"
        | "bc3";
    readonly basePage?: number;
    readonly retainedFrames?: readonly boolean[];
    readonly sourceBlocks?: readonly (readonly {
        readonly page: number;
        readonly sourceX: number;
        readonly sourceY: number;
        readonly width: number;
        readonly height: number;
        readonly targetX: number;
        readonly targetY: number;
    }[])[];
    readonly indices?: readonly number[];
    readonly transparentIndex?: number;
    readonly rle?: readonly boolean[];
    readonly colors?: readonly number[];
    readonly manifest?: unknown;
    readonly original?: number;
    readonly sourceHandle?: number;
    readonly model: "indexed" | "rgba";
    readonly palette: number | null;
    readonly frames: readonly {
        readonly width: number;
        readonly height: number;
        readonly offsetX: number;
        readonly offsetY: number;
        readonly start: number;
        readonly length: number;
    }[];
    readonly sequences?: readonly (readonly number[])[];
    readonly fps?: number;
    readonly actionFrame?: number;
    readonly directionX?: readonly number[];
    readonly directionY?: readonly number[];
}
