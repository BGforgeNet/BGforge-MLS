/** A TD diagnostic attached to the original source, with one-based lines and zero-based columns. */
export interface TDWarning {
    message: string;
    line: number;
    columnStart: number;
    columnEnd: number;
}
