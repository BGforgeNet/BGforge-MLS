/** The resource a BAM data block's page number refers to. */
export function pvrzResourceName(page: number): string {
    return `MOS${String(page).padStart(4, "0")}.PVRZ`;
}
