// Auto-generated from crates/formats-ie/spec/itm.json by `pnpm spec-export`. Do not hand-edit.
import { type Finding, type NativeCore, loadAddon } from "./addon.ts";

export type { Finding, Refusal } from "./addon.ts";

/** The spec export these types were generated from; the addon refuses to bind tables built from another. */
export const SCHEMA_HASH = "ee57d3493c646232393b90a9654a9b1267ba091e7a9cd4ad8be9349404bbc455";

/** A resource reference: up to 8 printable ASCII characters without spaces. */
export type Resref = string;

export type AbilityAttackType = 0 | 1 | 2 | 3 | 4;
export type AbilityLocation = 0 | 1 | 2 | 3 | 4;
export type AbilityTarget = 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7;
export type AbilityDepletion = 0 | 1 | 2 | 3;
export type AbilityIsArrow = 0 | 1;
export type AbilityIsBolt = 0 | 1;
export type AbilityIsBullet = 0 | 1;
export type EffectTarget = 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9;

export class Item {
    protected readonly core: NativeCore;
    protected readonly handle: number;
    readonly index: number;

    constructor(core: NativeCore, handle: number, index: number) {
        this.core = core;
        this.handle = handle;
        this.index = index;
    }

    get signature(): string {
        return this.core.getText(this.handle, 0, this.index, "signature");
    }

    get version(): string {
        return this.core.getText(this.handle, 0, this.index, "version");
    }

    get unidentifiedName(): number {
        return this.core.getInt(this.handle, 0, this.index, "unidentifiedName");
    }
    set unidentifiedName(value: number) {
        this.core.setInt(this.handle, 0, this.index, "unidentifiedName", value);
    }

    get identifiedName(): number {
        return this.core.getInt(this.handle, 0, this.index, "identifiedName");
    }
    set identifiedName(value: number) {
        this.core.setInt(this.handle, 0, this.index, "identifiedName", value);
    }

    get replacement(): Resref {
        return this.core.getText(this.handle, 0, this.index, "replacement");
    }
    set replacement(value: Resref) {
        this.core.setText(this.handle, 0, this.index, "replacement", value);
    }

    get flags(): number {
        return this.core.getInt(this.handle, 0, this.index, "flags");
    }
    set flags(value: number) {
        this.core.setInt(this.handle, 0, this.index, "flags", value);
    }

    get type(): number {
        return this.core.getInt(this.handle, 0, this.index, "type");
    }
    set type(value: number) {
        this.core.setInt(this.handle, 0, this.index, "type", value);
    }

    get usabilityFlags(): number[] {
        return this.core.getInts(this.handle, 0, this.index, "usabilityFlags");
    }
    set usabilityFlags(value: number[]) {
        this.core.setInts(this.handle, 0, this.index, "usabilityFlags", value);
    }

    get animation(): string {
        return this.core.getText(this.handle, 0, this.index, "animation");
    }
    set animation(value: string) {
        this.core.setText(this.handle, 0, this.index, "animation", value);
    }

    get minLevel(): number {
        return this.core.getInt(this.handle, 0, this.index, "minLevel");
    }
    set minLevel(value: number) {
        this.core.setInt(this.handle, 0, this.index, "minLevel", value);
    }

    get minStrength(): number {
        return this.core.getInt(this.handle, 0, this.index, "minStrength");
    }
    set minStrength(value: number) {
        this.core.setInt(this.handle, 0, this.index, "minStrength", value);
    }

    get minStrengthBonus(): number {
        return this.core.getInt(this.handle, 0, this.index, "minStrengthBonus");
    }
    set minStrengthBonus(value: number) {
        this.core.setInt(this.handle, 0, this.index, "minStrengthBonus", value);
    }

    get kitUsability1(): number {
        return this.core.getInt(this.handle, 0, this.index, "kitUsability1");
    }
    set kitUsability1(value: number) {
        this.core.setInt(this.handle, 0, this.index, "kitUsability1", value);
    }

    get minIntelligence(): number {
        return this.core.getInt(this.handle, 0, this.index, "minIntelligence");
    }
    set minIntelligence(value: number) {
        this.core.setInt(this.handle, 0, this.index, "minIntelligence", value);
    }

    get kitUsability2(): number {
        return this.core.getInt(this.handle, 0, this.index, "kitUsability2");
    }
    set kitUsability2(value: number) {
        this.core.setInt(this.handle, 0, this.index, "kitUsability2", value);
    }

    get minDexterity(): number {
        return this.core.getInt(this.handle, 0, this.index, "minDexterity");
    }
    set minDexterity(value: number) {
        this.core.setInt(this.handle, 0, this.index, "minDexterity", value);
    }

    get kitUsability3(): number {
        return this.core.getInt(this.handle, 0, this.index, "kitUsability3");
    }
    set kitUsability3(value: number) {
        this.core.setInt(this.handle, 0, this.index, "kitUsability3", value);
    }

    get minWisdom(): number {
        return this.core.getInt(this.handle, 0, this.index, "minWisdom");
    }
    set minWisdom(value: number) {
        this.core.setInt(this.handle, 0, this.index, "minWisdom", value);
    }

    get kitUsability4(): number {
        return this.core.getInt(this.handle, 0, this.index, "kitUsability4");
    }
    set kitUsability4(value: number) {
        this.core.setInt(this.handle, 0, this.index, "kitUsability4", value);
    }

    get minConstitution(): number {
        return this.core.getInt(this.handle, 0, this.index, "minConstitution");
    }
    set minConstitution(value: number) {
        this.core.setInt(this.handle, 0, this.index, "minConstitution", value);
    }

    get weaponProficiency(): number {
        return this.core.getInt(this.handle, 0, this.index, "weaponProficiency");
    }
    set weaponProficiency(value: number) {
        this.core.setInt(this.handle, 0, this.index, "weaponProficiency", value);
    }

    get minCharisma(): number {
        return this.core.getInt(this.handle, 0, this.index, "minCharisma");
    }
    set minCharisma(value: number) {
        this.core.setInt(this.handle, 0, this.index, "minCharisma", value);
    }

    get price(): number {
        return this.core.getInt(this.handle, 0, this.index, "price");
    }
    set price(value: number) {
        this.core.setInt(this.handle, 0, this.index, "price", value);
    }

    get stackAmount(): number {
        return this.core.getInt(this.handle, 0, this.index, "stackAmount");
    }
    set stackAmount(value: number) {
        this.core.setInt(this.handle, 0, this.index, "stackAmount", value);
    }

    get inventoryIcon(): Resref {
        return this.core.getText(this.handle, 0, this.index, "inventoryIcon");
    }
    set inventoryIcon(value: Resref) {
        this.core.setText(this.handle, 0, this.index, "inventoryIcon", value);
    }

    get loreToId(): number {
        return this.core.getInt(this.handle, 0, this.index, "loreToId");
    }
    set loreToId(value: number) {
        this.core.setInt(this.handle, 0, this.index, "loreToId", value);
    }

    get groundIcon(): Resref {
        return this.core.getText(this.handle, 0, this.index, "groundIcon");
    }
    set groundIcon(value: Resref) {
        this.core.setText(this.handle, 0, this.index, "groundIcon", value);
    }

    get weight(): number {
        return this.core.getInt(this.handle, 0, this.index, "weight");
    }
    set weight(value: number) {
        this.core.setInt(this.handle, 0, this.index, "weight", value);
    }

    get unidentifiedDesc(): number {
        return this.core.getInt(this.handle, 0, this.index, "unidentifiedDesc");
    }
    set unidentifiedDesc(value: number) {
        this.core.setInt(this.handle, 0, this.index, "unidentifiedDesc", value);
    }

    get identifiedDesc(): number {
        return this.core.getInt(this.handle, 0, this.index, "identifiedDesc");
    }
    set identifiedDesc(value: number) {
        this.core.setInt(this.handle, 0, this.index, "identifiedDesc", value);
    }

    get descriptionIcon(): Resref {
        return this.core.getText(this.handle, 0, this.index, "descriptionIcon");
    }
    set descriptionIcon(value: Resref) {
        this.core.setText(this.handle, 0, this.index, "descriptionIcon", value);
    }

    get enchantment(): number {
        return this.core.getInt(this.handle, 0, this.index, "enchantment");
    }
    set enchantment(value: number) {
        this.core.setInt(this.handle, 0, this.index, "enchantment", value);
    }

    get extendedHeadersOffset(): number {
        return this.core.getInt(this.handle, 0, this.index, "extendedHeadersOffset");
    }

    get extendedHeadersCount(): number {
        return this.core.getInt(this.handle, 0, this.index, "extendedHeadersCount");
    }

    get featureBlocksOffset(): number {
        return this.core.getInt(this.handle, 0, this.index, "featureBlocksOffset");
    }

    get featureBlocksIndex(): number {
        return this.core.getInt(this.handle, 0, this.index, "featureBlocksIndex");
    }

    get featureBlocksCount(): number {
        return this.core.getInt(this.handle, 0, this.index, "featureBlocksCount");
    }


    /** Every ability, in file order. */
    get abilities(): Ability[] {
        return Array.from({ length: this.core.count(this.handle, 1) }, (_, i) => new Ability(this.core, this.handle, i));
    }

    /** The flat effect list: the equipping effects and every ability's, each owner's a range of it. */
    get effects(): Effect[] {
        return Array.from({ length: this.core.count(this.handle, 2) }, (_, i) => new Effect(this.core, this.handle, i));
    }

    removeAbility(index: number): void {
        this.core.removeAbility(this.handle, index);
    }

    removeEffect(index: number): void {
        this.core.removeEffect(this.handle, index);
    }

    /** Adds a zeroed effect at the end of the ability's range, or of the equipping effects without one. */
    addEffect(ability?: Ability): Effect {
        return new Effect(this.core, this.handle, this.core.addEffect(this.handle, ability?.index));
    }

    validate(): Finding[] {
        return this.core.validate(this.handle);
    }

    /** Stages the item if it changed since it was opened; returns whether it did. */
    commit(): boolean {
        return this.core.commit(this.handle);
    }

    close(): void {
        this.core.close(this.handle);
    }
}

export class Ability {
    protected readonly core: NativeCore;
    protected readonly handle: number;
    readonly index: number;

    constructor(core: NativeCore, handle: number, index: number) {
        this.core = core;
        this.handle = handle;
        this.index = index;
    }

    get attackType(): number {
        return this.core.getInt(this.handle, 1, this.index, "attackType");
    }
    set attackType(value: AbilityAttackType) {
        this.core.setInt(this.handle, 1, this.index, "attackType", value);
    }

    get idRequired(): number {
        return this.core.getInt(this.handle, 1, this.index, "idRequired");
    }
    set idRequired(value: number) {
        this.core.setInt(this.handle, 1, this.index, "idRequired", value);
    }

    get location(): number {
        return this.core.getInt(this.handle, 1, this.index, "location");
    }
    set location(value: AbilityLocation) {
        this.core.setInt(this.handle, 1, this.index, "location", value);
    }

    get alternativeDiceSides(): number {
        return this.core.getInt(this.handle, 1, this.index, "alternativeDiceSides");
    }
    set alternativeDiceSides(value: number) {
        this.core.setInt(this.handle, 1, this.index, "alternativeDiceSides", value);
    }

    get useIcon(): Resref {
        return this.core.getText(this.handle, 1, this.index, "useIcon");
    }
    set useIcon(value: Resref) {
        this.core.setText(this.handle, 1, this.index, "useIcon", value);
    }

    get target(): number {
        return this.core.getInt(this.handle, 1, this.index, "target");
    }
    set target(value: AbilityTarget) {
        this.core.setInt(this.handle, 1, this.index, "target", value);
    }

    get targetCount(): number {
        return this.core.getInt(this.handle, 1, this.index, "targetCount");
    }
    set targetCount(value: number) {
        this.core.setInt(this.handle, 1, this.index, "targetCount", value);
    }

    get range(): number {
        return this.core.getInt(this.handle, 1, this.index, "range");
    }
    set range(value: number) {
        this.core.setInt(this.handle, 1, this.index, "range", value);
    }

    get projectileType(): number {
        return this.core.getInt(this.handle, 1, this.index, "projectileType");
    }
    set projectileType(value: number) {
        this.core.setInt(this.handle, 1, this.index, "projectileType", value);
    }

    get alternativeDiceThrown(): number {
        return this.core.getInt(this.handle, 1, this.index, "alternativeDiceThrown");
    }
    set alternativeDiceThrown(value: number) {
        this.core.setInt(this.handle, 1, this.index, "alternativeDiceThrown", value);
    }

    get speed(): number {
        return this.core.getInt(this.handle, 1, this.index, "speed");
    }
    set speed(value: number) {
        this.core.setInt(this.handle, 1, this.index, "speed", value);
    }

    get alternativeDamageBonus(): number {
        return this.core.getInt(this.handle, 1, this.index, "alternativeDamageBonus");
    }
    set alternativeDamageBonus(value: number) {
        this.core.setInt(this.handle, 1, this.index, "alternativeDamageBonus", value);
    }

    get thac0Bonus(): number {
        return this.core.getInt(this.handle, 1, this.index, "thac0Bonus");
    }
    set thac0Bonus(value: number) {
        this.core.setInt(this.handle, 1, this.index, "thac0Bonus", value);
    }

    get diceSides(): number {
        return this.core.getInt(this.handle, 1, this.index, "diceSides");
    }
    set diceSides(value: number) {
        this.core.setInt(this.handle, 1, this.index, "diceSides", value);
    }

    get primaryType(): number {
        return this.core.getInt(this.handle, 1, this.index, "primaryType");
    }
    set primaryType(value: number) {
        this.core.setInt(this.handle, 1, this.index, "primaryType", value);
    }

    get diceThrown(): number {
        return this.core.getInt(this.handle, 1, this.index, "diceThrown");
    }
    set diceThrown(value: number) {
        this.core.setInt(this.handle, 1, this.index, "diceThrown", value);
    }

    get secondaryType(): number {
        return this.core.getInt(this.handle, 1, this.index, "secondaryType");
    }
    set secondaryType(value: number) {
        this.core.setInt(this.handle, 1, this.index, "secondaryType", value);
    }

    get damageBonus(): number {
        return this.core.getInt(this.handle, 1, this.index, "damageBonus");
    }
    set damageBonus(value: number) {
        this.core.setInt(this.handle, 1, this.index, "damageBonus", value);
    }

    get damageType(): number {
        return this.core.getInt(this.handle, 1, this.index, "damageType");
    }
    set damageType(value: number) {
        this.core.setInt(this.handle, 1, this.index, "damageType", value);
    }

    get featureBlockCount(): number {
        return this.core.getInt(this.handle, 1, this.index, "featureBlockCount");
    }

    get featureBlockIndex(): number {
        return this.core.getInt(this.handle, 1, this.index, "featureBlockIndex");
    }

    get maxCharges(): number {
        return this.core.getInt(this.handle, 1, this.index, "maxCharges");
    }
    set maxCharges(value: number) {
        this.core.setInt(this.handle, 1, this.index, "maxCharges", value);
    }

    get depletion(): number {
        return this.core.getInt(this.handle, 1, this.index, "depletion");
    }
    set depletion(value: AbilityDepletion) {
        this.core.setInt(this.handle, 1, this.index, "depletion", value);
    }

    get flags(): number {
        return this.core.getInt(this.handle, 1, this.index, "flags");
    }
    set flags(value: number) {
        this.core.setInt(this.handle, 1, this.index, "flags", value);
    }

    get projectileAnimation(): number {
        return this.core.getInt(this.handle, 1, this.index, "projectileAnimation");
    }
    set projectileAnimation(value: number) {
        this.core.setInt(this.handle, 1, this.index, "projectileAnimation", value);
    }

    get meleeAnimation(): number[] {
        return this.core.getInts(this.handle, 1, this.index, "meleeAnimation");
    }
    set meleeAnimation(value: number[]) {
        this.core.setInts(this.handle, 1, this.index, "meleeAnimation", value);
    }

    get isArrow(): number {
        return this.core.getInt(this.handle, 1, this.index, "isArrow");
    }
    set isArrow(value: AbilityIsArrow) {
        this.core.setInt(this.handle, 1, this.index, "isArrow", value);
    }

    get isBolt(): number {
        return this.core.getInt(this.handle, 1, this.index, "isBolt");
    }
    set isBolt(value: AbilityIsBolt) {
        this.core.setInt(this.handle, 1, this.index, "isBolt", value);
    }

    get isBullet(): number {
        return this.core.getInt(this.handle, 1, this.index, "isBullet");
    }
    set isBullet(value: AbilityIsBullet) {
        this.core.setInt(this.handle, 1, this.index, "isBullet", value);
    }

}

export class Effect {
    protected readonly core: NativeCore;
    protected readonly handle: number;
    readonly index: number;

    constructor(core: NativeCore, handle: number, index: number) {
        this.core = core;
        this.handle = handle;
        this.index = index;
    }

    get opcode(): number {
        return this.core.getInt(this.handle, 2, this.index, "opcode");
    }
    set opcode(value: number) {
        this.core.setInt(this.handle, 2, this.index, "opcode", value);
    }

    get target(): number {
        return this.core.getInt(this.handle, 2, this.index, "target");
    }
    set target(value: EffectTarget) {
        this.core.setInt(this.handle, 2, this.index, "target", value);
    }

    get power(): number {
        return this.core.getInt(this.handle, 2, this.index, "power");
    }
    set power(value: number) {
        this.core.setInt(this.handle, 2, this.index, "power", value);
    }

    get parameter1(): number {
        return this.core.getInt(this.handle, 2, this.index, "parameter1");
    }
    set parameter1(value: number) {
        this.core.setInt(this.handle, 2, this.index, "parameter1", value);
    }

    get parameter2(): number {
        return this.core.getInt(this.handle, 2, this.index, "parameter2");
    }
    set parameter2(value: number) {
        this.core.setInt(this.handle, 2, this.index, "parameter2", value);
    }

    get timing(): number {
        return this.core.getInt(this.handle, 2, this.index, "timing");
    }
    set timing(value: number) {
        this.core.setInt(this.handle, 2, this.index, "timing", value);
    }

    get resistance(): number {
        return this.core.getInt(this.handle, 2, this.index, "resistance");
    }
    set resistance(value: number) {
        this.core.setInt(this.handle, 2, this.index, "resistance", value);
    }

    get duration(): number {
        return this.core.getInt(this.handle, 2, this.index, "duration");
    }
    set duration(value: number) {
        this.core.setInt(this.handle, 2, this.index, "duration", value);
    }

    get probability1(): number {
        return this.core.getInt(this.handle, 2, this.index, "probability1");
    }
    set probability1(value: number) {
        this.core.setInt(this.handle, 2, this.index, "probability1", value);
    }

    get probability2(): number {
        return this.core.getInt(this.handle, 2, this.index, "probability2");
    }
    set probability2(value: number) {
        this.core.setInt(this.handle, 2, this.index, "probability2", value);
    }

    get resource(): Resref {
        return this.core.getText(this.handle, 2, this.index, "resource");
    }
    set resource(value: Resref) {
        this.core.setText(this.handle, 2, this.index, "resource", value);
    }

    get maxLevel(): number {
        return this.core.getInt(this.handle, 2, this.index, "maxLevel");
    }
    set maxLevel(value: number) {
        this.core.setInt(this.handle, 2, this.index, "maxLevel", value);
    }

    get minLevel(): number {
        return this.core.getInt(this.handle, 2, this.index, "minLevel");
    }
    set minLevel(value: number) {
        this.core.setInt(this.handle, 2, this.index, "minLevel", value);
    }

    get saveType(): number {
        return this.core.getInt(this.handle, 2, this.index, "saveType");
    }
    set saveType(value: number) {
        this.core.setInt(this.handle, 2, this.index, "saveType", value);
    }

    get saveBonus(): number {
        return this.core.getInt(this.handle, 2, this.index, "saveBonus");
    }
    set saveBonus(value: number) {
        this.core.setInt(this.handle, 2, this.index, "saveBonus", value);
    }

    get stackingIdEx(): number {
        return this.core.getInt(this.handle, 2, this.index, "stackingIdEx");
    }
    set stackingIdEx(value: number) {
        this.core.setInt(this.handle, 2, this.index, "stackingIdEx", value);
    }

}

/** An install opened for a mod: its items, and the component's staged writes. */
export class Game {
    readonly native: NativeCore;

    private constructor(native: NativeCore) {
        this.native = native;
    }

    /** Opens the install; throws when the addon was built from a different spec export than these types. */
    static open(gameDir: string): Game {
        return new Game(loadAddon().Core.open(gameDir, SCHEMA_HASH));
    }

    /** The readable items' resrefs, sorted. */
    itemNames(): string[] {
        return this.native.list("itm");
    }

    /** Opens one item; close it when done. */
    item(resref: string): Item {
        return new Item(this.native, this.native.openItm(resref), 0);
    }

    /** Every readable item in resref order, each closed once the loop moves past it. */
    *items(): Generator<Item> {
        for (const resref of this.itemNames()) {
            const item = this.item(resref);
            try {
                yield item;
            } finally {
                item.close();
            }
        }
    }
}
