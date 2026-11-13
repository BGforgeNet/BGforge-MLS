import { scanNestedBlockComment, scanPercentString, scanTildeDelimiter } from "./format";

function protect(text: string): string {
    return text.replaceAll("\r", "").replaceAll(/[ \t\r\n]/g, (c) => `\\u{${c.codePointAt(0)!.toString(16)}}`);
}

/** Independent formatter comparison view, including omitted comments. */
export function compareTra(text: string): { code: string; comments: string[] } {
    let result = "";
    const comments: string[] = [];
    let i = 0;
    while (i < text.length) {
        if (text[i] === "/" && text[i + 1] === "*") {
            const end = scanNestedBlockComment(text, i);
            comments.push(text.slice(i, end));
            i = end;
            continue;
        }
        if (text[i] === "/" && text[i + 1] === "/") {
            const start = i;
            while (i < text.length && text[i] !== "\n") i++;
            comments.push(text.slice(start, i));
            continue;
        }
        if (text[i] === "~") {
            const { delimLen, contentStart, closerStart } = scanTildeDelimiter(text, i);
            const end = closerStart !== -1 ? closerStart : text.length;
            result += protect(text.slice(contentStart, end));
            i = closerStart !== -1 ? closerStart + delimLen : text.length;
            continue;
        }
        if (text[i] === '"') {
            const start = ++i;
            const close = text.indexOf('"', i);
            i = close === -1 ? text.length : close;
            result += protect(text.slice(start, i));
            if (i < text.length) i++;
            continue;
        }
        if (text[i] === "%") {
            const end = scanPercentString(text, i);
            result += protect(text.slice(i + 1, text[end - 1] === "%" && end - 1 > i ? end - 1 : end));
            i = end;
            continue;
        }
        if (text[i] === "[") {
            const end = text.indexOf("]", i + 1);
            if (end !== -1) {
                i = end + 1;
                continue;
            }
        }
        result += text[i++];
    }
    return { code: result, comments };
}
