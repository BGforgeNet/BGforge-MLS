/** Image handle metadata contains tables only. Pixel and palette data use the owned IMG1 packet. */
export interface ImageMetadata {
    /** Owned FMT1 geometry, seven little-endian words per frame. */
    readonly frameTable?: DataView;
    readonly handle: number;
    readonly format: "frm" | "pal" | "png";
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
    }[];
    readonly diagnostics: readonly { readonly code: string; readonly frame: number | null; readonly message: string }[];
    readonly paletteRevision: number;
    readonly manifest?: unknown;
}
export type ImageOperation =
    | { readonly op: "metadata" | "encode" | "bytes" | "split" }
    | { readonly op: "offset"; readonly index: number; readonly x: number; readonly y: number }
    | { readonly op: "fps"; readonly fps: number }
    | { readonly op: "combine"; readonly handles: readonly (number | null)[] };
/** Binary input contains palette RGBA bytes and frame spans; metadata never embeds pixel arrays. */
export interface ImageEncode {
    readonly format: "frm" | "pal" | "png" | "apng" | "directory";
    readonly manifest?: unknown;
    readonly original?: number;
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
