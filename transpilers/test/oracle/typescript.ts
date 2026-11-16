import { Project } from "ts-morph";

const project = new Project({ useInMemoryFileSystem: true, skipLoadingLibFiles: true });

/** The baseline parser's zero-based refusal line, independent of the portable parser's diagnostics. */
export function syntaxRefusalLine(text: string): number {
    const source = project.createSourceFile("/reference.ts", text, { overwrite: true });
    const diagnostic = project.getProgram().getSyntacticDiagnostics(source)[0];
    const offset = diagnostic?.getStart();
    if (offset === undefined) throw new Error("Missing TypeScript syntax refusal");
    return source.getLineAndColumnAtPos(offset).line - 1;
}
