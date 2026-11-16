<script lang="ts">
    import { tick, untrack } from "svelte";
    import { childStates, type ConversationTree, type ConvState, type ConvReply } from "./conversation-tree";
    import Badge from "./Badge.svelte";
    import LowIntChip from "./LowIntChip.svelte";
    import { optionRemoveLockReason } from "./inspector-edit";
    import { ariaPositions, flattenRows, rowAriaLevel, type FlatRow } from "./tree-rows";
    import { visibleRange } from "../../virtual-window";

    // Conversation-flow tree (built by conversation-tree.ts). Renders states and
    // their player replies as a nested outline; clicking a state selects it for the
    // shared Inspector, clicking a cross-file leaf jumps to that dialog's tab, and
    // clicking a "shown elsewhere" ref selects the expanded copy.
    let { tree, selectedId, selectedChoiceId, editingChoiceId, editingStateId, renamingStateId, highlightedBranchKey, collapsed, editableStateIds, deletableStateIds, ssl, onSelect, onSelectReply, onSelectBranch, onBeginEditReply, onCommitEditReply, onCancelEditReply, onBeginEditState, onCommitEditState, onCancelEditState, onBeginRenameState, onCommitRenameState, onCancelRenameState, onToggle, onExpand, onGoToSource, onJump, onContext, onReplyContext, onAddReply, onRemoveReply, onAddChildNode, onDeleteState, searchHits, currentMatchKey, searchActive }: {
        tree: ConversationTree;
        selectedId?: string | null;
        /** The key of the currently highlighted if/else branch (set by clicking a branch line), or null. Every
            row whose branchKey starts with this key renders highlighted. */
        highlightedBranchKey?: string | null;
        /** The individually-selected option's choice id (within the selected state), or null when a whole
            state is selected. Highlights that option row. */
        selectedChoiceId?: string | null;
        /** The option currently being edited inline (its text renders as an input), or null. */
        editingChoiceId?: string | null;
        /** The state whose NPC line is being edited inline (its line renders as an input), or null. */
        editingStateId?: string | null;
        /** The state whose node id is being renamed inline (its id label renders as an input), or null.
            Mutually exclusive with editingStateId/editingChoiceId - only one inline edit runs at a time. */
        renamingStateId?: string | null;
        /** Ids of collapsed states (default expanded). Owned by the parent so the
            toolbar's expand-all / collapse-all can drive it. */
        collapsed: Set<string>;
        /** Ids of structurally-editable states (D, or a faithful non-derived SSL node). Only these
            get the inline option add ("+")/remove ("x") and the node add-child ("+")/delete ("-"). */
        editableStateIds: Set<string>;
        /** Ids of states that can be deleted now (no un-cleanable inbound refs). The node "-" is enabled
            for these and shown disabled (with a tooltip) for other editable states. */
        deletableStateIds: Set<string>;
        /** True for a Fallout SSL dialogue: a conditional option's remove is shown disabled, because
            the save path does not rewrite its `if` wrapper (mirrors the inspector). */
        ssl: boolean;
        onSelect: (stateId: string) => void;
        /** Select an individual option: highlights it and reveals it in the docked Inspector. */
        onSelectReply: (stateId: string, choiceId: string) => void;
        /** Click a branch line: select the owner state AND highlight that branch (its line + options) in the
            tree. `branchKey` is the branch's path key (undefined for a top-level unconditional line, which then
            just selects the state with no branch highlight). */
        onSelectBranch: (stateId: string, branchKey: string | undefined) => void;
        /** Enter inline text edit on an option (double-click / Enter / F2). */
        onBeginEditReply: (stateId: string, choiceId: string) => void;
        /** Commit an inline edit with the new text. */
        onCommitEditReply: (stateId: string, choiceId: string, value: string) => void;
        /** Abandon an inline edit (Escape). */
        onCancelEditReply: () => void;
        /** Enter inline edit on a state's NPC line (double-click the line / F2 on the row). */
        onBeginEditState: (stateId: string) => void;
        /** Commit an inline NPC-line edit with the new text. */
        onCommitEditState: (stateId: string, value: string) => void;
        /** Abandon an inline NPC-line edit (Escape). */
        onCancelEditState: () => void;
        /** Begin an inline node-id rename (F2 / double-click the id). Offered only for a structurally-editable
            state; a no-op elsewhere (the parent gates it). */
        onBeginRenameState: (stateId: string) => void;
        /** Commit an inline rename with the new id. */
        onCommitRenameState: (stateId: string, value: string) => void;
        /** Abandon an inline rename (Escape). */
        onCancelRenameState: () => void;
        onToggle: (stateId: string) => void;
        /** Un-collapse the given states so a reveal target inside a collapsed branch becomes visible. */
        onExpand: (stateIds: string[]) => void;
        /** Go to the source line for an offset (F4) - opens the .ssl/.d text editor at that position. */
        onGoToSource: (sourceOffset: number) => void;
        onJump: (file: string, stateId: string) => void;
        /** Right-click on a state row, at viewport coords - opens the parent's menu. */
        onContext: (stateId: string, x: number, y: number) => void;
        /** Right-click on a reply row: owner state id, choice id, its index and the
            owner's reply count (for move-up/down bounds), and viewport coords. */
        onReplyContext: (stateId: string, choiceId: string, index: number, count: number, x: number, y: number) => void;
        /** Inline "+": append an option to the state's flat option list. */
        onAddReply: (stateId: string) => void;
        /** Inline "x": remove an option from the state's flat option list. */
        onRemoveReply: (stateId: string, choiceId: string) => void;
        /** Node "+": add a connected child state (new option here -> new NPC state). */
        onAddChildNode: (stateId: string) => void;
        /** Node "-": delete this state (guarded/confirmed by the parent). */
        onDeleteState: (stateId: string) => void;
        /** Find-bar: row keys (state id | choice id | branch key) of all current search matches, highlighted.
            Undefined/empty when the find-bar is closed. See tree-search.ts for why the key namespaces don't collide. */
        searchHits?: Set<string>;
        /** Find-bar: the key of the currently-focused match, emphasized above the other hits. */
        currentMatchKey?: string | null;
        /** True while the find-bar is open. The find input owns keyboard focus (the user types + navigates
            matches there), so the focus-follows-selection effect must NOT steal focus onto each match's row -
            that would drop every character after the first as find-as-you-type moves the selection. */
        searchActive?: boolean;
    } = $props();

    let treeEl: HTMLDivElement | undefined = $state();
    let sizerEl: HTMLDivElement | undefined = $state();

    // Virtualization. The outline is one flat row list (tree-rows.ts) of which only the rows near the
    // viewport are mounted: the widest real dialog in the corpus is 3123 rows, and mounting them all is the
    // stall this exists to remove. ROW_H must equal the height every row kind is pinned to in the CSS below -
    // the window is pure arithmetic on it, so a row that renders taller would drift out of its slot.
    const ROW_H = 22;
    const OVERSCAN = 8;
    // eslint-disable-next-line prefer-const -- reassigned by the scroll handler and by ensureVisible
    let scrollTop = $state(0);
    // eslint-disable-next-line prefer-const -- reassigned via bind:clientHeight
    let viewportHeight = $state(600);

    const rows = $derived(flattenRows(tree.roots, collapsed, editableStateIds));
    const range = $derived(
        visibleRange({ scrollTop, viewportHeight, rowHeight: ROW_H, overscan: OVERSCAN, total: rows.length }),
    );
    const windowRows = $derived(rows.slice(range.start, range.end));
    // Row position by the id the rest of the component addresses rows with - a state's id or an option's
    // choice id, which are disjoint id spaces (see treeFocusId). Reveal, focus and arrow-nav all resolve
    // through this instead of querying the DOM, which now only holds the mounted window.
    const rowIndexById = $derived.by(() => {
        const byId = new Map<string, number>();
        for (const [index, row] of rows.entries()) {
            if (row.kind === "state") byId.set(row.state.id, index);
            else if (row.kind === "reply") byId.set(row.reply.id, index);
        }
        return byId;
    });
    // aria-posinset/aria-setsize per treeitem row. Both describe the set of siblings at one level under one
    // parent - the count assistive tech cannot take from the DOM, because the DOM holds only the window.
    const ariaPos = $derived(ariaPositions(rows));
    // The rows ArrowUp/Down step through, in screen order: state rows and option rows, exactly the set that
    // carries role="treeitem". Derived from the row list rather than the DOM so nav does not stop at the
    // edge of the mounted window.
    const navIds = $derived(
        rows.flatMap((row) => (row.kind === "state" ? [row.state.id] : row.kind === "reply" ? [row.reply.id] : [])),
    );

    // Scroll the row at `index` just inside the viewport. Used before focusing, since an unmounted row has
    // no element to focus.
    function ensureVisible(index: number): void {
        if (index < 0 || !treeEl) return;
        // Rows sit inside `.sizer`, which begins below the tree's own top padding, so a row's scroll offset
        // is that offset plus its slot. Read rather than hardcoded: the padding lives in the CSS below.
        const top = (sizerEl?.offsetTop ?? 0) + index * ROW_H;
        const at = treeEl.scrollTop;
        const target =
            top < at ? top : top + ROW_H > at + treeEl.clientHeight ? top + ROW_H - treeEl.clientHeight : undefined;
        if (target === undefined) return;
        treeEl.scrollTop = target;
        // The tracked offset too, not just the DOM one: the window is derived from `scrollTop`, which the
        // scroll EVENT otherwise updates - and that event lands after the microtask `focusRow` waits on, so a
        // reveal would look for its row before the window that holds it had been recomputed.
        scrollTop = target;
    }
    function rowElement(id: string): HTMLElement | null {
        return treeEl?.querySelector<HTMLElement>(`[data-sid="${CSS.escape(id)}"], [data-choice="${CSS.escape(id)}"]`) ?? null;
    }
    // Put DOM focus on a row, scrolling it into the window first and waiting for that render - the single
    // path for every focus move, because a row outside the window is not in the DOM to focus.
    function focusRow(id: string): void {
        const index = rowIndexById.get(id);
        if (index === undefined) return;
        ensureVisible(index);
        void tick().then(() => {
            const el = rowElement(id);
            if (el && el !== el.ownerDocument.activeElement) el.focus();
        });
    }

    // Search-highlight helpers: a row is a hit when its key is in searchHits; the current match is emphasized.
    // Keyed by state id (node/flat-line rows), choice id (option rows), or branch key (branch-line rows).
    function isHit(key: string | undefined): boolean {
        return Boolean(key && searchHits?.has(key));
    }
    function isCurrent(key: string | undefined): boolean {
        return Boolean(key && currentMatchKey === key);
    }

    // A row belongs to the highlighted branch when its branchKey starts with the clicked branch's key - so an
    // outer branch's highlight also covers every row of its nested sub-branches (keys are `parent...child`).
    function inBranch(key: string | undefined): boolean {
        return Boolean(highlightedBranchKey && key && key.startsWith(highlightedBranchKey));
    }

    // Ancestor state ids on the path to a target's first (expanded) occurrence in the tree, or null if it is
    // not an expanded node here (only a ref, or cross-file). Walks the conversation nesting - flat replies
    // and branch replies alike - so reveal() can un-collapse exactly the branches hiding the target.
    function ancestorsOf(targetId: string): string[] | null {
        const find = (s: ConvState, acc: string[]): string[] | null => {
            if (s.id === targetId) return acc;
            const next = [...acc, s.id];
            for (const k of childStates(s)) {
                const p = find(k, next);
                if (p) return p;
            }
            return null;
        };
        for (const root of tree.roots) {
            const p = find(root, []);
            if (p) return p;
        }
        return null;
    }
    // Scroll a state's row into view (a ref/jump may target a node far elsewhere in the tree). If the target
    // sits inside a collapsed branch it is absent from the DOM, so first un-collapse its ancestors (via the
    // parent) and scroll after the re-render - otherwise a "shown elsewhere" jump silently does nothing.
    function reveal(id: string): void {
        const collapsedAncestors = ancestorsOf(id)?.filter((a) => collapsed.has(a)) ?? [];
        if (collapsedAncestors.length > 0) {
            // Expanding changes the row list, so the target's index only exists after the re-derive.
            onExpand(collapsedAncestors);
            void tick().then(() => ensureVisible(rowIndexById.get(id) ?? -1));
        } else {
            ensureVisible(rowIndexById.get(id) ?? -1);
        }
    }
    // Reveal whatever is selected whenever the SELECTION changes: covers clicking a ref leaf, a cross-file jump
    // landing on a freshly-rendered tab, and selection driven from the graph view. `reveal` reads `collapsed`
    // (to find collapsed ancestors) and `tree` (to walk them), so it must run UNTRACKED - otherwise the effect
    // also depends on `collapsed`, and collapsing an ancestor of the selection re-runs it and immediately
    // re-expands the branch the user just closed. Only `selectedId`, read outside untrack, is a dependency.
    $effect(() => {
        const id = selectedId;
        if (id) untrack(() => reveal(id));
    });

    // Roving-tabindex keyboard navigation (WAI-ARIA tree pattern): exactly one row - a state row OR a
    // selectable option row - is in the tab order at a time. ArrowUp/Down move selection between visible rows
    // (see onRowKeydown / onReplyRowKeydown), ArrowLeft/Right expand/collapse a state. `treeFocusId` holds the
    // roving row's id, which is a state's data-sid or an option's data-choice (disjoint id spaces). Defaults
    // to the selection, else the first root.
    // DERIVED from the selection so focus and selection never decouple: the single roving-tabindex row is
    // always the selected one (an option's choice id when an option is selected, else the state, else the first
    // root). Previously this was independent state that drifted when a click landed on an inner button (which
    // stole focus from its row) - so selection said A while the tab stop stayed on B.
    const treeFocusId = $derived(selectedChoiceId ?? selectedId ?? tree.roots[0]?.id);
    // Focus follows selection: whenever the selection changes (a click - including on an inner button that would
    // otherwise keep focus to itself - or a jump/arrow move), move DOM focus onto the selected row so keyboard
    // nav resumes there. Skipped while an inline edit/rename owns focus (its input must keep it); the effect only
    // re-runs on a selection change, so it never steals focus from the docked inspector while you type there.
    $effect(() => {
        if (searchActive || editingChoiceId || editingStateId || renamingStateId) return;
        const id = selectedChoiceId ?? selectedId;
        if (id) focusRow(id);
    });

    // ArrowUp/Down step through state rows and option rows in screen order (see navIds), which interleave
    // exactly as they read - Down off a state steps into its first option, Down off the last option steps to
    // the next state. A collapsed state contributes no descendants to the row list, so this walks only what
    // the user can see.
    // Move SELECTION (not just focus) to the neighbouring row so the docked inspector follows the keyboard,
    // matching a click. Selecting is enough to move focus: the selection effect above routes through
    // focusRow, which scrolls the target into the window first.
    function moveNav(currentId: string, dir: 1 | -1): void {
        const nextId = navIds[navIds.indexOf(currentId) + dir];
        if (nextId === undefined) return;
        const row = rows[rowIndexById.get(nextId) ?? -1];
        if (row?.kind === "reply") onSelectReply(row.ownerId, row.reply.id);
        else if (row?.kind === "state") onSelect(row.state.id);
    }
    function onRowKeydown(e: KeyboardEvent, st: ConvState): void {
        const hasKids = st.replies.length > 0 || (st.branches?.length ?? 0) > 0;
        const open = !collapsed.has(st.id);
        switch (e.key) {
            case " ":
                e.preventDefault();
                onSelect(st.id);
                break;
            case "F2":
                // F2 renames the NODE (its NodeXXX/id), the file-explorer convention - NOT the NPC line (that
                // stays on Enter/E and double-click). Offered only for a structurally-editable state; a no-op
                // on a read-only/derived node (the parent gates onBeginRenameState the same way).
                if (editableStateIds.has(st.id)) {
                    e.preventDefault();
                    onBeginRenameState(st.id);
                }
                break;
            case "Enter":
            case "e":
            case "E":
                // Enter/E edit this state's NPC line inline (parity with double-clicking the line). Only a
                // flat, text-editable state has an inline-editable line; a bundle node (line lives per-branch)
                // or a locked node has none, so Enter falls back to select there and E is a no-op.
                if (!st.branches && st.textEditable) {
                    e.preventDefault();
                    onBeginEditState(st.id);
                } else if (e.key === "Enter") {
                    e.preventDefault();
                    onSelect(st.id);
                }
                break;
            case "F4":
                // Go to this state's source line in the .ssl/.d text editor. Absent for a synthetic/derived
                // or pending-new state (no source span) - then a no-op.
                if (st.sourceOffset != null) {
                    e.preventDefault();
                    onGoToSource(st.sourceOffset);
                }
                break;
            case "ArrowDown":
                e.preventDefault();
                moveNav(st.id, 1);
                break;
            case "ArrowUp":
                e.preventDefault();
                moveNav(st.id, -1);
                break;
            case "ArrowRight":
                // Expand a collapsed row with children.
                if (hasKids && !open) {
                    e.preventDefault();
                    onToggle(st.id);
                }
                break;
            case "ArrowLeft":
                // Collapse an open row with children.
                if (hasKids && open) {
                    e.preventDefault();
                    onToggle(st.id);
                }
                break;
        }
    }

    // Hover tooltip for a conversation line. `label` (the state id, e.g. NodeXXX) is ALWAYS shown - it is the
    // id we dropped from the inline row, surfaced here on the text the writer hovers. `text` (the full line)
    // is appended ONLY when the line is actually clipped (rendered width exceeds the box) - a line that fits
    // would just echo the visible text. Re-checks on resize, since clipping depends on the available width.
    // Option text passes no label (an option has no NodeXXX), so it stays label-less: tooltip only when clipped.
    function clipTitle(el: HTMLElement, param: { text?: string; label?: string }) {
        let current = param;
        function sync(): void {
            const { text, label } = current;
            const clipped = el.scrollWidth > el.clientWidth;
            const parts = [label, clipped && text ? text : undefined].filter(Boolean);
            if (parts.length > 0) el.title = parts.join(" - ");
            else el.removeAttribute("title");
        }
        const ro = new ResizeObserver(sync);
        ro.observe(el);
        sync();
        return {
            update(next: { text?: string; label?: string }): void {
                current = next;
                sync();
            },
            destroy(): void {
                ro.disconnect();
            },
        };
    }

    // Inline option-text editing. The edited option renders an <input>; Enter and blur commit, Escape
    // cancels. Enter/Escape route THROUGH blur (they call the input's blur()), so there is exactly one
    // commit/cancel path and no Enter-then-blur double fire. `escaped` carries the Escape intent across to
    // the blur handler; only one option edits at a time (editingChoiceId is single), so one flag suffices.
    let escaped = false;
    // Set when the edit ends via Enter/Escape (a keyboard commit) rather than a click-away blur: it tells
    // the blur handler to hand focus back to the just-edited row/option so Up/Down keep working. A
    // click-away commit leaves focus wherever the pointer put it.
    let keyboardCommit = false;
    // After a keyboard-committed inline edit, the input blurs to <body> and the arrow keys stop working
    // (nothing focused handles them). Once the edit's input unmounts (editingChoiceId/editingStateId cleared
    // by the parent), return focus to that option's button / state row so keyboard nav resumes where it left.
    let refocusChoiceId = $state<string>();
    let refocusStateId = $state<string>();
    $effect(() => {
        if (refocusChoiceId != null && editingChoiceId == null) {
            const id = refocusChoiceId;
            refocusChoiceId = undefined;
            focusRow(id);
        }
        // Wait for BOTH inline-state edits to clear (NPC-line edit AND rename) before refocusing the row - only
        // one is ever active, so this returns focus once whichever finished unmounts its input.
        if (refocusStateId != null && editingStateId == null && renamingStateId == null) {
            const id = refocusStateId;
            refocusStateId = undefined;
            focusRow(id);
        }
    });
    function autofocusSelect(el: HTMLInputElement) {
        el.focus();
        el.select();
    }
    function onEditKeydown(e: KeyboardEvent & { currentTarget: HTMLInputElement }): void {
        if (e.key === "Enter") {
            e.preventDefault();
            keyboardCommit = true;
            e.currentTarget.blur();
        } else if (e.key === "Escape") {
            e.preventDefault();
            escaped = true;
            keyboardCommit = true;
            e.currentTarget.blur();
        }
    }
    function onEditBlur(stateId: string, choiceId: string, e: FocusEvent & { currentTarget: HTMLInputElement }): void {
        const refocus = keyboardCommit;
        keyboardCommit = false;
        if (escaped) {
            escaped = false;
            onCancelEditReply();
        } else {
            onCommitEditReply(stateId, choiceId, e.currentTarget.value);
        }
        if (refocus) refocusChoiceId = choiceId;
    }
    // NPC-line inline edit blur - the state counterpart of onEditBlur. Shares onEditKeydown and the single
    // `escaped`/`keyboardCommit` flags (only one inline edit, state OR option, is ever active at once).
    function onStateEditBlur(stateId: string, e: FocusEvent & { currentTarget: HTMLInputElement }): void {
        const refocus = keyboardCommit;
        keyboardCommit = false;
        if (escaped) {
            escaped = false;
            onCancelEditState();
        } else {
            onCommitEditState(stateId, e.currentTarget.value);
        }
        if (refocus) refocusStateId = stateId;
    }
    // Node-id rename inline edit blur - mirrors onStateEditBlur but commits the new id (not line text). Shares
    // onEditKeydown and the single escaped/keyboardCommit flags (rename is mutually exclusive with the text
    // edits). On a keyboard commit, refocus the row through the same refocusStateId path.
    function onRenameBlur(stateId: string, e: FocusEvent & { currentTarget: HTMLInputElement }): void {
        const refocus = keyboardCommit;
        keyboardCommit = false;
        if (escaped) {
            escaped = false;
            onCancelRenameState();
        } else {
            onCommitRenameState(stateId, e.currentTarget.value);
        }
        if (refocus) refocusStateId = stateId;
    }
    // "Take" an option's transition: go to its destination state, the same as clicking the option's target
    // link. A nested/ref state selects and reveals (reveal un-collapses its branch); a cross-file target jumps
    // to that dialog tab. A terminal (exit/combat) has no destination, so it is a no-op.
    function takeTransition(r: ConvReply): void {
        const t = r.target;
        if (t.kind === "state") {
            onSelect(t.node.id);
            reveal(t.node.id);
        } else if (t.kind === "ref") {
            onSelect(t.stateId);
            reveal(t.stateId);
        } else if (t.kind === "external" && t.jump) {
            onJump(t.jump.file, t.jump.stateId);
        }
    }
    // Keyboard on a focused option ROW, mirroring onRowKeydown for states: Space selects the option;
    // Enter/F2/E begin inline edit (Enter falls back to select when the option is not editable - a locked
    // SSL @N / read-only node has no inline input); G takes the transition (go to the target, like clicking
    // its link); ArrowUp/Down move to the neighbouring row. Double-click also edits (see the row markup).
    // A branch option's STRUCTURE is read-only, but its .msg text is editable (matching the inspector), so
    // Enter/F2/E begin an inline text edit whenever the text is editable (r.textEditable) - branch or flat alike;
    // a locked @N / read-only-derived line has no editable text, so Enter falls back to select.
    function onReplyRowKeydown(e: KeyboardEvent, ownerId: string, r: ConvReply): void {
        switch (e.key) {
            case " ":
                e.preventDefault();
                onSelectReply(ownerId, r.id);
                break;
            case "Enter":
            case "F2":
            case "e":
            case "E":
                e.preventDefault();
                if (r.textEditable) onBeginEditReply(ownerId, r.id);
                else if (e.key === "Enter") onSelectReply(ownerId, r.id);
                break;
            case "g":
            case "G":
                e.preventDefault();
                takeTransition(r);
                break;
            case "F4":
                // Go to this option's source statement in the .ssl/.d text editor. Absent for a pending
                // option (no source span yet) - then a no-op.
                if (r.sourceOffset != null) {
                    e.preventDefault();
                    onGoToSource(r.sourceOffset);
                }
                break;
            case "ArrowDown":
                e.preventDefault();
                moveNav(r.id, 1);
                break;
            case "ArrowUp":
                e.preventDefault();
                moveNav(r.id, -1);
                break;
        }
    }
    // Keydown on the focused NPC-line button: Enter/E begin the line edit (the button only renders when the line
    // is editable); F2 renames the NODE instead (parity with the row handler, so focus on the line and focus on
    // the row behave the same). stopPropagation keeps the row's own keydown from double-firing.
    function onLineKeydown(e: KeyboardEvent, stateId: string): void {
        if (e.key === "F2") {
            if (editableStateIds.has(stateId)) {
                e.preventDefault();
                e.stopPropagation();
                onBeginRenameState(stateId);
            }
        } else if (e.key === "Enter" || e.key === "e" || e.key === "E") {
            e.preventDefault();
            e.stopPropagation();
            onBeginEditState(stateId);
        }
    }
</script>

<!-- The outline scrolls itself so it owns the viewport its window is measured against. `.sizer` reserves the
     full height of the row list; only the rows near the viewport are mounted, each absolutely positioned at
     its index. `role="none"` on the sizer keeps the treeitems owned by the tree despite the wrapper. -->
<div
    class="tree"
    role="tree"
    aria-label="Conversation tree"
    bind:this={treeEl}
    bind:clientHeight={viewportHeight}
    onscroll={(e) => (scrollTop = e.currentTarget.scrollTop)}
>
    <div class="sizer" role="none" bind:this={sizerEl} style="height:{rows.length * ROW_H}px">
        {#each windowRows as row, i (row.key)}
            {@const top = (range.start + i) * ROW_H}
            {#if row.kind === "state"}
                {@render stateRow(row, top)}
            {:else if row.kind === "sayCont"}
                {@render sayContRow(row, top)}
            {:else if row.kind === "branchLine"}
                {@render branchLineRow(row, top)}
            {:else if row.kind === "reply"}
                {@render replyRow(row, top)}
            {:else}
                {@render addOptionRow(row, top)}
            {/if}
        {/each}
    </div>
</div>

{#snippet stateRow(row: Extract<FlatRow, { kind: "state" }>, top: number)}
    {@const st = row.state}
    {@const depth = row.depth}
    {@const hasChildren = st.replies.length > 0 || (st.branches?.length ?? 0) > 0 || (st.block?.length ?? 0) > 0}
    <!-- When an individual option of this state is selected (selectedChoiceId set), the option row carries the
         selection highlight (.rep.repsel) and the Inspector focuses that option - so the owner node is NOT
         highlighted here: only the option reads as selected. The node lights up only for a whole-state select. -->
    <div
        class="st"
        class:derived={st.derivedFrom}
        class:entry={st.isEntry}
        class:pending={st.pending}
        class:sel={st.id === selectedId && !selectedChoiceId}
        class:searchhit={isHit(st.id)}
        class:searchcurrent={isCurrent(st.id)}
        style="--lvl:{depth * 2}; top:{top}px"
        data-sid={st.id}
        role="treeitem"
        aria-level={rowAriaLevel(row)}
        aria-setsize={ariaPos.get(row.key)?.size}
        aria-posinset={ariaPos.get(row.key)?.pos}
        aria-selected={st.id === selectedId && !selectedChoiceId}
        aria-expanded={hasChildren ? !collapsed.has(st.id) : undefined}
        title={st.pending ? "Unsaved draft - this node isn't in the source file yet (it lands on the next save)" : undefined}
        tabindex={st.id === treeFocusId ? 0 : -1}
        onclick={() => onSelect(st.id)}
        oncontextmenu={(e) => (e.preventDefault(), onContext(st.id, e.clientX, e.clientY))}
        onkeydown={(e) => onRowKeydown(e, st)}
    >
        {#if hasChildren}
            <button
                class="caret"
                class:closed={collapsed.has(st.id)}
                title={collapsed.has(st.id) ? "Expand" : "Collapse"}
                tabindex={-1}
                aria-hidden="true"
                onclick={(e) => (e.stopPropagation(), onToggle(st.id))}>&#9656;</button
            >
        {:else}
            <span class="caret leafdot">&bull;</span>
        {/if}
        <!-- The node id (NodeXXX / D state id) is shown inline as the row's identity handle: the writer sees
             which node they are on and can rename it here. Dimmed + monospace so it stays secondary to the
             dialogue text (it repeats down an SSL tree). On a structurally-editable node it is a button - F2 or
             double-click begins an inline rename, swapping it for an input; a read-only/derived node shows a
             plain label. -->
        {#if st.id === renamingStateId}
            <input
                class="nodeid nameedit"
                aria-label="Node name"
                use:autofocusSelect
                value={st.id}
                onclick={(e) => e.stopPropagation()}
                ondblclick={(e) => e.stopPropagation()}
                onkeydown={(e) => (e.stopPropagation(), onEditKeydown(e))}
                onblur={(e) => onRenameBlur(st.id, e)}
            />
        {:else if editableStateIds.has(st.id)}
            <button
                class="nodeid nodeidbtn"
                tabindex={-1}
                title="Rename node (F2)"
                onclick={(e) => (e.stopPropagation(), onSelect(st.id))}
                ondblclick={(e) => (e.stopPropagation(), onBeginRenameState(st.id))}>{st.id}</button
            >
        {:else}
            <span class="nodeid">{st.id}</span>
        {/if}
        <!-- WeiDU D also shows the real speaker name (a character; it varies across a multi-speaker dialog),
             after the id. SSL has no per-node speaker, so only the id shows there. -->
        {#if st.speaker}<span class="who">{st.speaker}</span>{/if}
        {#if st.derivedFrom}<Badge badges={["derived"]} label={st.derivedFrom} small />{/if}
        <!-- Loud "structure simplified" warning for an approximate node: its flat render is lossy, so the row
             must say so rather than pass as a normal node (dialog-nested-flatten-bug-class, decision 3). -->
        {#if st.approximate}<Badge badges={["approximate"]} small />{/if}
        <!-- A structured (block) or bundle node carries its gating on the branch lines/options below, so the
             flat node-level trigger [if] is suppressed here to avoid duplicating the first branch's marker. -->
        {#if st.trigger && !st.block && !st.branches}<span class="cond" title={st.trigger}>[if]</span>{/if}
        <!-- The node's opening NPC line sits on the state row itself: a flat node's line, or a structured
             node whose block begins with a top-level (unconditional) Reply - that line then renders here rather
             than as a stray row below an empty state row (the block render skips it). A bundle node, or a
             structured node whose first line is inside a branch, has no top-level line, so nothing shows here
             and the line renders per-branch below. The line is inline-editable (double-click, or F2 on the row)
             when its text is editable; a locked line (unresolvable SSL @N, read-only/derived) is a plain span. -->
        {#if !st.branches && (!st.block || st.block[0]?.kind === "line")}
            {#if st.id === editingStateId && st.textEditable}
                <input
                    class="line lineedit"
                    aria-label="NPC line"
                    use:autofocusSelect
                    value={st.text}
                    placeholder="(NPC line)"
                    onclick={(e) => e.stopPropagation()}
                    ondblclick={(e) => e.stopPropagation()}
                    onkeydown={(e) => (e.stopPropagation(), onEditKeydown(e))}
                    onblur={(e) => onStateEditBlur(st.id, e)}
                />
            {:else if st.textEditable}
                <!-- Editable line: a <button> (like the option text) so it is a real, keyboard-operable edit
                     target - click selects the state (bubbling stopped to avoid a double-select), double-click
                     or Enter/F2 begins inline edit. Its keydown is stopped so the row's Enter=select / F2 do
                     not also fire. -->
                <button
                    class="line linebtn"
                    use:clipTitle={{ label: st.id, text: st.text }}
                    onclick={(e) => (e.stopPropagation(), onSelect(st.id))}
                    ondblclick={(e) => (e.stopPropagation(), onBeginEditState(st.id))}
                    onkeydown={(e) => onLineKeydown(e, st.id)}
                >{st.text || "(no line)"}</button>
            {:else}
                <span class="line" use:clipTitle={{ label: st.id, text: st.text }}>{st.text || "(no line)"}</span>
            {/if}
        {:else}
            <!-- A bundle/structured node has no unconditional opening line - its lines live per branch. Rather
                 than a confusing "(no line)" on the node row, mark it as a fork: the node id (shown above) is the
                 header, and the branch lines below - each with its [if]/[else] gate - ARE the node's two forms.
                 A muted "if / else" hint keeps the row from reading as an empty bar. -->
            <span class="line forkhint">if / else</span>
        {/if}
        <!-- Node add/delete (hover-revealed) on an editable state: "+" grows a connected child node, "-"
             deletes this state. Delete is shown disabled with a tooltip when the state can't be removed
             (a dialog entry, reached by a call, or referenced from non-editable code). -->
        {#if editableStateIds.has(st.id)}
            {@const canDel = deletableStateIds.has(st.id)}
            <span class="nodeops">
                <!-- Add-child grows a flat option, so (like the tree's "+ option") it is offered only on
                     non-bundle, non-structured states; a bundle/structured node's options live in its
                     if/else branches (read-only structure this slice). Delete applies to any editable state. -->
                {#if !st.branches && !st.block}
                    <button
                        class="nodebtn addnode"
                        title="Add a follow-up node (a new option leading to a new state)"
                        onclick={(e) => (e.stopPropagation(), onAddChildNode(st.id))}>+</button
                    >
                {/if}
                <button
                    class="nodebtn delnode"
                    title={canDel
                        ? "Delete this state"
                        : "This state can't be deleted here - it's a dialog entry, reached by a call, or referenced from non-editable code. Remove it in the .ssl source."}
                    disabled={!canDel}
                    onclick={(e) => (e.stopPropagation(), onDeleteState(st.id))}>-</button
                >
            </span>
        {/if}
    </div>
{/snippet}

{#snippet sayContRow(row: Extract<FlatRow, { kind: "sayCont" }>, top: number)}
    <!-- Continuation SAY line of a multisay monologue (line 1 shows on the node row): the NPC speaks several
         lines before the player replies. Muted and non-interactive; editing them lives in the inspector. -->
    <div class="saycont" style="--lvl:{row.depth * 2}; top:{top}px">
        <span class="line saymore" use:clipTitle={{ label: row.stateId, text: row.line }}>{row.line || "(no line)"}</span>
    </div>
{/snippet}

<!-- A branch's opening NPC line, for a bundle node's branches and a structured node's block lines alike. The
     gate is NOT a separate header: each option carries its own [if] chip (see replyRow), and this line carries
     the branch's own [if]/[else]. Keeping the else line is what a fully flat projection drops. -->
{#snippet branchLineRow(row: Extract<FlatRow, { kind: "branchLine" }>, top: number)}
    <div class="brep" class:branchhl={inBranch(row.branchKey)} class:searchhit={isHit(row.branchKey)} class:searchcurrent={isCurrent(row.branchKey)} style="--lvl:{row.depth * 2 + 1}; top:{top}px">
        {#if row.condition}<span class="cond" title={row.condition}>{row.isElse ? "[else]" : "[if]"}</span>{/if}
        <!-- Clicking selects the owner state AND highlights this branch (its line + options). A bundle or
             structured node's structure is read-only, so the line is a select/inspect target, not an edit one.
             A top-level unconditional line has no branchKey, so it just selects the state. -->
        <button class="line linebtn" use:clipTitle={{ label: row.ownerId, text: row.npc }} onclick={(e) => (e.stopPropagation(), onSelectBranch(row.ownerId, row.branchKey))}>{row.npc || "(no line)"}</button>
    </div>
{/snippet}

{#snippet addOptionRow(row: Extract<FlatRow, { kind: "addOption" }>, top: number)}
    <!-- Trailing "+" appending an option to this state's list. Shown even with zero replies, so a dead-end line
         can gain its first player option. Indented to the reply column so it reads as "append to this list". -->
    <div class="addopt" style="--lvl:{row.depth * 2 + 1}; top:{top}px">
        <button class="addbtn" title="Add an option" onclick={(e) => (e.stopPropagation(), onAddReply(row.stateId))}>+ option</button>
    </div>
{/snippet}

{#snippet replyRow(row: Extract<FlatRow, { kind: "reply" }>, top: number)}
    {@const r = row.reply}
    {@const optionText = r.hasText ? r.text || "(empty option)" : "(continue)"}
    {@const depth = row.depth}
    {@const ownerId = row.ownerId}
    {@const index = row.index}
    {@const count = row.count}
    {@const branchReadonly = row.branchReadonly}
    <!-- The whole option row is the selection/focus/nav unit (mirroring a state row): a click anywhere on it
         selects the option, double-click / F2 edits its text, ArrowUp/Down move to the neighbouring row. It
         is a treeitem so it can hold the inner controls (target jump, remove) without a nested-button clash.
         A bundle/structured (branchReadonly) option is SELECTABLE and navigable like any other - so it can be
         inspected - but structurally read-only: `branchReadonly` gates only its edit affordances (inline text
         edit, the context menu, the remove button), not selection/nav. The inner controls (leaf jump, remove,
         the edit input) stop click/keydown from bubbling so they act on themselves, not the row. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -- roving tabindex on a treeitem IS the WAI-ARIA tree
         pattern (same as the state rows); Svelte's heuristic wrongly treats treeitem as non-interactive. -->
    <div
        class="rep reprow"
        class:repsel={ownerId === selectedId && r.id === selectedChoiceId}
        class:pending={r.pending}
        class:branchhl={inBranch(r.branchKey)}
        class:searchhit={isHit(r.id)}
        class:searchcurrent={isCurrent(r.id)}
        style="--lvl:{depth * 2 + 1}; top:{top}px"
        data-owner={ownerId}
        data-choice={r.id}
        role="treeitem"
        aria-level={rowAriaLevel(row)}
        aria-setsize={ariaPos.get(row.key)?.size}
        aria-posinset={ariaPos.get(row.key)?.pos}
        title={r.pending ? "Unsaved draft - this option isn't in the source file yet (add its text; it lands on save)" : undefined}
        aria-selected={ownerId === selectedId && r.id === selectedChoiceId}
        tabindex={r.id === treeFocusId ? 0 : -1}
        onclick={() => onSelectReply(ownerId, r.id)}
        ondblclick={() => r.textEditable && onBeginEditReply(ownerId, r.id)}
        onkeydown={(e) => onReplyRowKeydown(e, ownerId, r)}
        oncontextmenu={branchReadonly
            ? undefined
            : (e) => (e.preventDefault(), onReplyContext(ownerId, r.id, index, count, e.clientX, e.clientY))}
    >
        <span class="rmark">&#8627;</span>
        <LowIntChip lowIq={r.lowIq} />
        <!-- Condition gate sits to the LEFT of the option text (matching the state row's trigger [if], which
             precedes the NPC line): the [if] reads as a precondition on the option before you read the text.
             The action [do] stays to the RIGHT of the text - it fires when the option is chosen, so it reads
             in flow order (text -> [do] -> target). Shown on EVERY conditional option (flat, bundle branch, or
             structured group alike): the gate lives on the option's own row, not a separate header line, with
             the full conjoined condition (incl. `not (...)` for an else branch) in the tooltip. -->
        {#if r.condition}<span class="rcond" title={r.condition}>[if]</span>{/if}
        {#if r.id === editingChoiceId && r.textEditable}
            <!-- Inline edit: the option's text as an input. Enter/blur commit, Escape cancels (both routed
                 through blur). Its click/dblclick/keydown are stopped so cursor placement, word-select and
                 typing (arrows, Space) act on the field, not the row's select / edit / nav. -->
            <input
                class="rtext rtextedit"
                aria-label="Option text"
                use:autofocusSelect
                value={r.text}
                placeholder="(option text)"
                onclick={(e) => e.stopPropagation()}
                ondblclick={(e) => e.stopPropagation()}
                onkeydown={(e) => (e.stopPropagation(), onEditKeydown(e))}
                onblur={(e) => onEditBlur(ownerId, r.id, e)}
            />
        {:else}
            <!-- Static option text: the row owns click-to-select and dblclick/F2-to-edit, so this is a plain
                 span carrying the reaction colour and the clip-aware tooltip. -->
            <span
                class="rtext"
                class:silent={!r.hasText}
                class:r-good={r.hasText && r.reaction === "good"}
                class:r-bad={r.hasText && r.reaction === "bad"}
                class:r-neutral={r.hasText && r.reaction === "neutral"}
                use:clipTitle={{ text: optionText }}
            >{optionText}</span>
        {/if}
        {#if r.action}<span class="ract" title={r.action}>[do]</span>{/if}
        {@render leaf(r)}
        <!-- Inline remove (hover-revealed) on an editable state's flat option. A conditional SSL option is
             shown disabled with a tooltip - its `if` wrapper is not rewritten on save (mirrors the inspector). -->
        {#if !branchReadonly && editableStateIds.has(ownerId)}
            {@const blocked = ssl && Boolean(r.condition)}
            <button
                class="delopt"
                title={blocked ? optionRemoveLockReason() : "Remove option"}
                disabled={blocked}
                onclick={(e) => (e.stopPropagation(), onRemoveReply(ownerId, r.id))}>&#10005;</button
            >
        {/if}
    </div>
{/snippet}

{#snippet leaf(r: ConvReply)}
    {#if r.target.kind === "exit"}
        {@const t = r.target}
        <span class="lf exit" title={t.nodeId}>EXIT</span>
    {:else if r.target.kind === "combat"}
        {@const t = r.target}
        <span class="lf combat" title={t.nodeId}>COMBAT</span>
    {:else if r.target.kind === "ref"}
        <button class="lf ref" title="Shown elsewhere - jump to it" onclick={(e) => (e.stopPropagation(), onSelect((r.target as { stateId: string }).stateId), reveal((r.target as { stateId: string }).stateId))}>
            &#8631; {(r.target as { stateId: string }).stateId}
        </button>
    {:else if r.target.kind === "external"}
        {@const t = r.target}
        {#if t.jump}
            <button class="lf jump" title="Open in its dialog tab" onclick={(e) => (e.stopPropagation(), onJump(t.jump!.file, t.jump!.stateId))}>&#8599; {t.label}</button>
        {:else}
            <span class="lf ext" title={t.label}>&#8599; {t.label}</span>
        {/if}
    {:else if r.target.kind === "state"}
        <!-- First-expansion target: its node renders inline right below, so this row would otherwise show no
             target at all. Always label the destination (matching exit/ref/external and the inspector's
             `-> id`), clickable to select + scroll to that node. -->
        {@const t = r.target}
        <button class="lf tgt" title="Leads to {t.node.id} (shown below)" onclick={(e) => (e.stopPropagation(), onSelect(t.node.id), reveal(t.node.id))}>&#8594; {t.node.id}</button>
    {/if}
{/snippet}

<style>
    /* The outline is its own scrollport: the virtual window is measured against this element's scrollTop and
       clientHeight, so it must be the thing that scrolls rather than an ancestor. */
    .tree {
        font-size: 12px;
        color: var(--vscode-foreground);
        padding: 8px 8px 40px;
        user-select: none;
        height: 100%;
        overflow: auto;
    }
    /* Reserves the full height of the row list so the scrollbar reflects the whole conversation, and is the
       containing block the mounted rows are positioned within. */
    .sizer {
        position: relative;
    }
    /* Every row kind is pinned to the SAME height as ROW_H in the script: the window maps an index to a pixel
       offset arithmetically, so a row that rendered taller would drift out of its slot. Height is what makes
       the rows uniform - the text inside each already clips to one line (see .line / .rtext / .saymore). */
    .st,
    .rep,
    .brep,
    .saycont,
    .addopt {
        position: absolute;
        left: 0;
        right: 0;
        height: 22px;
        box-sizing: border-box;
    }
    /* Indent both state and reply rows by their depth; replies sit one notch in
       from their NPC line, child states one notch in from their reply. */
    .st,
    .rep {
        display: flex;
        align-items: center;
        gap: 6px;
        padding: 2px 6px;
        border-radius: 4px;
        line-height: 1.4;
    }
    /* Visual nesting level (--lvl): a state is at 2*depth, its replies at 2*depth+1,
       a reply's child state at 2*(depth+1) - so each step right is one half-turn and
       a child state always sits deeper than the reply that leads to it. */
    .st {
        padding-left: calc(var(--lvl) * 14px + 8px);
        cursor: pointer;
        border: 1px solid transparent;
    }
    .st:hover {
        background: var(--vscode-list-hoverBackground);
    }
    .st.sel {
        background: var(--vscode-list-activeSelectionBackground);
        border-color: var(--vscode-focusBorder);
    }
    /* Conversation start node: same green accent as the graph card's "start" marker. */
    .st.entry .who {
        color: var(--vscode-charts-green);
    }
    .st.derived {
        opacity: 0.92;
    }
    .st.derived .who {
        color: var(--vscode-descriptionForeground);
    }
    /* Unsaved-draft cue: an item in the webview's optimistic model that is not yet in the source parse - a
       just-added node/option before the reparse adopts it, or an empty option awaiting its text. A 2px amber
       left-accent marks it as unsaved without the alarm of red; the row title explains it. */
    .st.pending,
    .rep.pending {
        box-shadow: inset 2px 0 0 var(--vscode-editorWarning-foreground);
    }
    .rep {
        padding-left: calc(var(--lvl) * 14px + 8px);
    }
    /* A selectable option row (not a read-only bundle-branch row) is clickable and keyboard-focusable like a
       state row: pointer cursor, a hover fill, and a focus ring. Placed before .repsel so the selected fill
       wins over hover (source order, matching .st:hover / .st.sel). */
    .reprow {
        cursor: pointer;
    }
    .reprow:hover {
        background: var(--vscode-list-hoverBackground);
    }
    .reprow:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: -1px;
        border-radius: 4px;
    }
    /* Selected option row: same fill as a selected state (.st.sel) plus an inset left accent, so it reads
       as selected without an outer border that would shift the row. */
    /* Highlighted if/else branch: clicking a branch line accents that branch's whole run - its opening line
       and every option under it (nested sub-branches included) - with a faint tint and a left bar, so the
       picked branch reads as a group. Placed BEFORE .repsel so a selected option's stronger fill wins on its
       own row. list-inactiveSelectionBackground is VS Code's own "selected but not the active focus" wash,
       which fits a highlighted-but-not-selected branch; the left bar reuses focusBorder solid (no alpha
       needed at 2px). */
    .brep.branchhl,
    .rep.branchhl {
        background: var(--vscode-list-inactiveSelectionBackground);
        border-radius: 4px;
        box-shadow: inset 2px 0 0 var(--vscode-focusBorder);
    }
    .rep.repsel {
        background: var(--vscode-list-activeSelectionBackground);
        border-radius: 4px;
        box-shadow: inset 2px 0 0 var(--vscode-focusBorder);
    }
    /* Find-bar matches: every hit gets a faint amber wash, and the current match adds a solid amber outline
       (a deliberately different hue from the blue selection/branch highlight, so a find result never reads as
       a normal selection). Placed after the selection/branch rules so the current match's find colour wins
       over its selection fill; the outline is a separate property, so it composes with any box-shadow accent.
       Reuses the warning-validation wash/foreground - VS Code has one amber family, not a separate "find" hue. */
    .st.searchhit,
    .rep.searchhit,
    .brep.searchhit {
        background: var(--vscode-inputValidation-warningBackground, rgba(204, 167, 0, 0.15));
        border-radius: 4px;
    }
    .st.searchcurrent,
    .rep.searchcurrent,
    .brep.searchcurrent {
        outline: 1px solid var(--vscode-editorWarning-foreground);
        outline-offset: -1px;
        border-radius: 4px;
    }
    .caret {
        background: none;
        border: none;
        color: var(--vscode-descriptionForeground);
        cursor: pointer;
        font-size: 10px;
        padding: 0;
        width: 12px;
        transition: transform 0.1s;
        transform: rotate(90deg);
    }
    .caret.closed {
        transform: rotate(0deg);
    }
    .caret.leafdot {
        color: var(--vscode-descriptionForeground);
        cursor: default;
        transform: none;
    }
    .who {
        color: var(--vscode-textLink-foreground);
        font-weight: 700;
        font-size: 10px;
        white-space: nowrap;
    }
    /* Node id (NodeXXX / D state id): dimmed monospace so it reads as a secondary identity handle, not primary
       dialogue text. Repeats down the tree, so it must stay visually quiet - muted like the "(no line)"
       placeholder, not the brighter dialogue blue. */
    .nodeid {
        color: var(--vscode-descriptionForeground);
        font-family: var(--vscode-editor-font-family, monospace);
        font-size: 10px;
        white-space: nowrap;
        flex: 0 0 auto;
    }
    /* Editable node id rendered as a <button>: reset the button chrome to read as the plain dimmed label while
       staying a double-click rename target (F2 renames via the row/line handlers). Set the dim colour
       EXPLICITLY (matching .nodeid) - `color: inherit` here would pull the row's bright text colour and win on
       specificity, leaving every editable node id undimmed. */
    .nodeid.nodeidbtn {
        background: none;
        border: none;
        padding: 0;
        margin: 0;
        font: inherit;
        color: var(--vscode-descriptionForeground);
        cursor: pointer;
    }
    .nodeid.nodeidbtn:hover {
        color: var(--vscode-foreground);
        text-decoration: underline;
        text-underline-offset: 2px;
    }
    /* Inline rename input: fills the id slot, focus-bordered to signal active editing (mirrors the NPC-line
       edit's .lineedit). Monospace like the label it replaces. */
    .nodeid.nameedit {
        font-family: var(--vscode-editor-font-family, monospace);
        font-size: 10px;
        color: var(--vscode-input-foreground, var(--vscode-foreground));
        background: var(--vscode-input-background);
        border: 1px solid var(--vscode-focusBorder);
        border-radius: 2px;
        padding: 0 3px;
        margin: -1px 0;
        min-width: 60px;
        max-width: 200px;
    }
    .line {
        color: var(--vscode-charts-blue);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }
    /* Fork hint on an if/else node's row: it has no single line - its two branch lines below (each [if]/[else]
       gated) are its forms. Muted + italic so it reads as a structural marker, not dialogue. */
    .line.forkhint {
        color: var(--vscode-descriptionForeground);
        font-style: italic;
        font-size: 10px;
    }
    /* Editable NPC line rendered as a <button>: reset to read as the
       plain line while staying a focusable, keyboard-operable edit target. Keeps .line's blue text + ellipsis. */
    .line.linebtn {
        background: none;
        border: none;
        padding: 0;
        margin: 0;
        font: inherit;
        color: var(--vscode-charts-blue);
        text-align: left;
        cursor: pointer;
        min-width: 0;
        max-width: 100%;
    }
    .line.linebtn:hover {
        text-decoration: underline;
        text-underline-offset: 2px;
    }
    .line.linebtn:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 1px;
        border-radius: 2px;
    }
    /* Inline NPC-line edit input: fills the line slot, focus-bordered to signal active editing (mirrors the
       option edit's .rtextedit). Overrides .line's dimmed blue text and ellipsis clipping. */
    .line.lineedit {
        flex: 1 1 auto;
        min-width: 0;
        max-width: 420px;
        margin: -1px 0;
        padding: 0 4px;
        font: inherit;
        color: var(--vscode-input-foreground, var(--vscode-foreground));
        background: var(--vscode-input-background);
        border: 1px solid var(--vscode-focusBorder);
        border-radius: 3px;
        outline: none;
    }
    .brep {
        display: flex;
        align-items: center;
        gap: 6px;
        padding: 2px 6px;
        padding-left: calc(var(--lvl) * 14px + 8px);
        line-height: 1.4;
    }
    .rmark {
        color: var(--vscode-descriptionForeground);
    }
    /* Continuation lines of a multisay monologue: muted, italic, and indented under the node's first SAY line so
       the sequence reads as one NPC speaking several lines (not truncated to the first). Display-only in the tree
       - editing every line lives in the inspector. */
    .saycont {
        display: flex;
        align-items: center;
        padding: 1px 6px;
        padding-left: calc(var(--lvl) * 14px + 30px);
        line-height: 1.35;
    }
    .saymore {
        color: var(--vscode-descriptionForeground);
        font-style: italic;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        min-width: 0;
    }
    /* Option text. min-width:0 lets it shrink and ellipsize inside the flex row; the row itself (.reprow) is
       the focusable selection target now, not this span. */
    .rtext {
        color: var(--vscode-foreground);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        min-width: 0;
    }
    /* Inline edit input: fills the option-text slot, focus-bordered to signal active editing. Negative
       vertical margin keeps the row height unchanged when the text swaps to the input. */
    .rtextedit {
        flex: 1 1 auto;
        min-width: 0;
        max-width: 420px;
        margin: -1px 0;
        padding: 0 4px;
        font: inherit;
        color: var(--vscode-input-foreground, var(--vscode-foreground));
        background: var(--vscode-input-background);
        border: 1px solid var(--vscode-focusBorder);
        border-radius: 3px;
        outline: none;
    }
    .rtext.silent {
        color: var(--vscode-descriptionForeground);
        font-style: italic;
    }
    /* Reaction text color mirrors the graph card (good green, bad red, neutral quiet) so the same
       reply reads the same way in both views. `.silent` (a continue, no reaction) still wins above. */
    .rtext.r-good {
        color: var(--vscode-charts-green);
    }
    .rtext.r-bad {
        color: var(--vscode-errorForeground);
    }
    .rtext.r-neutral {
        color: var(--vscode-foreground);
    }
    .cond,
    .rcond {
        color: var(--vscode-editorWarning-foreground);
        font-size: 9px;
    }
    .ract {
        color: var(--vscode-charts-purple);
        font-size: 9px;
    }
    .lf {
        font-size: 10px;
        border-radius: 3px;
        padding: 0 4px;
        white-space: nowrap;
    }
    .lf.exit {
        color: var(--vscode-errorForeground);
        border: 1px solid var(--vscode-inputValidation-errorBorder, var(--vscode-editorError-foreground));
    }
    .lf.combat {
        color: var(--vscode-errorForeground);
        border: 1px solid var(--vscode-errorForeground);
        background: var(--vscode-inputValidation-errorBackground, rgba(190, 17, 28, 0.15));
    }
    span.lf.ext {
        color: var(--vscode-editorWarning-foreground);
        border: 1px dashed var(--vscode-inputValidation-warningBorder, var(--vscode-editorWarning-foreground));
    }
    button.lf {
        background: none;
        cursor: pointer;
        font-family: inherit;
    }
    button.lf.ref {
        color: var(--vscode-charts-blue);
        border: 1px solid var(--vscode-panel-border);
    }
    /* First-expansion target label: muted (the destination node is expanded right below, so this is an
       orientation aid, not the primary way to reach it - keep it quieter than a ref/jump leaf). */
    button.lf.tgt {
        color: var(--vscode-descriptionForeground);
        border: 1px solid var(--vscode-panel-border);
    }
    button.lf.tgt:hover {
        color: var(--vscode-foreground);
    }
    button.lf.jump {
        /* inputValidation-warningForeground (falls back to plain foreground), not editorWarning-foreground -
           the latter fails WCAG contrast against this warning background wash in light themes. */
        color: var(--vscode-inputValidation-warningForeground, var(--vscode-foreground));
        border: 1px solid var(--vscode-inputValidation-warningBorder, var(--vscode-editorWarning-foreground));
        background: var(--vscode-inputValidation-warningBackground, rgba(204, 167, 0, 0.15));
    }
    button.lf.ref:hover,
    button.lf.jump:hover {
        filter: brightness(1.2);
    }
    /* Trailing "+ option" row: dashed, muted, reading as an append affordance at the end of a state's
       option list rather than another option. Mirrors the inspector's dashed add row at tree scale. */
    .addopt {
        padding: 1px 6px;
        /* Indent to the same reply column as this state's options (matches .rep) so the "+ option"
           reads as "append to THIS list" rather than an ambiguous top-level add. */
        padding-left: calc(var(--lvl) * 14px + 8px);
    }
    .addbtn {
        background: none;
        border: 1px dashed var(--vscode-input-border, var(--vscode-panel-border));
        border-radius: 4px;
        color: var(--vscode-descriptionForeground);
        cursor: pointer;
        font-family: inherit;
        font-size: 10px;
        line-height: 1.4;
        padding: 0 8px;
    }
    .addbtn:hover {
        border-color: var(--vscode-panel-border);
        color: var(--vscode-foreground);
        background: var(--vscode-list-hoverBackground);
    }
    /* Inline remove: hidden until the option row is hovered (or the button is focused for keyboard use). Sits
       inline at the end of the row's content (left-aligned, right after the target), not pushed to the far
       right. Disabled (conditional SSL option) reads dim and non-interactive. Quiet-until-hover is now carried
       by opacity rather than a second, darker red shade - VS Code exposes one error-foreground token, not the
       two-tone red the old fixed palette had. */
    .delopt {
        background: none;
        border: none;
        color: var(--vscode-errorForeground);
        opacity: 0.75;
        cursor: pointer;
        font-size: 11px;
        line-height: 1;
        padding: 0 2px;
        visibility: hidden;
    }
    .rep:hover .delopt,
    .delopt:focus-visible {
        visibility: visible;
    }
    .delopt:hover:not(:disabled) {
        opacity: 1;
    }
    .delopt:disabled {
        color: var(--vscode-descriptionForeground);
        opacity: 1;
        cursor: default;
    }
    /* Node add-child ("+") / delete ("-"): hover-revealed at the right of a state row, mirroring the
       option "x". Pushed right by margin-left:auto; the pair sits together. */
    .nodeops {
        margin-left: auto;
        display: inline-flex;
        gap: 2px;
        visibility: hidden;
    }
    .st:hover .nodeops,
    .nodeops:focus-within {
        visibility: visible;
    }
    .nodebtn {
        background: none;
        border: none;
        cursor: pointer;
        font-size: 12px;
        line-height: 1;
        padding: 0 3px;
    }
    .addnode {
        color: var(--vscode-charts-green); /* green: additive */
    }
    .addnode:hover {
        opacity: 0.8;
    }
    .delnode {
        color: var(--vscode-errorForeground); /* matches the option remove */
        opacity: 0.75;
    }
    .delnode:hover:not(:disabled) {
        opacity: 1;
    }
    .delnode:disabled {
        color: var(--vscode-descriptionForeground);
        opacity: 1;
        cursor: default;
    }
</style>
