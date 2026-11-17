/** A place in an authored file: an absolute path and a zero-based line. */
export interface SourcePosition {
    file: string;
    line: number;
}
