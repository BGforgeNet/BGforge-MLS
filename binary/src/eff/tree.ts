/** EFF's display projection over the fixed records located by the core. */
import { group, readerAt } from "../ie-common/parse-helpers";
import { labelTable, type IeCoreTree } from "../ie-common/core-tree";
import { createStructDisplay } from "../spec/walk-display";
import { effBodySchema, effHeaderSchema } from "./schemas";
import { effBodyPresentation, effBodySpecAnnotated } from "./specs/body.overrides";
import { effHeaderSpec } from "./specs/header";
import { EFF_TOTAL_SIZE } from "./types";
import { encodeOpaqueRange } from "../opaque-range";

const headerPresentation = { signature: { editable: false }, version: { editable: false } } as const;
const headerDisplay = createStructDisplay(effHeaderSpec, headerPresentation);
const bodyDisplay = createStructDisplay(effBodySpecAnnotated, effBodyPresentation);
const labels: Readonly<Record<string, ReturnType<typeof labelTable>>> = {
    header: labelTable(effHeaderSpec, headerPresentation),
    effects: labelTable(effBodySpecAnnotated, effBodyPresentation),
};
export const effTree: IeCoreTree = {
    groups: { header: "EFF Header", effects: "EFF Body" },
    singleRecords: new Set(["header", "effects"]),
    fieldKey: (section, label) => labels[section]?.byLabel.get(label),
    fieldLabel: (section, key) => labels[section]?.byKey.get(key),
    buildSections(data, sections) {
        const header = effHeaderSchema.read(readerAt(data, sections.header?.offset ?? 0));
        const effect = sections.effects;
        const body = effect === undefined ? undefined : effBodySchema.read(readerAt(data, effect.offset));
        const tail = encodeOpaqueRange("EFF trailing bytes", data, EFF_TOTAL_SIZE);
        return {
            format: "eff",
            formatName: "Infinity Engine EFF v2",
            variantId: "effect",
            root: group("EFF File", [
                headerDisplay(0, header, "EFF Header"),
                body === undefined || effect === undefined
                    ? group("EFF Body", [])
                    : bodyDisplay(effect.offset, body, "EFF Body"),
            ]),
            ...(body === undefined ? {} : { document: { header, body } }),
            ...(tail === undefined ? {} : { opaqueRanges: [tail] }),
        };
    },
};
