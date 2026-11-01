// Auto-generated from crates/formats-ie/spec/{itm,cre,are,sto}.json by `pnpm spec-export`. Do not hand-edit.
import { type Finding, type NativeCore, type NativeItemPlacement, loadAddon } from "./addon.ts";

export type { Finding, Refusal } from "./addon.ts";

/** The spec exports these types were generated from; the addon refuses to bind tables built from others. */
export const SCHEMA_HASH = "itm:ee57d3493c646232393b90a9654a9b1267ba091e7a9cd4ad8be9349404bbc455,cre:b566921610dfb44094683b2a55e4424ee3d3ac471513466cfa06218477c08c46,are:c2eeaebe35cf203eaf34becf3e3ca0f28e359dd3686029b21ddbc4e8c4274ec9,sto:4cd223a8026dc28144c335e83577150c269065afffe2aec9eacf31f1fc7c712f";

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
export type CreatureEffStructureVersion = 0 | 1;
export type CreKnownSpellSpellType = 0 | 1 | 2;
export type CreSpellMemInfoSpellType = 0 | 1 | 2;
export type CreEffectV1Target = 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9;
export type CreEffectV2Target = 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9;

/** One record of an open document: `record` is its kind in the document's format, `index` its position. */
export class DocRecord {
    protected readonly core: NativeCore;
    protected readonly handle: number;
    protected readonly record: number;
    readonly index: number;

    constructor(core: NativeCore, handle: number, record: number, index: number) {
        this.core = core;
        this.handle = handle;
        this.record = record;
        this.index = index;
    }
}

export class Item extends DocRecord {
    get signature(): string {
        return this.core.getText(this.handle, this.record, this.index, "signature");
    }

    get version(): string {
        return this.core.getText(this.handle, this.record, this.index, "version");
    }

    get unidentifiedName(): number {
        return this.core.getInt(this.handle, this.record, this.index, "unidentifiedName");
    }
    set unidentifiedName(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "unidentifiedName", value);
    }

    get identifiedName(): number {
        return this.core.getInt(this.handle, this.record, this.index, "identifiedName");
    }
    set identifiedName(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "identifiedName", value);
    }

    get replacement(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "replacement");
    }
    set replacement(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "replacement", value);
    }

    get flags(): number {
        return this.core.getInt(this.handle, this.record, this.index, "flags");
    }
    set flags(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "flags", value);
    }

    get type(): number {
        return this.core.getInt(this.handle, this.record, this.index, "type");
    }
    set type(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "type", value);
    }

    get usabilityFlags(): number[] {
        return this.core.getInts(this.handle, this.record, this.index, "usabilityFlags");
    }
    set usabilityFlags(value: number[]) {
        this.core.setInts(this.handle, this.record, this.index, "usabilityFlags", value);
    }

    get animation(): string {
        return this.core.getText(this.handle, this.record, this.index, "animation");
    }
    set animation(value: string) {
        this.core.setText(this.handle, this.record, this.index, "animation", value);
    }

    get minLevel(): number {
        return this.core.getInt(this.handle, this.record, this.index, "minLevel");
    }
    set minLevel(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "minLevel", value);
    }

    get minStrength(): number {
        return this.core.getInt(this.handle, this.record, this.index, "minStrength");
    }
    set minStrength(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "minStrength", value);
    }

    get minStrengthBonus(): number {
        return this.core.getInt(this.handle, this.record, this.index, "minStrengthBonus");
    }
    set minStrengthBonus(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "minStrengthBonus", value);
    }

    get kitUsability1(): number {
        return this.core.getInt(this.handle, this.record, this.index, "kitUsability1");
    }
    set kitUsability1(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "kitUsability1", value);
    }

    get minIntelligence(): number {
        return this.core.getInt(this.handle, this.record, this.index, "minIntelligence");
    }
    set minIntelligence(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "minIntelligence", value);
    }

    get kitUsability2(): number {
        return this.core.getInt(this.handle, this.record, this.index, "kitUsability2");
    }
    set kitUsability2(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "kitUsability2", value);
    }

    get minDexterity(): number {
        return this.core.getInt(this.handle, this.record, this.index, "minDexterity");
    }
    set minDexterity(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "minDexterity", value);
    }

    get kitUsability3(): number {
        return this.core.getInt(this.handle, this.record, this.index, "kitUsability3");
    }
    set kitUsability3(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "kitUsability3", value);
    }

    get minWisdom(): number {
        return this.core.getInt(this.handle, this.record, this.index, "minWisdom");
    }
    set minWisdom(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "minWisdom", value);
    }

    get kitUsability4(): number {
        return this.core.getInt(this.handle, this.record, this.index, "kitUsability4");
    }
    set kitUsability4(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "kitUsability4", value);
    }

    get minConstitution(): number {
        return this.core.getInt(this.handle, this.record, this.index, "minConstitution");
    }
    set minConstitution(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "minConstitution", value);
    }

    get weaponProficiency(): number {
        return this.core.getInt(this.handle, this.record, this.index, "weaponProficiency");
    }
    set weaponProficiency(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "weaponProficiency", value);
    }

    get minCharisma(): number {
        return this.core.getInt(this.handle, this.record, this.index, "minCharisma");
    }
    set minCharisma(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "minCharisma", value);
    }

    get price(): number {
        return this.core.getInt(this.handle, this.record, this.index, "price");
    }
    set price(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "price", value);
    }

    get stackAmount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "stackAmount");
    }
    set stackAmount(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "stackAmount", value);
    }

    get inventoryIcon(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "inventoryIcon");
    }
    set inventoryIcon(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "inventoryIcon", value);
    }

    get loreToId(): number {
        return this.core.getInt(this.handle, this.record, this.index, "loreToId");
    }
    set loreToId(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "loreToId", value);
    }

    get groundIcon(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "groundIcon");
    }
    set groundIcon(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "groundIcon", value);
    }

    get weight(): number {
        return this.core.getInt(this.handle, this.record, this.index, "weight");
    }
    set weight(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "weight", value);
    }

    get unidentifiedDesc(): number {
        return this.core.getInt(this.handle, this.record, this.index, "unidentifiedDesc");
    }
    set unidentifiedDesc(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "unidentifiedDesc", value);
    }

    get identifiedDesc(): number {
        return this.core.getInt(this.handle, this.record, this.index, "identifiedDesc");
    }
    set identifiedDesc(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "identifiedDesc", value);
    }

    get descriptionIcon(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "descriptionIcon");
    }
    set descriptionIcon(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "descriptionIcon", value);
    }

    get enchantment(): number {
        return this.core.getInt(this.handle, this.record, this.index, "enchantment");
    }
    set enchantment(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "enchantment", value);
    }

    get extendedHeadersOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "extendedHeadersOffset");
    }

    get extendedHeadersCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "extendedHeadersCount");
    }

    get featureBlocksOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "featureBlocksOffset");
    }

    get featureBlocksIndex(): number {
        return this.core.getInt(this.handle, this.record, this.index, "featureBlocksIndex");
    }

    get featureBlocksCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "featureBlocksCount");
    }

    get abilities(): Ability[] {
        return Array.from({ length: this.core.count(this.handle, 1) }, (_, i) => new Ability(this.core, this.handle, 1, i));
    }

    get effects(): Effect[] {
        return Array.from({ length: this.core.count(this.handle, 2) }, (_, i) => new Effect(this.core, this.handle, 2, i));
    }

    removeAbility(index: number): void {
        this.core.removeAbility(this.handle, index);
    }

    removeEffect(index: number): void {
        this.core.removeEffect(this.handle, index);
    }

    /** Adds a zeroed effect at the end of the ability's range, or of the equipping effects without one. */
    addEffect(ability?: Ability): Effect {
        return new Effect(this.core, this.handle, 2, this.core.addEffect(this.handle, ability?.index));
    }

    validate(): Finding[] {
        return this.core.validate(this.handle);
    }

    /** Stages the document if it changed since it was opened; returns whether it did. */
    commit(): boolean {
        return this.core.commit(this.handle);
    }

    close(): void {
        this.core.close(this.handle);
    }
}

export class Ability extends DocRecord {
    get attackType(): number {
        return this.core.getInt(this.handle, this.record, this.index, "attackType");
    }
    set attackType(value: AbilityAttackType) {
        this.core.setInt(this.handle, this.record, this.index, "attackType", value);
    }

    get idRequired(): number {
        return this.core.getInt(this.handle, this.record, this.index, "idRequired");
    }
    set idRequired(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "idRequired", value);
    }

    get location(): number {
        return this.core.getInt(this.handle, this.record, this.index, "location");
    }
    set location(value: AbilityLocation) {
        this.core.setInt(this.handle, this.record, this.index, "location", value);
    }

    get alternativeDiceSides(): number {
        return this.core.getInt(this.handle, this.record, this.index, "alternativeDiceSides");
    }
    set alternativeDiceSides(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "alternativeDiceSides", value);
    }

    get useIcon(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "useIcon");
    }
    set useIcon(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "useIcon", value);
    }

    get target(): number {
        return this.core.getInt(this.handle, this.record, this.index, "target");
    }
    set target(value: AbilityTarget) {
        this.core.setInt(this.handle, this.record, this.index, "target", value);
    }

    get targetCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "targetCount");
    }
    set targetCount(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "targetCount", value);
    }

    get range(): number {
        return this.core.getInt(this.handle, this.record, this.index, "range");
    }
    set range(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "range", value);
    }

    get projectileType(): number {
        return this.core.getInt(this.handle, this.record, this.index, "projectileType");
    }
    set projectileType(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "projectileType", value);
    }

    get alternativeDiceThrown(): number {
        return this.core.getInt(this.handle, this.record, this.index, "alternativeDiceThrown");
    }
    set alternativeDiceThrown(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "alternativeDiceThrown", value);
    }

    get speed(): number {
        return this.core.getInt(this.handle, this.record, this.index, "speed");
    }
    set speed(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "speed", value);
    }

    get alternativeDamageBonus(): number {
        return this.core.getInt(this.handle, this.record, this.index, "alternativeDamageBonus");
    }
    set alternativeDamageBonus(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "alternativeDamageBonus", value);
    }

    get thac0Bonus(): number {
        return this.core.getInt(this.handle, this.record, this.index, "thac0Bonus");
    }
    set thac0Bonus(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "thac0Bonus", value);
    }

    get diceSides(): number {
        return this.core.getInt(this.handle, this.record, this.index, "diceSides");
    }
    set diceSides(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "diceSides", value);
    }

    get primaryType(): number {
        return this.core.getInt(this.handle, this.record, this.index, "primaryType");
    }
    set primaryType(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "primaryType", value);
    }

    get diceThrown(): number {
        return this.core.getInt(this.handle, this.record, this.index, "diceThrown");
    }
    set diceThrown(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "diceThrown", value);
    }

    get secondaryType(): number {
        return this.core.getInt(this.handle, this.record, this.index, "secondaryType");
    }
    set secondaryType(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "secondaryType", value);
    }

    get damageBonus(): number {
        return this.core.getInt(this.handle, this.record, this.index, "damageBonus");
    }
    set damageBonus(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "damageBonus", value);
    }

    get damageType(): number {
        return this.core.getInt(this.handle, this.record, this.index, "damageType");
    }
    set damageType(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "damageType", value);
    }

    get featureBlockCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "featureBlockCount");
    }

    get featureBlockIndex(): number {
        return this.core.getInt(this.handle, this.record, this.index, "featureBlockIndex");
    }

    get maxCharges(): number {
        return this.core.getInt(this.handle, this.record, this.index, "maxCharges");
    }
    set maxCharges(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "maxCharges", value);
    }

    get depletion(): number {
        return this.core.getInt(this.handle, this.record, this.index, "depletion");
    }
    set depletion(value: AbilityDepletion) {
        this.core.setInt(this.handle, this.record, this.index, "depletion", value);
    }

    get flags(): number {
        return this.core.getInt(this.handle, this.record, this.index, "flags");
    }
    set flags(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "flags", value);
    }

    get projectileAnimation(): number {
        return this.core.getInt(this.handle, this.record, this.index, "projectileAnimation");
    }
    set projectileAnimation(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "projectileAnimation", value);
    }

    get meleeAnimation(): number[] {
        return this.core.getInts(this.handle, this.record, this.index, "meleeAnimation");
    }
    set meleeAnimation(value: number[]) {
        this.core.setInts(this.handle, this.record, this.index, "meleeAnimation", value);
    }

    get isArrow(): number {
        return this.core.getInt(this.handle, this.record, this.index, "isArrow");
    }
    set isArrow(value: AbilityIsArrow) {
        this.core.setInt(this.handle, this.record, this.index, "isArrow", value);
    }

    get isBolt(): number {
        return this.core.getInt(this.handle, this.record, this.index, "isBolt");
    }
    set isBolt(value: AbilityIsBolt) {
        this.core.setInt(this.handle, this.record, this.index, "isBolt", value);
    }

    get isBullet(): number {
        return this.core.getInt(this.handle, this.record, this.index, "isBullet");
    }
    set isBullet(value: AbilityIsBullet) {
        this.core.setInt(this.handle, this.record, this.index, "isBullet", value);
    }

}

export class Effect extends DocRecord {
    get opcode(): number {
        return this.core.getInt(this.handle, this.record, this.index, "opcode");
    }
    set opcode(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "opcode", value);
    }

    get target(): number {
        return this.core.getInt(this.handle, this.record, this.index, "target");
    }
    set target(value: EffectTarget) {
        this.core.setInt(this.handle, this.record, this.index, "target", value);
    }

    get power(): number {
        return this.core.getInt(this.handle, this.record, this.index, "power");
    }
    set power(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "power", value);
    }

    get parameter1(): number {
        return this.core.getInt(this.handle, this.record, this.index, "parameter1");
    }
    set parameter1(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "parameter1", value);
    }

    get parameter2(): number {
        return this.core.getInt(this.handle, this.record, this.index, "parameter2");
    }
    set parameter2(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "parameter2", value);
    }

    get timing(): number {
        return this.core.getInt(this.handle, this.record, this.index, "timing");
    }
    set timing(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "timing", value);
    }

    get resistance(): number {
        return this.core.getInt(this.handle, this.record, this.index, "resistance");
    }
    set resistance(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "resistance", value);
    }

    get duration(): number {
        return this.core.getInt(this.handle, this.record, this.index, "duration");
    }
    set duration(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "duration", value);
    }

    get probability1(): number {
        return this.core.getInt(this.handle, this.record, this.index, "probability1");
    }
    set probability1(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "probability1", value);
    }

    get probability2(): number {
        return this.core.getInt(this.handle, this.record, this.index, "probability2");
    }
    set probability2(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "probability2", value);
    }

    get resource(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "resource");
    }
    set resource(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "resource", value);
    }

    get maxLevel(): number {
        return this.core.getInt(this.handle, this.record, this.index, "maxLevel");
    }
    set maxLevel(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "maxLevel", value);
    }

    get minLevel(): number {
        return this.core.getInt(this.handle, this.record, this.index, "minLevel");
    }
    set minLevel(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "minLevel", value);
    }

    get saveType(): number {
        return this.core.getInt(this.handle, this.record, this.index, "saveType");
    }
    set saveType(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "saveType", value);
    }

    get saveBonus(): number {
        return this.core.getInt(this.handle, this.record, this.index, "saveBonus");
    }
    set saveBonus(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "saveBonus", value);
    }

    get stackingIdEx(): number {
        return this.core.getInt(this.handle, this.record, this.index, "stackingIdEx");
    }
    set stackingIdEx(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "stackingIdEx", value);
    }

}

export class Creature extends DocRecord {
    get signature(): string {
        return this.core.getText(this.handle, this.record, this.index, "signature");
    }

    get version(): string {
        return this.core.getText(this.handle, this.record, this.index, "version");
    }

    get longName(): number {
        return this.core.getInt(this.handle, this.record, this.index, "longName");
    }
    set longName(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "longName", value);
    }

    get shortName(): number {
        return this.core.getInt(this.handle, this.record, this.index, "shortName");
    }
    set shortName(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "shortName", value);
    }

    get creatureFlags(): number {
        return this.core.getInt(this.handle, this.record, this.index, "creatureFlags");
    }
    set creatureFlags(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "creatureFlags", value);
    }

    get xpForKilling(): number {
        return this.core.getInt(this.handle, this.record, this.index, "xpForKilling");
    }
    set xpForKilling(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "xpForKilling", value);
    }

    get powerLevelOrXp(): number {
        return this.core.getInt(this.handle, this.record, this.index, "powerLevelOrXp");
    }
    set powerLevelOrXp(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "powerLevelOrXp", value);
    }

    get goldCarried(): number {
        return this.core.getInt(this.handle, this.record, this.index, "goldCarried");
    }
    set goldCarried(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "goldCarried", value);
    }

    get statusFlags(): number {
        return this.core.getInt(this.handle, this.record, this.index, "statusFlags");
    }
    set statusFlags(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "statusFlags", value);
    }

    get currentHp(): number {
        return this.core.getInt(this.handle, this.record, this.index, "currentHp");
    }
    set currentHp(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "currentHp", value);
    }

    get maxHp(): number {
        return this.core.getInt(this.handle, this.record, this.index, "maxHp");
    }
    set maxHp(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "maxHp", value);
    }

    get animationId(): number {
        return this.core.getInt(this.handle, this.record, this.index, "animationId");
    }
    set animationId(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "animationId", value);
    }

    get metalColor(): number {
        return this.core.getInt(this.handle, this.record, this.index, "metalColor");
    }
    set metalColor(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "metalColor", value);
    }

    get minorColor(): number {
        return this.core.getInt(this.handle, this.record, this.index, "minorColor");
    }
    set minorColor(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "minorColor", value);
    }

    get majorColor(): number {
        return this.core.getInt(this.handle, this.record, this.index, "majorColor");
    }
    set majorColor(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "majorColor", value);
    }

    get skinColor(): number {
        return this.core.getInt(this.handle, this.record, this.index, "skinColor");
    }
    set skinColor(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "skinColor", value);
    }

    get leatherColor(): number {
        return this.core.getInt(this.handle, this.record, this.index, "leatherColor");
    }
    set leatherColor(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "leatherColor", value);
    }

    get armorColor(): number {
        return this.core.getInt(this.handle, this.record, this.index, "armorColor");
    }
    set armorColor(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "armorColor", value);
    }

    get hairColor(): number {
        return this.core.getInt(this.handle, this.record, this.index, "hairColor");
    }
    set hairColor(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "hairColor", value);
    }

    get effStructureVersion(): number {
        return this.core.getInt(this.handle, this.record, this.index, "effStructureVersion");
    }
    set effStructureVersion(value: CreatureEffStructureVersion) {
        this.core.setInt(this.handle, this.record, this.index, "effStructureVersion", value);
    }

    get smallPortrait(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "smallPortrait");
    }
    set smallPortrait(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "smallPortrait", value);
    }

    get largePortrait(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "largePortrait");
    }
    set largePortrait(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "largePortrait", value);
    }

    get reputation(): number {
        return this.core.getInt(this.handle, this.record, this.index, "reputation");
    }
    set reputation(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "reputation", value);
    }

    get hideInShadows(): number {
        return this.core.getInt(this.handle, this.record, this.index, "hideInShadows");
    }
    set hideInShadows(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "hideInShadows", value);
    }

    get acNatural(): number {
        return this.core.getInt(this.handle, this.record, this.index, "acNatural");
    }
    set acNatural(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "acNatural", value);
    }

    get acEffective(): number {
        return this.core.getInt(this.handle, this.record, this.index, "acEffective");
    }
    set acEffective(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "acEffective", value);
    }

    get acCrushingMod(): number {
        return this.core.getInt(this.handle, this.record, this.index, "acCrushingMod");
    }
    set acCrushingMod(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "acCrushingMod", value);
    }

    get acMissileMod(): number {
        return this.core.getInt(this.handle, this.record, this.index, "acMissileMod");
    }
    set acMissileMod(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "acMissileMod", value);
    }

    get acPiercingMod(): number {
        return this.core.getInt(this.handle, this.record, this.index, "acPiercingMod");
    }
    set acPiercingMod(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "acPiercingMod", value);
    }

    get acSlashingMod(): number {
        return this.core.getInt(this.handle, this.record, this.index, "acSlashingMod");
    }
    set acSlashingMod(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "acSlashingMod", value);
    }

    get thac0(): number {
        return this.core.getInt(this.handle, this.record, this.index, "thac0");
    }
    set thac0(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "thac0", value);
    }

    get numAttacks(): number {
        return this.core.getInt(this.handle, this.record, this.index, "numAttacks");
    }
    set numAttacks(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "numAttacks", value);
    }

    get saveVsDeath(): number {
        return this.core.getInt(this.handle, this.record, this.index, "saveVsDeath");
    }
    set saveVsDeath(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "saveVsDeath", value);
    }

    get saveVsWands(): number {
        return this.core.getInt(this.handle, this.record, this.index, "saveVsWands");
    }
    set saveVsWands(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "saveVsWands", value);
    }

    get saveVsPolymorph(): number {
        return this.core.getInt(this.handle, this.record, this.index, "saveVsPolymorph");
    }
    set saveVsPolymorph(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "saveVsPolymorph", value);
    }

    get saveVsBreath(): number {
        return this.core.getInt(this.handle, this.record, this.index, "saveVsBreath");
    }
    set saveVsBreath(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "saveVsBreath", value);
    }

    get saveVsSpells(): number {
        return this.core.getInt(this.handle, this.record, this.index, "saveVsSpells");
    }
    set saveVsSpells(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "saveVsSpells", value);
    }

    get resistFire(): number {
        return this.core.getInt(this.handle, this.record, this.index, "resistFire");
    }
    set resistFire(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "resistFire", value);
    }

    get resistCold(): number {
        return this.core.getInt(this.handle, this.record, this.index, "resistCold");
    }
    set resistCold(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "resistCold", value);
    }

    get resistElectricity(): number {
        return this.core.getInt(this.handle, this.record, this.index, "resistElectricity");
    }
    set resistElectricity(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "resistElectricity", value);
    }

    get resistAcid(): number {
        return this.core.getInt(this.handle, this.record, this.index, "resistAcid");
    }
    set resistAcid(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "resistAcid", value);
    }

    get resistMagic(): number {
        return this.core.getInt(this.handle, this.record, this.index, "resistMagic");
    }
    set resistMagic(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "resistMagic", value);
    }

    get resistMagicFire(): number {
        return this.core.getInt(this.handle, this.record, this.index, "resistMagicFire");
    }
    set resistMagicFire(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "resistMagicFire", value);
    }

    get resistMagicCold(): number {
        return this.core.getInt(this.handle, this.record, this.index, "resistMagicCold");
    }
    set resistMagicCold(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "resistMagicCold", value);
    }

    get resistSlashing(): number {
        return this.core.getInt(this.handle, this.record, this.index, "resistSlashing");
    }
    set resistSlashing(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "resistSlashing", value);
    }

    get resistCrushing(): number {
        return this.core.getInt(this.handle, this.record, this.index, "resistCrushing");
    }
    set resistCrushing(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "resistCrushing", value);
    }

    get resistPiercing(): number {
        return this.core.getInt(this.handle, this.record, this.index, "resistPiercing");
    }
    set resistPiercing(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "resistPiercing", value);
    }

    get resistMissile(): number {
        return this.core.getInt(this.handle, this.record, this.index, "resistMissile");
    }
    set resistMissile(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "resistMissile", value);
    }

    get detectIllusion(): number {
        return this.core.getInt(this.handle, this.record, this.index, "detectIllusion");
    }
    set detectIllusion(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "detectIllusion", value);
    }

    get setTraps(): number {
        return this.core.getInt(this.handle, this.record, this.index, "setTraps");
    }
    set setTraps(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "setTraps", value);
    }

    get lore(): number {
        return this.core.getInt(this.handle, this.record, this.index, "lore");
    }
    set lore(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "lore", value);
    }

    get lockpicking(): number {
        return this.core.getInt(this.handle, this.record, this.index, "lockpicking");
    }
    set lockpicking(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "lockpicking", value);
    }

    get moveSilently(): number {
        return this.core.getInt(this.handle, this.record, this.index, "moveSilently");
    }
    set moveSilently(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "moveSilently", value);
    }

    get findDisarmTraps(): number {
        return this.core.getInt(this.handle, this.record, this.index, "findDisarmTraps");
    }
    set findDisarmTraps(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "findDisarmTraps", value);
    }

    get pickPockets(): number {
        return this.core.getInt(this.handle, this.record, this.index, "pickPockets");
    }
    set pickPockets(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "pickPockets", value);
    }

    get fatigue(): number {
        return this.core.getInt(this.handle, this.record, this.index, "fatigue");
    }
    set fatigue(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "fatigue", value);
    }

    get intoxication(): number {
        return this.core.getInt(this.handle, this.record, this.index, "intoxication");
    }
    set intoxication(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "intoxication", value);
    }

    get luck(): number {
        return this.core.getInt(this.handle, this.record, this.index, "luck");
    }
    set luck(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "luck", value);
    }

    get proficiency1(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency1");
    }
    set proficiency1(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency1", value);
    }

    get proficiency2(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency2");
    }
    set proficiency2(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency2", value);
    }

    get proficiency3(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency3");
    }
    set proficiency3(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency3", value);
    }

    get proficiency4(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency4");
    }
    set proficiency4(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency4", value);
    }

    get proficiency5(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency5");
    }
    set proficiency5(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency5", value);
    }

    get proficiency6(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency6");
    }
    set proficiency6(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency6", value);
    }

    get proficiency7(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency7");
    }
    set proficiency7(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency7", value);
    }

    get proficiency8(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency8");
    }
    set proficiency8(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency8", value);
    }

    get proficiency9(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency9");
    }
    set proficiency9(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency9", value);
    }

    get proficiency10(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency10");
    }
    set proficiency10(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency10", value);
    }

    get proficiency11(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency11");
    }
    set proficiency11(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency11", value);
    }

    get proficiency12(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency12");
    }
    set proficiency12(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency12", value);
    }

    get proficiency13(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency13");
    }
    set proficiency13(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency13", value);
    }

    get proficiency14(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency14");
    }
    set proficiency14(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency14", value);
    }

    get proficiency15(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency15");
    }
    set proficiency15(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency15", value);
    }

    get proficiency16(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency16");
    }
    set proficiency16(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency16", value);
    }

    get proficiency17(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency17");
    }
    set proficiency17(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency17", value);
    }

    get proficiency18(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency18");
    }
    set proficiency18(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency18", value);
    }

    get proficiency19(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency19");
    }
    set proficiency19(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency19", value);
    }

    get proficiency20(): number {
        return this.core.getInt(this.handle, this.record, this.index, "proficiency20");
    }
    set proficiency20(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "proficiency20", value);
    }

    get turnUndeadLevel(): number {
        return this.core.getInt(this.handle, this.record, this.index, "turnUndeadLevel");
    }
    set turnUndeadLevel(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "turnUndeadLevel", value);
    }

    get trackingSkill(): number {
        return this.core.getInt(this.handle, this.record, this.index, "trackingSkill");
    }
    set trackingSkill(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "trackingSkill", value);
    }

    get trackingTarget(): string {
        return this.core.getText(this.handle, this.record, this.index, "trackingTarget");
    }
    set trackingTarget(value: string) {
        this.core.setText(this.handle, this.record, this.index, "trackingTarget", value);
    }

    get soundSlots(): number[] {
        return this.core.getInts(this.handle, this.record, this.index, "soundSlots");
    }
    set soundSlots(value: number[]) {
        this.core.setInts(this.handle, this.record, this.index, "soundSlots", value);
    }

    get levelFirstClass(): number {
        return this.core.getInt(this.handle, this.record, this.index, "levelFirstClass");
    }
    set levelFirstClass(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "levelFirstClass", value);
    }

    get levelSecondClass(): number {
        return this.core.getInt(this.handle, this.record, this.index, "levelSecondClass");
    }
    set levelSecondClass(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "levelSecondClass", value);
    }

    get levelThirdClass(): number {
        return this.core.getInt(this.handle, this.record, this.index, "levelThirdClass");
    }
    set levelThirdClass(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "levelThirdClass", value);
    }

    get sex(): number {
        return this.core.getInt(this.handle, this.record, this.index, "sex");
    }
    set sex(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "sex", value);
    }

    get strength(): number {
        return this.core.getInt(this.handle, this.record, this.index, "strength");
    }
    set strength(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "strength", value);
    }

    get strengthBonus(): number {
        return this.core.getInt(this.handle, this.record, this.index, "strengthBonus");
    }
    set strengthBonus(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "strengthBonus", value);
    }

    get intelligence(): number {
        return this.core.getInt(this.handle, this.record, this.index, "intelligence");
    }
    set intelligence(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "intelligence", value);
    }

    get wisdom(): number {
        return this.core.getInt(this.handle, this.record, this.index, "wisdom");
    }
    set wisdom(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "wisdom", value);
    }

    get dexterity(): number {
        return this.core.getInt(this.handle, this.record, this.index, "dexterity");
    }
    set dexterity(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "dexterity", value);
    }

    get constitution(): number {
        return this.core.getInt(this.handle, this.record, this.index, "constitution");
    }
    set constitution(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "constitution", value);
    }

    get charisma(): number {
        return this.core.getInt(this.handle, this.record, this.index, "charisma");
    }
    set charisma(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "charisma", value);
    }

    get morale(): number {
        return this.core.getInt(this.handle, this.record, this.index, "morale");
    }
    set morale(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "morale", value);
    }

    get moraleBreak(): number {
        return this.core.getInt(this.handle, this.record, this.index, "moraleBreak");
    }
    set moraleBreak(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "moraleBreak", value);
    }

    get racialEnemy(): number {
        return this.core.getInt(this.handle, this.record, this.index, "racialEnemy");
    }
    set racialEnemy(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "racialEnemy", value);
    }

    get moraleRecoveryTime(): number {
        return this.core.getInt(this.handle, this.record, this.index, "moraleRecoveryTime");
    }
    set moraleRecoveryTime(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "moraleRecoveryTime", value);
    }

    get kit(): number {
        return this.core.getInt(this.handle, this.record, this.index, "kit");
    }
    set kit(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "kit", value);
    }

    get scriptOverride(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "scriptOverride");
    }
    set scriptOverride(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "scriptOverride", value);
    }

    get scriptClass(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "scriptClass");
    }
    set scriptClass(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "scriptClass", value);
    }

    get scriptRace(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "scriptRace");
    }
    set scriptRace(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "scriptRace", value);
    }

    get scriptGeneral(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "scriptGeneral");
    }
    set scriptGeneral(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "scriptGeneral", value);
    }

    get scriptDefault(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "scriptDefault");
    }
    set scriptDefault(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "scriptDefault", value);
    }

    get enemyAlly(): number {
        return this.core.getInt(this.handle, this.record, this.index, "enemyAlly");
    }
    set enemyAlly(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "enemyAlly", value);
    }

    get general(): number {
        return this.core.getInt(this.handle, this.record, this.index, "general");
    }
    set general(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "general", value);
    }

    get race(): number {
        return this.core.getInt(this.handle, this.record, this.index, "race");
    }
    set race(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "race", value);
    }

    get class(): number {
        return this.core.getInt(this.handle, this.record, this.index, "class");
    }
    set class(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "class", value);
    }

    get specific(): number {
        return this.core.getInt(this.handle, this.record, this.index, "specific");
    }
    set specific(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "specific", value);
    }

    get gender(): number {
        return this.core.getInt(this.handle, this.record, this.index, "gender");
    }
    set gender(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "gender", value);
    }

    get objectRefs(): number[] {
        return this.core.getInts(this.handle, this.record, this.index, "objectRefs");
    }
    set objectRefs(value: number[]) {
        this.core.setInts(this.handle, this.record, this.index, "objectRefs", value);
    }

    get alignment(): number {
        return this.core.getInt(this.handle, this.record, this.index, "alignment");
    }
    set alignment(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "alignment", value);
    }

    get globalActorEnum(): number {
        return this.core.getInt(this.handle, this.record, this.index, "globalActorEnum");
    }
    set globalActorEnum(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "globalActorEnum", value);
    }

    get localActorEnum(): number {
        return this.core.getInt(this.handle, this.record, this.index, "localActorEnum");
    }
    set localActorEnum(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "localActorEnum", value);
    }

    get deathVariable(): string {
        return this.core.getText(this.handle, this.record, this.index, "deathVariable");
    }
    set deathVariable(value: string) {
        this.core.setText(this.handle, this.record, this.index, "deathVariable", value);
    }

    get knownSpellsOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "knownSpellsOffset");
    }

    get knownSpellsCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "knownSpellsCount");
    }

    get spellMemInfoOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "spellMemInfoOffset");
    }

    get spellMemInfoCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "spellMemInfoCount");
    }

    get memorizedSpellsOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "memorizedSpellsOffset");
    }

    get memorizedSpellsCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "memorizedSpellsCount");
    }

    get itemSlotsOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "itemSlotsOffset");
    }

    get itemsOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "itemsOffset");
    }

    get itemsCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "itemsCount");
    }

    get effectsOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "effectsOffset");
    }

    get effectsCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "effectsCount");
    }

    get dialogFile(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "dialogFile");
    }
    set dialogFile(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "dialogFile", value);
    }

    get knownSpells(): CreKnownSpell[] {
        return Array.from({ length: this.core.count(this.handle, 1) }, (_, i) => new CreKnownSpell(this.core, this.handle, 1, i));
    }

    get spellMemInfo(): CreSpellMemInfo[] {
        return Array.from({ length: this.core.count(this.handle, 2) }, (_, i) => new CreSpellMemInfo(this.core, this.handle, 2, i));
    }

    get memorizedSpells(): CreMemorizedSpell[] {
        return Array.from({ length: this.core.count(this.handle, 3) }, (_, i) => new CreMemorizedSpell(this.core, this.handle, 3, i));
    }

    get items(): CreItem[] {
        return Array.from({ length: this.core.count(this.handle, 5) }, (_, i) => new CreItem(this.core, this.handle, 5, i));
    }

    /** Effects in the creature's own record version (header byte `effStructureVersion`). */
    get effects(): (CreEffectV1 | CreEffectV2)[] {
        const v2 = this.effStructureVersion === 1;
        return Array.from({ length: this.core.count(this.handle, 4) }, (_, i) =>
            v2 ? new CreEffectV2(this.core, this.handle, 4, i) : new CreEffectV1(this.core, this.handle, 4, i),
        );
    }

    /** Item slot `slot`: an item-table index, -1 when empty; the last two are the selected weapon and its ability. */
    slot(slot: number): number {
        return this.core.creSlot(this.handle, slot);
    }

    setSlot(slot: number, value: number): void {
        this.core.creSetSlot(this.handle, slot, value);
    }

    /** Removes an item and relinks the slots, as WeiDU's `DELETE_CRE_ITEM` does for one match. */
    removeItem(index: number): void {
        this.core.creRemoveItem(this.handle, index);
    }

    /** Adds an item as WeiDU's `ADD_CRE_ITEM` does; returns its index in the item table. */
    addItem(resref: Resref, options: CreItemPlacement): number {
        return this.core.creAddItem(this.handle, placement(resref, options));
    }

    /** Replaces the item in the first occupied slot of `options.slots` as WeiDU's `REPLACE_CRE_ITEM` does, or adds. */
    replaceItem(resref: Resref, options: CreItemPlacement): number {
        return this.core.creReplaceItem(this.handle, placement(resref, options));
    }

    validate(): Finding[] {
        return this.core.validate(this.handle);
    }

    /** Stages the document if it changed since it was opened; returns whether it did. */
    commit(): boolean {
        return this.core.commit(this.handle);
    }

    close(): void {
        this.core.close(this.handle);
    }
}

export class CreKnownSpell extends DocRecord {
    get spell(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "spell");
    }
    set spell(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "spell", value);
    }

    get spellLevel(): number {
        return this.core.getInt(this.handle, this.record, this.index, "spellLevel");
    }
    set spellLevel(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "spellLevel", value);
    }

    get spellType(): number {
        return this.core.getInt(this.handle, this.record, this.index, "spellType");
    }
    set spellType(value: CreKnownSpellSpellType) {
        this.core.setInt(this.handle, this.record, this.index, "spellType", value);
    }

}

export class CreSpellMemInfo extends DocRecord {
    get spellLevel(): number {
        return this.core.getInt(this.handle, this.record, this.index, "spellLevel");
    }
    set spellLevel(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "spellLevel", value);
    }

    get numMemorizable(): number {
        return this.core.getInt(this.handle, this.record, this.index, "numMemorizable");
    }
    set numMemorizable(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "numMemorizable", value);
    }

    get numMemorizableEffective(): number {
        return this.core.getInt(this.handle, this.record, this.index, "numMemorizableEffective");
    }
    set numMemorizableEffective(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "numMemorizableEffective", value);
    }

    get spellType(): number {
        return this.core.getInt(this.handle, this.record, this.index, "spellType");
    }
    set spellType(value: CreSpellMemInfoSpellType) {
        this.core.setInt(this.handle, this.record, this.index, "spellType", value);
    }

    get firstMemorizedSpellIndex(): number {
        return this.core.getInt(this.handle, this.record, this.index, "firstMemorizedSpellIndex");
    }

    get memorizedSpellCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "memorizedSpellCount");
    }

}

export class CreMemorizedSpell extends DocRecord {
    get spell(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "spell");
    }
    set spell(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "spell", value);
    }

    get memorizedFlags(): number {
        return this.core.getInt(this.handle, this.record, this.index, "memorizedFlags");
    }
    set memorizedFlags(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "memorizedFlags", value);
    }

}

export class CreEffectV1 extends DocRecord {
    get opcode(): number {
        return this.core.getInt(this.handle, this.record, this.index, "opcode");
    }
    set opcode(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "opcode", value);
    }

    get target(): number {
        return this.core.getInt(this.handle, this.record, this.index, "target");
    }
    set target(value: CreEffectV1Target) {
        this.core.setInt(this.handle, this.record, this.index, "target", value);
    }

    get power(): number {
        return this.core.getInt(this.handle, this.record, this.index, "power");
    }
    set power(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "power", value);
    }

    get parameter1(): number {
        return this.core.getInt(this.handle, this.record, this.index, "parameter1");
    }
    set parameter1(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "parameter1", value);
    }

    get parameter2(): number {
        return this.core.getInt(this.handle, this.record, this.index, "parameter2");
    }
    set parameter2(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "parameter2", value);
    }

    get timing(): number {
        return this.core.getInt(this.handle, this.record, this.index, "timing");
    }
    set timing(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "timing", value);
    }

    get resistance(): number {
        return this.core.getInt(this.handle, this.record, this.index, "resistance");
    }
    set resistance(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "resistance", value);
    }

    get duration(): number {
        return this.core.getInt(this.handle, this.record, this.index, "duration");
    }
    set duration(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "duration", value);
    }

    get probability1(): number {
        return this.core.getInt(this.handle, this.record, this.index, "probability1");
    }
    set probability1(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "probability1", value);
    }

    get probability2(): number {
        return this.core.getInt(this.handle, this.record, this.index, "probability2");
    }
    set probability2(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "probability2", value);
    }

    get resource(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "resource");
    }
    set resource(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "resource", value);
    }

    get maxLevel(): number {
        return this.core.getInt(this.handle, this.record, this.index, "maxLevel");
    }
    set maxLevel(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "maxLevel", value);
    }

    get minLevel(): number {
        return this.core.getInt(this.handle, this.record, this.index, "minLevel");
    }
    set minLevel(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "minLevel", value);
    }

    get saveType(): number {
        return this.core.getInt(this.handle, this.record, this.index, "saveType");
    }
    set saveType(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "saveType", value);
    }

    get saveBonus(): number {
        return this.core.getInt(this.handle, this.record, this.index, "saveBonus");
    }
    set saveBonus(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "saveBonus", value);
    }

    get stackingIdEx(): number {
        return this.core.getInt(this.handle, this.record, this.index, "stackingIdEx");
    }
    set stackingIdEx(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "stackingIdEx", value);
    }

}

export class CreEffectV2 extends DocRecord {
    get signature2(): string {
        return this.core.getText(this.handle, this.record, this.index, "signature2");
    }
    set signature2(value: string) {
        this.core.setText(this.handle, this.record, this.index, "signature2", value);
    }

    get version2(): string {
        return this.core.getText(this.handle, this.record, this.index, "version2");
    }
    set version2(value: string) {
        this.core.setText(this.handle, this.record, this.index, "version2", value);
    }

    get opcode(): number {
        return this.core.getInt(this.handle, this.record, this.index, "opcode");
    }
    set opcode(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "opcode", value);
    }

    get target(): number {
        return this.core.getInt(this.handle, this.record, this.index, "target");
    }
    set target(value: CreEffectV2Target) {
        this.core.setInt(this.handle, this.record, this.index, "target", value);
    }

    get power(): number {
        return this.core.getInt(this.handle, this.record, this.index, "power");
    }
    set power(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "power", value);
    }

    get parameter1(): number {
        return this.core.getInt(this.handle, this.record, this.index, "parameter1");
    }
    set parameter1(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "parameter1", value);
    }

    get parameter2(): number {
        return this.core.getInt(this.handle, this.record, this.index, "parameter2");
    }
    set parameter2(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "parameter2", value);
    }

    get timing(): number {
        return this.core.getInt(this.handle, this.record, this.index, "timing");
    }
    set timing(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "timing", value);
    }

    get unused1(): number {
        return this.core.getInt(this.handle, this.record, this.index, "unused1");
    }
    set unused1(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "unused1", value);
    }

    get duration(): number {
        return this.core.getInt(this.handle, this.record, this.index, "duration");
    }
    set duration(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "duration", value);
    }

    get probability1(): number {
        return this.core.getInt(this.handle, this.record, this.index, "probability1");
    }
    set probability1(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "probability1", value);
    }

    get probability2(): number {
        return this.core.getInt(this.handle, this.record, this.index, "probability2");
    }
    set probability2(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "probability2", value);
    }

    get resource(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "resource");
    }
    set resource(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "resource", value);
    }

    get diceThrown(): number {
        return this.core.getInt(this.handle, this.record, this.index, "diceThrown");
    }
    set diceThrown(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "diceThrown", value);
    }

    get diceSides(): number {
        return this.core.getInt(this.handle, this.record, this.index, "diceSides");
    }
    set diceSides(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "diceSides", value);
    }

    get saveType(): number {
        return this.core.getInt(this.handle, this.record, this.index, "saveType");
    }
    set saveType(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "saveType", value);
    }

    get saveBonus(): number {
        return this.core.getInt(this.handle, this.record, this.index, "saveBonus");
    }
    set saveBonus(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "saveBonus", value);
    }

    get stackingIdTobex(): number {
        return this.core.getInt(this.handle, this.record, this.index, "stackingIdTobex");
    }
    set stackingIdTobex(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "stackingIdTobex", value);
    }

    get school(): number {
        return this.core.getInt(this.handle, this.record, this.index, "school");
    }
    set school(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "school", value);
    }

    get unused2(): number {
        return this.core.getInt(this.handle, this.record, this.index, "unused2");
    }
    set unused2(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "unused2", value);
    }

    get unused3(): number {
        return this.core.getInt(this.handle, this.record, this.index, "unused3");
    }
    set unused3(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "unused3", value);
    }

    get unused4(): number {
        return this.core.getInt(this.handle, this.record, this.index, "unused4");
    }
    set unused4(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "unused4", value);
    }

    get resistance(): number {
        return this.core.getInt(this.handle, this.record, this.index, "resistance");
    }
    set resistance(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "resistance", value);
    }

    get parameter3(): number {
        return this.core.getInt(this.handle, this.record, this.index, "parameter3");
    }
    set parameter3(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "parameter3", value);
    }

    get parameter4(): number {
        return this.core.getInt(this.handle, this.record, this.index, "parameter4");
    }
    set parameter4(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "parameter4", value);
    }

    get parameter5(): number {
        return this.core.getInt(this.handle, this.record, this.index, "parameter5");
    }
    set parameter5(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "parameter5", value);
    }

    get timeApplied(): number {
        return this.core.getInt(this.handle, this.record, this.index, "timeApplied");
    }
    set timeApplied(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "timeApplied", value);
    }

    get resource2(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "resource2");
    }
    set resource2(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "resource2", value);
    }

    get resource3(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "resource3");
    }
    set resource3(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "resource3", value);
    }

    get casterXCoord(): number {
        return this.core.getInt(this.handle, this.record, this.index, "casterXCoord");
    }
    set casterXCoord(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "casterXCoord", value);
    }

    get casterYCoord(): number {
        return this.core.getInt(this.handle, this.record, this.index, "casterYCoord");
    }
    set casterYCoord(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "casterYCoord", value);
    }

    get targetXCoord(): number {
        return this.core.getInt(this.handle, this.record, this.index, "targetXCoord");
    }
    set targetXCoord(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "targetXCoord", value);
    }

    get targetYCoord(): number {
        return this.core.getInt(this.handle, this.record, this.index, "targetYCoord");
    }
    set targetYCoord(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "targetYCoord", value);
    }

    get parentResourceType(): number {
        return this.core.getInt(this.handle, this.record, this.index, "parentResourceType");
    }
    set parentResourceType(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "parentResourceType", value);
    }

    get parentResource(): string {
        return this.core.getText(this.handle, this.record, this.index, "parentResource");
    }
    set parentResource(value: string) {
        this.core.setText(this.handle, this.record, this.index, "parentResource", value);
    }

    get parentResourceFlags(): number {
        return this.core.getInt(this.handle, this.record, this.index, "parentResourceFlags");
    }
    set parentResourceFlags(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "parentResourceFlags", value);
    }

    get projectile(): number {
        return this.core.getInt(this.handle, this.record, this.index, "projectile");
    }
    set projectile(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "projectile", value);
    }

    get unused5(): number {
        return this.core.getInt(this.handle, this.record, this.index, "unused5");
    }
    set unused5(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "unused5", value);
    }

    get variableName(): string {
        return this.core.getText(this.handle, this.record, this.index, "variableName");
    }
    set variableName(value: string) {
        this.core.setText(this.handle, this.record, this.index, "variableName", value);
    }

    get casterLevel(): number {
        return this.core.getInt(this.handle, this.record, this.index, "casterLevel");
    }
    set casterLevel(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "casterLevel", value);
    }

    get unused6(): number {
        return this.core.getInt(this.handle, this.record, this.index, "unused6");
    }
    set unused6(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "unused6", value);
    }

    get sectype(): number {
        return this.core.getInt(this.handle, this.record, this.index, "sectype");
    }
    set sectype(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "sectype", value);
    }

    get unused7(): number[] {
        return this.core.getInts(this.handle, this.record, this.index, "unused7");
    }
    set unused7(value: number[]) {
        this.core.setInts(this.handle, this.record, this.index, "unused7", value);
    }

}

export class CreItem extends DocRecord {
    get item(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "item");
    }
    set item(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "item", value);
    }

    get expirationTime(): number {
        return this.core.getInt(this.handle, this.record, this.index, "expirationTime");
    }
    set expirationTime(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "expirationTime", value);
    }

    get quantity1(): number {
        return this.core.getInt(this.handle, this.record, this.index, "quantity1");
    }
    set quantity1(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "quantity1", value);
    }

    get quantity2(): number {
        return this.core.getInt(this.handle, this.record, this.index, "quantity2");
    }
    set quantity2(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "quantity2", value);
    }

    get quantity3(): number {
        return this.core.getInt(this.handle, this.record, this.index, "quantity3");
    }
    set quantity3(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "quantity3", value);
    }

    get itemFlags(): number {
        return this.core.getInt(this.handle, this.record, this.index, "itemFlags");
    }
    set itemFlags(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "itemFlags", value);
    }

}

export class Area extends DocRecord {
    get signature(): string {
        return this.core.getText(this.handle, this.record, this.index, "signature");
    }

    get version(): string {
        return this.core.getText(this.handle, this.record, this.index, "version");
    }

    get wed(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "wed");
    }
    set wed(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "wed", value);
    }

    get lastSaved(): number {
        return this.core.getInt(this.handle, this.record, this.index, "lastSaved");
    }
    set lastSaved(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "lastSaved", value);
    }

    get areaFlags(): number {
        return this.core.getInt(this.handle, this.record, this.index, "areaFlags");
    }
    set areaFlags(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "areaFlags", value);
    }

    get northArea(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "northArea");
    }
    set northArea(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "northArea", value);
    }

    get northFlags(): number {
        return this.core.getInt(this.handle, this.record, this.index, "northFlags");
    }
    set northFlags(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "northFlags", value);
    }

    get eastArea(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "eastArea");
    }
    set eastArea(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "eastArea", value);
    }

    get eastFlags(): number {
        return this.core.getInt(this.handle, this.record, this.index, "eastFlags");
    }
    set eastFlags(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "eastFlags", value);
    }

    get southArea(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "southArea");
    }
    set southArea(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "southArea", value);
    }

    get southFlags(): number {
        return this.core.getInt(this.handle, this.record, this.index, "southFlags");
    }
    set southFlags(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "southFlags", value);
    }

    get westArea(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "westArea");
    }
    set westArea(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "westArea", value);
    }

    get westFlags(): number {
        return this.core.getInt(this.handle, this.record, this.index, "westFlags");
    }
    set westFlags(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "westFlags", value);
    }

    get areaTypeFlags(): number {
        return this.core.getInt(this.handle, this.record, this.index, "areaTypeFlags");
    }
    set areaTypeFlags(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "areaTypeFlags", value);
    }

    get rainProbability(): number {
        return this.core.getInt(this.handle, this.record, this.index, "rainProbability");
    }
    set rainProbability(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "rainProbability", value);
    }

    get snowProbability(): number {
        return this.core.getInt(this.handle, this.record, this.index, "snowProbability");
    }
    set snowProbability(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "snowProbability", value);
    }

    get fogProbability(): number {
        return this.core.getInt(this.handle, this.record, this.index, "fogProbability");
    }
    set fogProbability(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "fogProbability", value);
    }

    get lightningProbability(): number {
        return this.core.getInt(this.handle, this.record, this.index, "lightningProbability");
    }
    set lightningProbability(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "lightningProbability", value);
    }

    get windSpeed(): number {
        return this.core.getInt(this.handle, this.record, this.index, "windSpeed");
    }
    set windSpeed(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "windSpeed", value);
    }

    get actorsOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "actorsOffset");
    }

    get actorsCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "actorsCount");
    }

    get regionsCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "regionsCount");
    }

    get regionsOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "regionsOffset");
    }

    get spawnPointsOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "spawnPointsOffset");
    }

    get spawnPointsCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "spawnPointsCount");
    }

    get entrancesOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "entrancesOffset");
    }

    get entrancesCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "entrancesCount");
    }

    get containersOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "containersOffset");
    }

    get containersCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "containersCount");
    }

    get itemsCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "itemsCount");
    }

    get itemsOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "itemsOffset");
    }

    get verticesOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "verticesOffset");
    }

    get verticesCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "verticesCount");
    }

    get ambientsCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "ambientsCount");
    }

    get ambientsOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "ambientsOffset");
    }

    get variablesOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "variablesOffset");
    }

    get variablesCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "variablesCount");
    }

    get tiledObjectFlagsOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "tiledObjectFlagsOffset");
    }
    set tiledObjectFlagsOffset(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "tiledObjectFlagsOffset", value);
    }

    get tiledObjectFlagsCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "tiledObjectFlagsCount");
    }
    set tiledObjectFlagsCount(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "tiledObjectFlagsCount", value);
    }

    get script(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "script");
    }
    set script(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "script", value);
    }

    get exploredBitmaskSize(): number {
        return this.core.getInt(this.handle, this.record, this.index, "exploredBitmaskSize");
    }

    get exploredBitmaskOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "exploredBitmaskOffset");
    }

    get doorsCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "doorsCount");
    }

    get doorsOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "doorsOffset");
    }

    get animationsCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "animationsCount");
    }

    get animationsOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "animationsOffset");
    }

    get tiledObjectsCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "tiledObjectsCount");
    }

    get tiledObjectsOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "tiledObjectsOffset");
    }

    get songEntriesOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "songEntriesOffset");
    }

    get restInterruptionsOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "restInterruptionsOffset");
    }

    get automapNotesOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "automapNotesOffset");
    }

    get automapNotesCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "automapNotesCount");
    }

    get projectileTrapsOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "projectileTrapsOffset");
    }

    get projectileTrapsCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "projectileTrapsCount");
    }

    get restMovieDay(): string {
        return this.core.getText(this.handle, this.record, this.index, "restMovieDay");
    }
    set restMovieDay(value: string) {
        this.core.setText(this.handle, this.record, this.index, "restMovieDay", value);
    }

    get restMovieNight(): string {
        return this.core.getText(this.handle, this.record, this.index, "restMovieNight");
    }
    set restMovieNight(value: string) {
        this.core.setText(this.handle, this.record, this.index, "restMovieNight", value);
    }

    get unused(): number[] {
        return this.core.getInts(this.handle, this.record, this.index, "unused");
    }
    set unused(value: number[]) {
        this.core.setInts(this.handle, this.record, this.index, "unused", value);
    }

    get containers(): AreaContainer[] {
        return Array.from({ length: this.core.count(this.handle, 1) }, (_, i) => new AreaContainer(this.core, this.handle, 1, i));
    }

    get items(): AreaItem[] {
        return Array.from({ length: this.core.count(this.handle, 2) }, (_, i) => new AreaItem(this.core, this.handle, 2, i));
    }

    /** Container `index`'s range of the item table, as [first, count]. */
    containerItems(index: number): [number, number] {
        const [first, count] = this.core.containerItems(this.handle, index);
        return [first ?? 0, count ?? 0];
    }

    /** Removes item `index` of the item table and relinks the containers, as WeiDU's `DELETE_AREA_ITEM` does. */
    removeItem(index: number): void {
        this.core.removeItem(this.handle, index);
    }

    validate(): Finding[] {
        return this.core.validate(this.handle);
    }

    /** Stages the document if it changed since it was opened; returns whether it did. */
    commit(): boolean {
        return this.core.commit(this.handle);
    }

    close(): void {
        this.core.close(this.handle);
    }
}

export class AreaContainer extends DocRecord {
    get name(): string {
        return this.core.getText(this.handle, this.record, this.index, "name");
    }
    set name(value: string) {
        this.core.setText(this.handle, this.record, this.index, "name", value);
    }

    get x(): number {
        return this.core.getInt(this.handle, this.record, this.index, "x");
    }
    set x(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "x", value);
    }

    get y(): number {
        return this.core.getInt(this.handle, this.record, this.index, "y");
    }
    set y(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "y", value);
    }

    get containerType(): number {
        return this.core.getInt(this.handle, this.record, this.index, "containerType");
    }
    set containerType(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "containerType", value);
    }

    get lockDifficulty(): number {
        return this.core.getInt(this.handle, this.record, this.index, "lockDifficulty");
    }
    set lockDifficulty(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "lockDifficulty", value);
    }

    get flags(): number {
        return this.core.getInt(this.handle, this.record, this.index, "flags");
    }
    set flags(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "flags", value);
    }

    get trapDetectionDifficulty(): number {
        return this.core.getInt(this.handle, this.record, this.index, "trapDetectionDifficulty");
    }
    set trapDetectionDifficulty(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "trapDetectionDifficulty", value);
    }

    get trapRemovalDifficulty(): number {
        return this.core.getInt(this.handle, this.record, this.index, "trapRemovalDifficulty");
    }
    set trapRemovalDifficulty(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "trapRemovalDifficulty", value);
    }

    get isTrapped(): number {
        return this.core.getInt(this.handle, this.record, this.index, "isTrapped");
    }
    set isTrapped(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "isTrapped", value);
    }

    get trapDetected(): number {
        return this.core.getInt(this.handle, this.record, this.index, "trapDetected");
    }
    set trapDetected(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "trapDetected", value);
    }

    get trapLaunchX(): number {
        return this.core.getInt(this.handle, this.record, this.index, "trapLaunchX");
    }
    set trapLaunchX(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "trapLaunchX", value);
    }

    get trapLaunchY(): number {
        return this.core.getInt(this.handle, this.record, this.index, "trapLaunchY");
    }
    set trapLaunchY(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "trapLaunchY", value);
    }

    get boundingBox(): number[] {
        return this.core.getInts(this.handle, this.record, this.index, "boundingBox");
    }
    set boundingBox(value: number[]) {
        this.core.setInts(this.handle, this.record, this.index, "boundingBox", value);
    }

    get firstItemIndex(): number {
        return this.core.getInt(this.handle, this.record, this.index, "firstItemIndex");
    }

    get itemCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "itemCount");
    }

    get trapScript(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "trapScript");
    }
    set trapScript(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "trapScript", value);
    }

    get firstVertexIndex(): number {
        return this.core.getInt(this.handle, this.record, this.index, "firstVertexIndex");
    }
    set firstVertexIndex(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "firstVertexIndex", value);
    }

    get vertexCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "vertexCount");
    }
    set vertexCount(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "vertexCount", value);
    }

    get triggerRange(): number {
        return this.core.getInt(this.handle, this.record, this.index, "triggerRange");
    }
    set triggerRange(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "triggerRange", value);
    }

    get owner(): string {
        return this.core.getText(this.handle, this.record, this.index, "owner");
    }
    set owner(value: string) {
        this.core.setText(this.handle, this.record, this.index, "owner", value);
    }

    get keyItem(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "keyItem");
    }
    set keyItem(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "keyItem", value);
    }

    get breakDifficulty(): number {
        return this.core.getInt(this.handle, this.record, this.index, "breakDifficulty");
    }
    set breakDifficulty(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "breakDifficulty", value);
    }

    get lockpickString(): number {
        return this.core.getInt(this.handle, this.record, this.index, "lockpickString");
    }
    set lockpickString(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "lockpickString", value);
    }

    get unused(): number[] {
        return this.core.getInts(this.handle, this.record, this.index, "unused");
    }
    set unused(value: number[]) {
        this.core.setInts(this.handle, this.record, this.index, "unused", value);
    }

}

export class AreaItem extends DocRecord {
    get item(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "item");
    }
    set item(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "item", value);
    }

    get expirationTime(): number {
        return this.core.getInt(this.handle, this.record, this.index, "expirationTime");
    }
    set expirationTime(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "expirationTime", value);
    }

    get quantity1(): number {
        return this.core.getInt(this.handle, this.record, this.index, "quantity1");
    }
    set quantity1(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "quantity1", value);
    }

    get quantity2(): number {
        return this.core.getInt(this.handle, this.record, this.index, "quantity2");
    }
    set quantity2(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "quantity2", value);
    }

    get quantity3(): number {
        return this.core.getInt(this.handle, this.record, this.index, "quantity3");
    }
    set quantity3(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "quantity3", value);
    }

    get flags(): number {
        return this.core.getInt(this.handle, this.record, this.index, "flags");
    }
    set flags(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "flags", value);
    }

}

export class Store extends DocRecord {
    get signature(): string {
        return this.core.getText(this.handle, this.record, this.index, "signature");
    }

    get version(): string {
        return this.core.getText(this.handle, this.record, this.index, "version");
    }

    get type(): number {
        return this.core.getInt(this.handle, this.record, this.index, "type");
    }
    set type(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "type", value);
    }

    get name(): number {
        return this.core.getInt(this.handle, this.record, this.index, "name");
    }
    set name(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "name", value);
    }

    get flags(): number {
        return this.core.getInt(this.handle, this.record, this.index, "flags");
    }
    set flags(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "flags", value);
    }

    get sellMarkup(): number {
        return this.core.getInt(this.handle, this.record, this.index, "sellMarkup");
    }
    set sellMarkup(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "sellMarkup", value);
    }

    get buyMarkup(): number {
        return this.core.getInt(this.handle, this.record, this.index, "buyMarkup");
    }
    set buyMarkup(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "buyMarkup", value);
    }

    get depreciation(): number {
        return this.core.getInt(this.handle, this.record, this.index, "depreciation");
    }
    set depreciation(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "depreciation", value);
    }

    get chanceOfStealFailure(): number {
        return this.core.getInt(this.handle, this.record, this.index, "chanceOfStealFailure");
    }
    set chanceOfStealFailure(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "chanceOfStealFailure", value);
    }

    get capacity(): number {
        return this.core.getInt(this.handle, this.record, this.index, "capacity");
    }
    set capacity(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "capacity", value);
    }

    get unused1(): number[] {
        return this.core.getInts(this.handle, this.record, this.index, "unused1");
    }
    set unused1(value: number[]) {
        this.core.setInts(this.handle, this.record, this.index, "unused1", value);
    }

    get buyOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "buyOffset");
    }

    get buyCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "buyCount");
    }

    get itemsOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "itemsOffset");
    }

    get itemsCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "itemsCount");
    }

    get lore(): number {
        return this.core.getInt(this.handle, this.record, this.index, "lore");
    }
    set lore(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "lore", value);
    }

    get identificationPrice(): number {
        return this.core.getInt(this.handle, this.record, this.index, "identificationPrice");
    }
    set identificationPrice(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "identificationPrice", value);
    }

    get rumorsTavern(): string {
        return this.core.getText(this.handle, this.record, this.index, "rumorsTavern");
    }
    set rumorsTavern(value: string) {
        this.core.setText(this.handle, this.record, this.index, "rumorsTavern", value);
    }

    get drinksOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "drinksOffset");
    }

    get drinksCounts(): number {
        return this.core.getInt(this.handle, this.record, this.index, "drinksCounts");
    }

    get rumorsTemple(): string {
        return this.core.getText(this.handle, this.record, this.index, "rumorsTemple");
    }
    set rumorsTemple(value: string) {
        this.core.setText(this.handle, this.record, this.index, "rumorsTemple", value);
    }

    get roomFlags(): number {
        return this.core.getInt(this.handle, this.record, this.index, "roomFlags");
    }
    set roomFlags(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "roomFlags", value);
    }

    get roomPricePeasant(): number {
        return this.core.getInt(this.handle, this.record, this.index, "roomPricePeasant");
    }
    set roomPricePeasant(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "roomPricePeasant", value);
    }

    get roomPriceMerchant(): number {
        return this.core.getInt(this.handle, this.record, this.index, "roomPriceMerchant");
    }
    set roomPriceMerchant(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "roomPriceMerchant", value);
    }

    get roomPriceNoble(): number {
        return this.core.getInt(this.handle, this.record, this.index, "roomPriceNoble");
    }
    set roomPriceNoble(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "roomPriceNoble", value);
    }

    get roomPriceRoyal(): number {
        return this.core.getInt(this.handle, this.record, this.index, "roomPriceRoyal");
    }
    set roomPriceRoyal(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "roomPriceRoyal", value);
    }

    get curesOffset(): number {
        return this.core.getInt(this.handle, this.record, this.index, "curesOffset");
    }

    get curesCount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "curesCount");
    }

    get unused2(): number[] {
        return this.core.getInts(this.handle, this.record, this.index, "unused2");
    }
    set unused2(value: number[]) {
        this.core.setInts(this.handle, this.record, this.index, "unused2", value);
    }

    get items(): StoreItem[] {
        return Array.from({ length: this.core.count(this.handle, 1) }, (_, i) => new StoreItem(this.core, this.handle, 1, i));
    }

    /** Removes item for sale `index`, as WeiDU's `DELETE_STORE_ITEM` does. */
    removeItem(index: number): void {
        this.core.removeItem(this.handle, index);
    }

    validate(): Finding[] {
        return this.core.validate(this.handle);
    }

    /** Stages the document if it changed since it was opened; returns whether it did. */
    commit(): boolean {
        return this.core.commit(this.handle);
    }

    close(): void {
        this.core.close(this.handle);
    }
}

export class StoreItem extends DocRecord {
    get name(): Resref {
        return this.core.getText(this.handle, this.record, this.index, "name");
    }
    set name(value: Resref) {
        this.core.setText(this.handle, this.record, this.index, "name", value);
    }

    get expirationTime(): number {
        return this.core.getInt(this.handle, this.record, this.index, "expirationTime");
    }
    set expirationTime(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "expirationTime", value);
    }

    get charges1(): number {
        return this.core.getInt(this.handle, this.record, this.index, "charges1");
    }
    set charges1(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "charges1", value);
    }

    get charges2(): number {
        return this.core.getInt(this.handle, this.record, this.index, "charges2");
    }
    set charges2(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "charges2", value);
    }

    get charges3(): number {
        return this.core.getInt(this.handle, this.record, this.index, "charges3");
    }
    set charges3(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "charges3", value);
    }

    get flags(): number {
        return this.core.getInt(this.handle, this.record, this.index, "flags");
    }
    set flags(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "flags", value);
    }

    get amount(): number {
        return this.core.getInt(this.handle, this.record, this.index, "amount");
    }
    set amount(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "amount", value);
    }

    get infinite(): number {
        return this.core.getInt(this.handle, this.record, this.index, "infinite");
    }
    set infinite(value: number) {
        this.core.setInt(this.handle, this.record, this.index, "infinite", value);
    }

}

/** Where an added or replacing creature item goes, as WeiDU's `ADD_CRE_ITEM` takes it. */
export interface CreItemPlacement {
    /** Candidate slots, the first empty one taken (or the first, its item moved to the inventory). */
    readonly slots: readonly number[];
    readonly charges?: readonly [number, number, number];
    readonly flags?: number;
    /** Into a weapon slot, make it the selected weapon. */
    readonly equip?: boolean;
    /** With `equip`, move the shield to the inventory first. */
    readonly twoHanded?: boolean;
}

function placement(resref: Resref, options: CreItemPlacement): NativeItemPlacement {
    return {
        resref,
        charges: options.charges ?? [0, 0, 0],
        flags: options.flags ?? 0,
        slots: options.slots,
        equip: options.equip ?? false,
        twoHanded: options.twoHanded ?? false,
    };
}

/** An install opened for a mod: its resources and documents, and the component's staged writes. */
export class Game {
    readonly native: NativeCore;

    private constructor(native: NativeCore) {
        this.native = native;
    }

    /** Opens the install; throws when the addon was built from other spec exports than these types. */
    static open(gameDir: string): Game {
        return new Game(loadAddon().Core.open(gameDir, SCHEMA_HASH));
    }

    /** The readable resources of a type, by upper-case resref, sorted. */
    names(ext: string): string[] {
        return this.native.list(ext);
    }

    /** Whether a resource can be read, as WeiDU's `FILE_EXISTS_IN_GAME` answers. */
    exists(resref: string, ext: string): boolean {
        return this.native.exists(resref, ext);
    }

    read(resref: string, ext: string): Uint8Array {
        return this.native.read(resref, ext);
    }

    /** The readable items' resrefs, sorted. */
    itemNames(): string[] {
        return this.native.list("itm");
    }

    /** Opens one item; close it when done. */
    item(resref: string): Item {
        return new Item(this.native, this.native.openDoc(resref, "itm"), 0, 0);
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

    creature(resref: string): Creature {
        return new Creature(this.native, this.native.openDoc(resref, "cre"), 0, 0);
    }

    area(resref: string): Area {
        return new Area(this.native, this.native.openDoc(resref, "are"), 0, 0);
    }

    store(resref: string): Store {
        return new Store(this.native, this.native.openDoc(resref, "sto"), 0, 0);
    }

    /** Appends a string to `dialog.tlk` (an identical existing one is reused, as WeiDU's `SAY`); returns the strref. */
    tlkAppend(text: string): number {
        return this.native.tlkAppend(Buffer.from(text, "utf8"));
    }

    /** Removes a resource's `chitin.key` entries, as WeiDU's `DISABLE_FROM_KEY`; the KEY is written only when one goes. */
    keyDisable(resref: string, ext: string): number {
        return this.native.keyDisable(resref, ext);
    }

    /** Stages a resource's new bytes from a text pass the host runs (DLG, BCS). */
    stageBytes(resref: string, ext: string, bytes: Uint8Array): void {
        this.native.stageBytes(resref, ext, bytes);
    }
}
