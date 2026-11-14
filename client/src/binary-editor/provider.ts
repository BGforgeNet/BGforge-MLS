import * as path from "node:path";
import * as vscode from "vscode";
import { getSnapshotPath } from "@bgforge/binary";
import { pvrzResourceName } from "@bgforge/binary-editor/image";
import type { ChangeSet, StructureOpRequest } from "@bgforge/binary-editor";
import { backupHandle } from "../hot-exit-backup";
import { hasViewerFor } from "../ie-resources/editor-routing";
import { canThumbnail, thumbnailDataUri } from "../ie-resources/thumbnails";
import { buildSharedWebviewHtml, sharedWebviewRoots } from "../webview-html";
import {
    type ColorGradientResolver,
    type NamingTableResolver,
    type ResourceListResolver,
    type ResourceBytesResolver,
    type EngineResolver,
    type ResourceTypeResolver,
    type FlagBitNamesResolver,
    type SlotLabelResolver,
    type StrrefResolver,
} from "../ie-resources/game-lookups";
import { reportUnrecognizedMessage, surfaceWebviewRuntimeError } from "../webview-error";
import { BinaryEditorDocument } from "./document";
import { planSave } from "./save";
import { withGameContext } from "./game-rows";
import { type WorkerPool, createWorkerPool } from "./worker-pool";
import { type HostToWebview, type WebviewToHost, isWebviewToHost } from "./webview/messages";
import { errorText } from "@bgforge/shared/error-text";

/** The game-backed lookups the editor is handed; it never reaches for a `Game` itself. */
export interface GameResolvers {
    strref: StrrefResolver;
    slotLabel: SlotLabelResolver;
    namingTable: NamingTableResolver;
    colorGradient: ColorGradientResolver;
    resourceType: ResourceTypeResolver;
    flagBitNames: FlagBitNamesResolver;
    resourceList: ResourceListResolver;
    resourceBytes: ResourceBytesResolver;
    engine: EngineResolver;
    /** Whether the resolvers can answer anything for this document. Owns the whole policy - the URI's own
     *  game plus the `file:` fallback - so this module never re-derives what counts as game-backed. */
    isGameBacked: (uri: vscode.Uri) => boolean;
    /**
     * Fires when the open install changes.
     *
     * Every resolver above answers for whichever game is open at the moment it is called, so the editor is
     * correct for as long as it keeps asking - and it stops asking once a panel is drawn.
     */
    onDidChangeGame: (listener: () => void) => vscode.Disposable;
}

/** One gradient as CSS colours for the webview. The resolver hands back model colours, because the animation
 *  editor applies the same table to a palette rather than drawing it. */
function cssGradient(row: readonly { r: number; g: number; b: number }[] | undefined): string[] | undefined {
    const hex = (n: number): string => n.toString(16).padStart(2, "0");
    return row?.map((c) => `#${hex(c.r)}${hex(c.g)}${hex(c.b)}`);
}

const WORKER_SCRIPT = path.join("client", "out", "binary-editor", "worker.js");
const WEBVIEW_DIR = path.join("client", "src", "binary-editor", "webview");
const WEBVIEW_HTML = path.join(WEBVIEW_DIR, "index.html");
const WEBVIEW_CSS = path.join(WEBVIEW_DIR, "styles.css");
const WEBVIEW_JS = path.join("client", "out", "binary-editor", "webview", "main.js");

/**
 * The `<name>.json` snapshot sidecar URI for a destination.
 *
 * A real file gets a `file:` path next to it; a virtual document keeps its OWN scheme (and query) so the write
 * dispatches back through that provider - for a game resource the FS provider lands it in `override/`, not on
 * the real filesystem (whose root a `file:` fsPath would hit). Takes the destination rather than the document
 * because a Save As targets somewhere else, and both it and the dump/load commands must derive the sidecar the
 * same way.
 */
function snapshotSidecarUri(destination: vscode.Uri): vscode.Uri {
    return destination.scheme === "file"
        ? vscode.Uri.file(getSnapshotPath(destination.fsPath))
        : destination.with({ path: getSnapshotPath(destination.path) });
}

/** Human-readable undo-history label for a structure op. The worker keeps its own detailed label; this is the
 *  coarse-grained entry shown in the host editor's undo stack. */
function structureOpLabel(op: StructureOpRequest["op"]): string {
    switch (op) {
        case "add":
            return "Add entry";
        case "insert":
            return "Insert entry";
        case "remove":
            return "Remove entry";
        case "reorder":
            return "Reorder entry";
        case "duplicate":
            return "Duplicate entry";
        case "addChild":
            return "Add entry";
        case "removeChild":
            return "Remove entry";
    }
}

/**
 * Custom editor backed by a per-document worker session. The host stays thin: it owns
 * the webview shell and message routing, and forwards all parse/edit/serialize work to
 * the worker via the document's bridge.
 */
export class BinaryEditorProvider implements vscode.CustomEditorProvider<BinaryEditorDocument>, vscode.Disposable {
    static readonly viewType = "bgforge.binaryEditor";

    private readonly _onDidChangeCustomDocument = new vscode.EventEmitter<
        vscode.CustomDocumentEditEvent<BinaryEditorDocument>
    >();
    readonly onDidChangeCustomDocument = this._onDidChangeCustomDocument.event;

    /** Open panel-to-document map. */
    private readonly active = new Map<vscode.WebviewPanel, BinaryEditorDocument>();

    /** Debounce window for the advisory validate round-trip, so a burst of rapid edits collapses to one pass. */
    private static readonly DIAGNOSTICS_DEBOUNCE_MS = 120;
    /** Pending debounced-validate timer per document (cancelled on the next edit and on document close). */
    private readonly diagnosticsTimers = new WeakMap<BinaryEditorDocument, ReturnType<typeof setTimeout>>();

    private readonly extensionUri: vscode.Uri;
    private readonly gameLookups: GameResolvers;
    private readonly pool: WorkerPool;

    constructor(context: vscode.ExtensionContext, gameLookups: GameResolvers) {
        this.extensionUri = context.extensionUri;
        this.gameLookups = gameLookups;
        this.pool = createWorkerPool(path.join(this.extensionUri.fsPath, WORKER_SCRIPT));
    }

    dispose(): void {
        this.pool.dispose();
    }

    // Not awaiting the parse: VS Code builds the webview only after this returns, so the panel boots while the
    // worker parses, and the webview's "ready" waits for `document.opened` instead.
    openCustomDocument(
        uri: vscode.Uri,
        openContext: vscode.CustomDocumentOpenContext,
        _token: vscode.CancellationToken,
    ): BinaryEditorDocument {
        // A hot-exit restore hands back the backup written by backupCustomDocument, whose bytes carry the unsaved
        // edits; reading the file instead would silently discard them while the editor still shows as dirty.
        const backup = openContext.backupId ? vscode.Uri.parse(openContext.backupId) : undefined;
        // The engine the record's game runs, so the worker's overlay reads its opcodes the way that game
        // does. Resolved here rather than in the worker, which is handed no game.
        const document = BinaryEditorDocument.open(uri, this.pool, backup, this.gameLookups.engine(uri));
        document.onDidChange((event) => this._onDidChangeCustomDocument.fire(event));
        document.onDidRefresh((changeSet) => this.refreshDocumentPanels(document, changeSet));
        return document;
    }

    async resolveCustomEditor(
        document: BinaryEditorDocument,
        panel: vscode.WebviewPanel,
        _token: vscode.CancellationToken,
    ): Promise<void> {
        panel.webview.options = {
            enableScripts: true,
            localResourceRoots: sharedWebviewRoots(this.extensionUri, WEBVIEW_DIR),
        };
        panel.webview.html = this.getHtml(panel.webview);

        this.active.set(panel, document);
        // The subscription is per panel because that is what its lifetime matches.
        const gameChanged = this.gameLookups.onDidChangeGame(() => void this.reproject(document, panel));
        panel.onDidDispose(() => {
            gameChanged.dispose();
            this.active.delete(panel);
            // Last panel for this document gone -> cancel any pending debounced validate so it never fires
            // against a disposed bridge.
            if (!this.documentIsActive(document)) {
                const timer = this.diagnosticsTimers.get(document);
                if (timer) {
                    clearTimeout(timer);
                    this.diagnosticsTimers.delete(document);
                }
            }
        });

        panel.webview.onDidReceiveMessage(async (message: unknown) => {
            if (!isWebviewToHost(message)) {
                reportUnrecognizedMessage("Binary editor", path.basename(document.uri.fsPath), message);
                return;
            }
            try {
                await this.handleWebviewMessage(document, panel, message);
            } catch (error) {
                // A rejected bridge send (worker crash/hang timeout) lands here instead of becoming an
                // unhandled promise rejection. Surface it in the webview's error banner, naming the request it
                // answers so the webview settles the promise waiting on it rather than waiting forever.
                const requestId = "requestId" in message ? message.requestId : undefined;
                this.post(panel, {
                    type: "error",
                    ...(requestId === undefined ? {} : { requestId }),
                    message: errorText(error),
                });
            }
        });
    }

    private async handleWebviewMessage(
        document: BinaryEditorDocument,
        panel: vscode.WebviewPanel,
        message: WebviewToHost,
    ): Promise<void> {
        switch (message.type) {
            case "ready":
                // A failed open is posted too: its result carries the reason, which the webview shows in place.
                await document.opened;
                // The panel can close while the file parses; posting to a disposed webview throws.
                if (!this.active.has(panel)) break;
                this.post(panel, { type: "init", open: document.openResult });
                if (document.sessionId) await this.pushDiagnosticsToDocument(document);
                break;
            case "requestChildren": {
                const r = await document.bridge.send({
                    type: "getChildren",
                    sessionId: document.sessionId,
                    nodeId: message.nodeId,
                    start: message.start,
                    end: message.end,
                });
                if (r.type === "children") {
                    this.post(panel, {
                        type: "children",
                        requestId: message.requestId,
                        parentId: r.parentId,
                        rows: r.rows,
                        total: r.total,
                    });
                } else if (r.type === "error") {
                    this.post(panel, { type: "error", requestId: message.requestId, message: r.message });
                }
                break;
            }
            case "requestSpellbook": {
                const r = await document.bridge.send({
                    type: "getSpellbook",
                    sessionId: document.sessionId,
                });
                if (r.type === "spellbook") {
                    this.post(panel, { type: "spellbook", requestId: message.requestId, view: r.view });
                } else if (r.type === "error") {
                    this.post(panel, { type: "error", requestId: message.requestId, message: r.message });
                }
                break;
            }
            case "requestEffectTree": {
                const r = await document.bridge.send({
                    type: "getEffectTree",
                    sessionId: document.sessionId,
                });
                if (r.type === "effectTree") {
                    this.post(panel, { type: "effectTree", requestId: message.requestId, view: r.view });
                } else if (r.type === "error") {
                    this.post(panel, { type: "error", requestId: message.requestId, message: r.message });
                }
                break;
            }
            case "requestThumbnail": {
                // Read and decoded on demand, not pushed with the row: a record carries many picture fields, the
                // bytes are far larger than the row, and the view caches per resource - several rows commonly
                // name the same icon.
                const bytes = this.gameLookups.resourceBytes(document.uri, message.resref, message.ext);
                // 64, not the box's 22px: the icon is drawn at up to 2x device pixels, and 64 is the first
                // ladder step that covers 44.
                const dataUri =
                    bytes === undefined
                        ? undefined
                        : thumbnailDataUri(bytes, message.ext, 64, (page) =>
                              this.gameLookups.resourceBytes(document.uri, pvrzResourceName(page).slice(0, -5), "pvrz"),
                          );
                this.post(panel, { type: "thumbnail", requestId: message.requestId, dataUri });
                break;
            }
            case "requestResourceList": {
                // Answered from the game session, not the worker: the record's own bytes say nothing about what
                // else the install holds. An empty list is the honest answer outside a game - the picker then
                // offers nothing and the field stays the free-text box it is without one.
                const resrefs = this.gameLookups.resourceList(document.uri, message.ext) ?? [];
                this.post(panel, { type: "resourceList", requestId: message.requestId, resrefs });
                break;
            }
            case "requestGradientTable": {
                // Same posture as the resource list: answered from the game session, and an empty table is the
                // honest answer outside a game - the picker then has nothing to offer and says so.
                const gradients = (this.gameLookups.colorGradient(document.uri) ?? []).map(
                    (row) => cssGradient(row) ?? [],
                );
                this.post(panel, { type: "gradientTable", requestId: message.requestId, gradients });
                break;
            }
            case "editField": {
                const r = await document.bridge.send({
                    type: "editField",
                    sessionId: document.sessionId,
                    nodeId: message.nodeId,
                    value: message.value,
                });
                if (r.type === "error") {
                    this.post(panel, { type: "error", message: r.message });
                    break;
                }
                if (r.type === "edited") {
                    // A refused edit changed nothing and left the session no undo step, so VS Code gets none either.
                    if (r.result.undoStep !== false) document.pushEdit("Edit field");
                    // Keep the edited entry selected so an inline list does not collapse the row on commit.
                    this.postToDocumentPanels(document, {
                        type: "changeSet",
                        changeSet: r.result.changeSet,
                        selection: message.nodeId,
                    });
                    this.scheduleDiagnostics(document);
                }
                break;
            }
            case "structureOp": {
                const r = await document.bridge.send({
                    type: "structureOp",
                    sessionId: document.sessionId,
                    op: message.op,
                });
                if (r.type === "error") {
                    this.post(panel, { type: "error", message: r.message });
                    break;
                }
                if (r.type === "structure") {
                    if (r.result.undoStep !== false) document.pushEdit(structureOpLabel(message.op.op));
                    // Forward the post-op selection so the webview re-activates the new/moved/neighbor entry.
                    this.postToDocumentPanels(document, {
                        type: "changeSet",
                        changeSet: r.result.changeSet,
                        selection: r.result.selection,
                    });
                    this.scheduleDiagnostics(document);
                }
                break;
            }
            case "spellbookEdit": {
                const r = await document.bridge.send({
                    type: "spellbookEdit",
                    sessionId: document.sessionId,
                    op: message.op,
                });
                if (r.type === "error") {
                    this.post(panel, { type: "error", message: r.message });
                    break;
                }
                if (r.type === "structure") {
                    document.pushEdit("Spellbook edit");
                    this.postToDocumentPanels(document, {
                        type: "changeSet",
                        changeSet: r.result.changeSet,
                        selection: r.result.selection,
                    });
                    this.scheduleDiagnostics(document);
                }
                break;
            }
            case "openResource":
                // The ie-resources subsystem owns opening a game resource (it decides binary editor vs default
                // editor and holds the session), so this forwards rather than re-implementing that choice.
                await vscode.commands.executeCommand("bgforge.ieResources.openRef", {
                    documentUri: document.uri,
                    resref: message.resref,
                    ext: message.ext,
                });
                break;
            case "openAnimation":
                // Forwarded for the same reason as `openResource`: the gallery owns the animation browser
                // and the game session it needs.
                await vscode.commands.executeCommand("bgforge.gallery.showAnimation", message.id);
                break;
            case "dumpJson":
                await this.dumpJson(document);
                break;
            case "loadJson":
                await this.loadJson(document, panel);
                break;
            case "runtimeError": {
                const file = path.basename(document.uri.fsPath);
                surfaceWebviewRuntimeError({
                    editor: "Binary editor",
                    file,
                    message: message.message,
                    stack: message.stack,
                });
                break;
            }
        }
    }

    async saveCustomDocument(document: BinaryEditorDocument, _token: vscode.CancellationToken): Promise<void> {
        await this.writeSave(document, document.uri.fsPath, document.uri);
    }

    async saveCustomDocumentAs(
        document: BinaryEditorDocument,
        destination: vscode.Uri,
        _token: vscode.CancellationToken,
    ): Promise<void> {
        await this.writeSave(document, destination.fsPath, destination);
    }

    async revertCustomDocument(document: BinaryEditorDocument, _token: vscode.CancellationToken): Promise<void> {
        await document.reloadFromDisk();
        this.postToDocumentPanels(document, { type: "init", open: document.openResult });
        await this.pushDiagnosticsToDocument(document);
    }

    async backupCustomDocument(
        document: BinaryEditorDocument,
        context: vscode.CustomDocumentBackupContext,
        _token: vscode.CancellationToken,
    ): Promise<vscode.CustomDocumentBackup> {
        const bytes = await document.getBytes();
        await vscode.workspace.fs.writeFile(context.destination, bytes);
        return backupHandle(context.destination);
    }

    private async writeSave(
        document: BinaryEditorDocument,
        targetPath: string,
        primaryDestination: vscode.Uri,
    ): Promise<void> {
        const bytes = await document.getBytes();
        const autoDumpJson = vscode.workspace
            .getConfiguration("bgforge.binaryEditor")
            .get<boolean>("autoDumpJson", false);
        // Only asked for when it will be written, and before any write, so a snapshot failure fails the save
        // whole rather than leaving the file saved beside an empty or stale sidecar.
        const snapshotJson = autoDumpJson ? await document.getSnapshotJson() : "";
        for (const write of planSave({ targetPath, bytes, snapshotJson, autoDumpJson })) {
            // The primary artifact reuses the caller's URI (preserving its scheme); the sidecar derives from
            // that same destination, through the one helper that owns the scheme rule.
            const target = write.path === targetPath ? primaryDestination : snapshotSidecarUri(primaryDestination);
            // Sequential by design: the main artifact must land before the JSON sidecar so a
            // crash never leaves a snapshot newer than the file it describes. The list is at
            // most two entries, so serial writes cost nothing.
            // eslint-disable-next-line no-await-in-loop
            await vscode.workspace.fs.writeFile(target, write.bytes);
        }
        // Only once every write landed: a failed write leaves the session dirty.
        await document.markSaved();
    }

    private post(panel: vscode.WebviewPanel, message: HostToWebview): void {
        // Every host-to-webview message funnels through here, so strref resolution lands once instead of at
        // each site that can carry rows. The document comes from the panel map rather than the
        // call sites: only the document's URI says which game (if any) the record was opened from.
        //
        // Gated on the document actually being game-backed, not just on having a URI: every resolver answers
        // undefined for a record opened off disk, so without this the common case - editing a mod's own file -
        // pays a full recursive walk of every message to find nothing.
        const uri = this.active.get(panel)?.uri;
        const resolved =
            uri === undefined || !this.gameLookups.isGameBacked(uri)
                ? message
                : withGameContext(message, {
                      strref: (strref) => this.gameLookups.strref(uri, strref),
                      slotLabel: (tables, index) => this.gameLookups.slotLabel(uri, tables, index),
                      namingTable: (kind, tables) => this.gameLookups.namingTable(uri, kind, tables),
                      colorGradient: (index) => cssGradient(this.gameLookups.colorGradient(uri)?.[index]),
                      resourceType: (decl, resref) => this.gameLookups.resourceType(uri, decl, resref),
                      flagBitNames: (ref) => this.gameLookups.flagBitNames(uri, ref),
                      // Passed directly, unlike the closures above: what can be done with a TYPE is not a
                      // property of the document this message is for.
                      canOpen: hasViewerFor,
                      canThumbnail,
                  });
        void panel.webview.postMessage(resolved);
    }

    /** Post a message to every webview panel currently showing the given document. */
    private postToDocumentPanels(document: BinaryEditorDocument, message: HostToWebview): void {
        for (const [panel, doc] of this.active) {
            if (doc === document) this.post(panel, message);
        }
    }

    /** Run the worker validate pass and push the advisory diagnostics to all of the document's panels. */
    private async pushDiagnosticsToDocument(document: BinaryEditorDocument): Promise<void> {
        const v = await document.bridge.send({ type: "validate", sessionId: document.sessionId });
        if (v.type === "diagnostics") {
            this.postToDocumentPanels(document, { type: "diagnostics", diagnostics: v.diagnostics });
        }
    }

    /** Debounce the advisory validate round-trip: a burst of rapid edits collapses to a single validate once
     *  edits settle, instead of one worker round-trip per edit. One-shot paths (open / revert / loadJson) call
     *  pushDiagnosticsToDocument directly - they are not bursty and want immediate diagnostics. */
    private scheduleDiagnostics(document: BinaryEditorDocument): void {
        const existing = this.diagnosticsTimers.get(document);
        if (existing) clearTimeout(existing);
        const timer = setTimeout(() => {
            this.diagnosticsTimers.delete(document);
            // The document may have closed while the debounce was pending; skip if no panel still shows it (its
            // bridge may be disposed). The catch covers a dispose that races the fire.
            if (!this.documentIsActive(document)) return;
            void this.pushDiagnosticsToDocument(document).catch(() => {
                /* worker gone (document closed mid-flight); advisory diagnostics, drop silently */
            });
        }, BinaryEditorProvider.DIAGNOSTICS_DEBOUNCE_MS);
        this.diagnosticsTimers.set(document, timer);
    }

    /**
     * Re-send every field with whatever the install can now name, after the open game changed.
     *
     * A changeSet rather than a re-init: the record itself has not changed, so the reader keeps their
     * selection and open tab - and the worker projects from the live model, which is the only place an
     * unsaved edit exists.
     */
    private async reproject(document: BinaryEditorDocument, panel: vscode.WebviewPanel): Promise<void> {
        try {
            // A game can open while the document is still parsing; its init is then projected against that game.
            await document.opened;
            if (!document.sessionId) return;
            const r = await document.bridge.send({ type: "reproject", sessionId: document.sessionId });
            if (r.type === "structure") this.post(panel, { type: "changeSet", changeSet: r.result.changeSet });
        } catch (error) {
            // The alternative is a panel labelled by the game that is no longer open, with nothing said.
            this.post(panel, { type: "error", message: errorText(error) });
        }
    }

    private documentIsActive(document: BinaryEditorDocument): boolean {
        for (const doc of this.active.values()) {
            if (doc === document) return true;
        }
        return false;
    }

    /** After an undo/redo: tell every panel to clear its cache and re-fetch (layout is unchanged, so
     *  selection/tab state in the webview is preserved - no re-init). */
    private refreshDocumentPanels(document: BinaryEditorDocument, changeSet?: ChangeSet): void {
        // A full changeSet refreshes everything an edit would (fields, tab count badges, cross-record dropdowns,
        // diagnostics, and the tree) while preserving selection/tab state - so undo/redo no longer leaves field
        // values or tab counts stale. The dataless fallback (no changeSet) keeps the old invalidate behavior.
        if (changeSet) {
            this.postToDocumentPanels(document, { type: "changeSet", changeSet });
            return;
        }
        this.postToDocumentPanels(document, { type: "invalidated" });
        this.scheduleDiagnostics(document);
    }

    private async dumpJson(document: BinaryEditorDocument): Promise<void> {
        // Write the canonical snapshot to the automatic sidecar path (<name>.json) - the same target the
        // autoDumpJson save-time sidecar uses - with no dialog.
        const json = await document.getSnapshotJson();
        await vscode.workspace.fs.writeFile(snapshotSidecarUri(document.uri), Buffer.from(json, "utf8"));
    }

    private async loadJson(document: BinaryEditorDocument, panel: vscode.WebviewPanel): Promise<void> {
        // Read from the automatic sidecar path (<name>.json), no dialog. Missing file -> advisory error.
        const source = snapshotSidecarUri(document.uri);
        let json: string;
        try {
            const bytes = await vscode.workspace.fs.readFile(source);
            json = Buffer.from(bytes).toString("utf8");
        } catch {
            this.post(panel, {
                type: "error",
                message: `No JSON sidecar to load for ${path.basename(document.uri.path)}.`,
            });
            return;
        }
        const r = await document.bridge.send({ type: "loadJson", sessionId: document.sessionId, json });
        if (r.type === "error") {
            this.post(panel, { type: "error", message: r.message });
            return;
        }
        if (r.type === "opened") {
            document.applyOpenResult(r.result);
            document.pushEdit("Load JSON");
            // A load can change the layout, so re-init all panels (rebuilds their view from the new model).
            this.postToDocumentPanels(document, { type: "init", open: r.result });
            await this.pushDiagnosticsToDocument(document);
        }
    }

    private getHtml(webview: vscode.Webview): string {
        return buildSharedWebviewHtml(webview, {
            cacheKey: "binary-editor-v2",
            extensionUri: this.extensionUri,
            html: WEBVIEW_HTML,
            js: WEBVIEW_JS,
            css: WEBVIEW_CSS,
        });
    }
}
