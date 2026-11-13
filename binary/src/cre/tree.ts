/** Creature display projection over sections located by the core. */
import { group, readerAt } from "../ie-common/parse-helpers";
import { labelTable, type IeCoreTree, type IeRecordRun } from "../ie-common/core-tree";
import { createStructDisplay } from "../spec/walk-display";
import { createStructReader } from "../spec/derive-typed-binary";
import type { FieldSpec, SpecData } from "../spec/types";
import type { StructPresentation } from "../spec/presentation";
import type { ParsedField } from "../types";
import { effectSpecAnnotated, effectPresentation } from "../ie-common/specs/effect.overrides";
import { effBodySpecAnnotated, effBodyPresentation } from "../eff/specs/body.overrides";
import { creHeaderSpecAnnotated, creHeaderPresentation } from "./specs/header.overrides";
import { creKnownSpellSpecAnnotated } from "./specs/known-spell.overrides";
import { creSpellMemInfoSpecAnnotated } from "./specs/spell-mem-info.overrides";
import { creMemorizedSpellSpecAnnotated } from "./specs/memorized-spell.overrides";
import { creItemSpecAnnotated } from "./specs/item.overrides";
import {
    CRE_GROUP_LABELS,
    CRE_ITEM_SLOT_LABELS,
    CRE_SELECTED_WEAPON_OPTIONS,
    CRE_HEADER_SIZE,
    CRE_KNOWN_SPELL_SIZE,
    CRE_SPELL_MEM_INFO_SIZE,
    CRE_MEMORIZED_SPELL_SIZE,
    CRE_EFFECT_V1_SIZE,
    CRE_EFFECT_V2_SIZE,
    CRE_ITEM_SIZE,
} from "./types";

function projection<S extends Record<string, FieldSpec>>(
    spec: S,
    size: number,
    presentation: StructPresentation<SpecData<S>> = {},
) {
    const display = createStructDisplay<SpecData<S>>(spec, presentation);
    const read = createStructReader(spec);
    return {
        labels: labelTable<SpecData<S>>(spec, presentation),
        read: (data: Uint8Array, run: IeRecordRun | undefined) =>
            run === undefined
                ? []
                : Array.from({ length: run.count }, (_, i) => read(readerAt(data, run.offset + i * size))),
        display,
        list: (run: IeRecordRun | undefined, rows: SpecData<S>[], label: string, prefix: string) =>
            group(
                label,
                rows.map((row, i) => display((run?.offset ?? 0) + i * size, row, `${prefix} ${i + 1}`)),
            ),
    };
}
const headerPresentation = {
    ...creHeaderPresentation,
    effStructureVersion: { ...creHeaderPresentation.effStructureVersion, editable: false },
};
const header = projection(creHeaderSpecAnnotated, CRE_HEADER_SIZE, headerPresentation);
const readHeader = createStructReader(creHeaderSpecAnnotated);
const known = projection(creKnownSpellSpecAnnotated, CRE_KNOWN_SPELL_SIZE);
const owners = projection(creSpellMemInfoSpecAnnotated, CRE_SPELL_MEM_INFO_SIZE);
const memorized = projection(creMemorizedSpellSpecAnnotated, CRE_MEMORIZED_SPELL_SIZE);
const v1 = projection(effectSpecAnnotated, CRE_EFFECT_V1_SIZE, effectPresentation);
const v2 = projection(effBodySpecAnnotated, CRE_EFFECT_V2_SIZE, effBodyPresentation);
const items = projection(creItemSpecAnnotated, CRE_ITEM_SIZE);
const labels: Readonly<Record<string, ReturnType<typeof labelTable>>> = {
    header: header.labels,
    knownSpells: known.labels,
    spellMemInfo: owners.labels,
    memorizedSpells: memorized.labels,
    items: items.labels,
};

export const creTree: IeCoreTree = {
    groups: CRE_GROUP_LABELS,
    singleRecords: new Set(["header"]),
    scalarRecords: new Set(["itemSlots"]),
    fieldKey: (section, label) =>
        section === "effects"
            ? (v1.labels.byLabel.get(label) ?? v2.labels.byLabel.get(label))
            : labels[section]?.byLabel.get(label),
    fieldLabel: (section, key) =>
        section === "effects"
            ? (v1.labels.byKey.get(key) ?? v2.labels.byKey.get(key))
            : labels[section]?.byKey.get(key),
    buildSections(data, runs) {
        const h = readHeader(readerAt(data, 0));
        const k = known.read(data, runs.knownSpells);
        const o = owners.read(data, runs.spellMemInfo);
        const m = memorized.read(data, runs.memorizedSpells);
        const it = items.read(data, runs.items);
        const effects =
            h.effStructureVersion === 0
                ? { kind: "v1" as const, records: v1.read(data, runs.effects) }
                : { kind: "v2" as const, records: v2.read(data, runs.effects) };
        const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
        const slots =
            runs.itemSlots === undefined
                ? []
                : Array.from({ length: runs.itemSlots.count }, (_, i) =>
                      view.getInt16(runs.itemSlots!.offset + i * 2, true),
                  );
        const slotFields: ParsedField[] = slots.map((value, i) => {
            const name = CRE_ITEM_SLOT_LABELS[i] ?? `Slot ${i}`;
            const offset = runs.itemSlots!.offset + i * 2;
            return name === "Selected weapon"
                ? {
                      name,
                      offset,
                      size: 2,
                      type: "enum",
                      rawValue: value,
                      value: CRE_SELECTED_WEAPON_OPTIONS[String(value)] ?? `Unknown (${value})`,
                      enumOptions: CRE_SELECTED_WEAPON_OPTIONS,
                  }
                : { name, offset, size: 2, type: "int16", value };
        });
        const complete = ["knownSpells", "spellMemInfo", "memorizedSpells", "effects", "items", "itemSlots"].every(
            (name) => runs[name] !== undefined,
        );
        return {
            format: "cre",
            formatName: "Infinity Engine CRE v1",
            variantId: "creature",
            root: group(CRE_GROUP_LABELS.file, [
                header.display(0, h, CRE_GROUP_LABELS.header),
                known.list(runs.knownSpells, k, CRE_GROUP_LABELS.knownSpells, "Known Spell"),
                owners.list(runs.spellMemInfo, o, CRE_GROUP_LABELS.spellMemInfo, "Entry"),
                memorized.list(runs.memorizedSpells, m, CRE_GROUP_LABELS.memorizedSpells, "Memorized Spell"),
                effects.kind === "v1"
                    ? v1.list(runs.effects, effects.records, CRE_GROUP_LABELS.effects, "Effect")
                    : v2.list(runs.effects, effects.records, CRE_GROUP_LABELS.effects, "Effect"),
                items.list(runs.items, it, CRE_GROUP_LABELS.items, "Item"),
                {
                    ...group(CRE_GROUP_LABELS.itemSlots, slotFields),
                    ...(runs.items === undefined ? { editingLocked: true } : {}),
                },
            ]),
            ...(complete
                ? {
                      document: {
                          header: h,
                          knownSpells: k,
                          spellMemInfo: o,
                          memorizedSpells: m,
                          effects,
                          items: it,
                          itemSlots: slots,
                      },
                  }
                : {}),
        };
    },
};
