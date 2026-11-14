/** One PVRZ page a save must write, alongside the `.bam` itself. */
export interface BamV2PageWrite {
    page: number;
    bytes: Uint8Array;
}

export interface BamV2SaveResult {
    bam: Uint8Array;
    /** Pages that must be written beside the `.bam`. Empty when nothing needed re-encoding. */
    pages: BamV2PageWrite[];
}

export interface BamV2SaveOptions {
    /**
     * First page number to allocate when frames must be repacked. Required in that case and never
     * guessed: "free in this folder" is not "free in the game", and a page number already taken by
     * a BIF surfaces only as corrupted graphics at runtime.
     */
    basePage?: number;
    /**
     * Emit the pages an unmodified animation reused, verbatim, instead of no pages at all. A Save As
     * needs them: the `.bam` names its pages by number and the folder it lands in has none.
     */
    emitUnchangedPages?: boolean;
}

export { serializeBamV2Core as serializeBamV2 } from "../ie-v2-core.ts";
