import { Injectable } from '@angular/core';
import { EDiffLineType } from '../../enums/pages/git/EDiffLineType';
import { IDiffHunk, IDiffLine, IFileDiff } from '../../interfaces/pages/git/IUnifiedDiff';

interface IDiffOp {
    type: EDiffLineType;
    text: string;
}

interface IDiffAnchor {
    aIndex: number;
    bIndex: number;
}

/**
 * Line based text diff (GitHub style unified diff) computed in the browser.
 * Used by the git unified diff dialog, where all changed files are shown in one place.
 *
 * Big files are split on lines that appear exactly once on both sides (patience diff), which keeps
 * the expensive LCS table small even when the changes are scattered across a few thousand lines.
 */
@Injectable({ providedIn: 'root' })
export class DiffS {
    /** The LCS table needs (old lines + 1) * (new lines + 1) cells, so blocks bigger than this are not minimised. */
    private readonly maxLcsCells = 1500000;
    /** Files bigger than this are not diffed at all, they can still be opened in the monaco compare editor. */
    private readonly maxFileLines = 60000;
    private readonly maxRecursionDepth = 25;
    private readonly defaultContext = 3;

    computeFileDiff(oldContent: any, newContent: any, context: number = this.defaultContext): IFileDiff {
        const diff: IFileDiff = {
            hunks: [],
            additions: 0,
            deletions: 0,
            lineCount: 0,
        };

        const oldText = this.toText(oldContent);
        const newText = this.toText(newContent);
        if (oldText === newText) {
            diff.isEmpty = true;
            return diff;
        }

        const oldLines = this.splitLines(oldText);
        const newLines = this.splitLines(newText);
        if (oldLines.length + newLines.length > this.maxFileLines) {
            diff.isTooLarge = true;
            return diff;
        }

        const ops: IDiffOp[] = [];
        this.diffRange(oldLines, 0, oldLines.length, newLines, 0, newLines.length, ops, 0);

        for (const op of ops) {
            if (op.type === EDiffLineType.ADD) diff.additions++;
            else if (op.type === EDiffLineType.DEL) diff.deletions++;
        }
        if (!diff.additions && !diff.deletions) {
            diff.isEmpty = true;
            return diff;
        }

        diff.hunks = this.buildHunks(this.numberLines(ops), context);
        diff.lineCount = diff.hunks.reduce((total, hunk) => total + hunk.lines.length + 1, 0); // + 1 for the hunk header row.
        return diff;
    }

    /**
     * Diffs a[aStart, aEnd) against b[bStart, bEnd) and appends the operations, in file order, to `ops`.
     */
    private diffRange(a: string[], aStart: number, aEnd: number, b: string[], bStart: number, bEnd: number, ops: IDiffOp[], depth: number): void {
        // Equal head/tail lines are never part of a change.
        while (aStart < aEnd && bStart < bEnd && a[aStart] === b[bStart]) {
            ops.push({
                type: EDiffLineType.CONTEXT,
                text: a[aStart],
            });
            aStart++;
            bStart++;
        }
        const suffix: IDiffOp[] = [];
        while (aEnd > aStart && bEnd > bStart && a[aEnd - 1] === b[bEnd - 1]) {
            aEnd--;
            bEnd--;
            suffix.push({
                type: EDiffLineType.CONTEXT,
                text: a[aEnd],
            });
        }

        const aLength = aEnd - aStart;
        const bLength = bEnd - bStart;
        if (!aLength && bLength) {
            for (let j = bStart; j < bEnd; j++) {
                ops.push({
                    type: EDiffLineType.ADD,
                    text: b[j],
                });
            }
        } else if (aLength && !bLength) {
            for (let i = aStart; i < aEnd; i++) {
                ops.push({
                    type: EDiffLineType.DEL,
                    text: a[i],
                });
            }
        } else if (aLength && bLength) {
            const anchors = depth < this.maxRecursionDepth ? this.findAnchors(a, aStart, aEnd, b, bStart, bEnd) : [];
            if (anchors.length) {
                let aIndex = aStart;
                let bIndex = bStart;
                for (const anchor of anchors) {
                    this.diffRange(a, aIndex, anchor.aIndex, b, bIndex, anchor.bIndex, ops, depth + 1);
                    ops.push({
                        type: EDiffLineType.CONTEXT,
                        text: a[anchor.aIndex],
                    });
                    aIndex = anchor.aIndex + 1;
                    bIndex = anchor.bIndex + 1;
                }
                this.diffRange(a, aIndex, aEnd, b, bIndex, bEnd, ops, depth + 1);
            } else if (aLength * bLength <= this.maxLcsCells) {
                ops.push(...this.lcsDiff(a.slice(aStart, aEnd), b.slice(bStart, bEnd)));
            } else { // nothing in common to align on, show the block as a plain replacement.
                for (let i = aStart; i < aEnd; i++) {
                    ops.push({
                        type: EDiffLineType.DEL,
                        text: a[i],
                    });
                }
                for (let j = bStart; j < bEnd; j++) {
                    ops.push({
                        type: EDiffLineType.ADD,
                        text: b[j],
                    });
                }
            }
        }

        for (let i = suffix.length - 1; i >= 0; i--) ops.push(suffix[i]);
    }

    /**
     * Lines occurring exactly once on both sides are almost certainly the same line, so they are used
     * as split points. Only the longest increasing run of them is kept, otherwise the anchors would cross.
     */
    private findAnchors(a: string[], aStart: number, aEnd: number, b: string[], bStart: number, bEnd: number): IDiffAnchor[] {
        const aInfo = this.getLineOccurrences(a, aStart, aEnd);
        const bInfo = this.getLineOccurrences(b, bStart, bEnd);

        const pairs: IDiffAnchor[] = [];
        bInfo.forEach((bEntry, text) => {
            if (bEntry.count !== 1) return;
            const aEntry = aInfo.get(text);
            if (aEntry && aEntry.count === 1) {
                pairs.push({
                    aIndex: aEntry.index,
                    bIndex: bEntry.index,
                });
            }
        });
        if (!pairs.length) return pairs;

        pairs.sort((first, second) => first.aIndex - second.aIndex);
        return this.longestIncreasingByNewIndex(pairs);
    }

    private getLineOccurrences(lines: string[], start: number, end: number): Map<string, { count: number, index: number }> {
        const occurrences = new Map<string, { count: number, index: number }>();
        for (let i = start; i < end; i++) {
            const entry = occurrences.get(lines[i]);
            if (entry) entry.count++;
            else {
                occurrences.set(lines[i], {
                    count: 1,
                    index: i,
                });
            }
        }
        return occurrences;
    }

    private longestIncreasingByNewIndex(pairs: IDiffAnchor[]): IDiffAnchor[] {
        if (pairs.length < 2) return pairs;

        const tails: number[] = []; // tails[length - 1] = index of the pair ending the best run of that length.
        const previous: number[] = new Array(pairs.length).fill(-1);
        for (let i = 0; i < pairs.length; i++) {
            let low = 0;
            let high = tails.length;
            while (low < high) {
                const middle = (low + high) >> 1;
                if (pairs[tails[middle]].bIndex < pairs[i].bIndex) low = middle + 1;
                else high = middle;
            }
            if (low > 0) previous[i] = tails[low - 1];
            tails[low] = i;
        }

        const anchors: IDiffAnchor[] = [];
        for (let i = tails[tails.length - 1]; i >= 0; i = previous[i]) anchors.push(pairs[i]);
        return anchors.reverse();
    }

    /**
     * Classic LCS diff. Deletions are emitted before additions so a replaced block reads
     * as "old lines, then new lines", the same way git/GitHub show it.
     */
    private lcsDiff(oldLines: string[], newLines: string[]): IDiffOp[] {
        const oldLength = oldLines.length;
        const newLength = newLines.length;
        if (!oldLength) {
            return newLines.map(text => ({
                type: EDiffLineType.ADD,
                text,
            }));
        }
        if (!newLength) {
            return oldLines.map(text => ({
                type: EDiffLineType.DEL,
                text,
            }));
        }

        const width = newLength + 1;
        const lcs = new Int32Array((oldLength + 1) * width);
        for (let i = oldLength - 1; i >= 0; i--) {
            for (let j = newLength - 1; j >= 0; j--) {
                lcs[i * width + j] = oldLines[i] === newLines[j]
                    ? lcs[(i + 1) * width + j + 1] + 1
                    : Math.max(lcs[(i + 1) * width + j], lcs[i * width + j + 1]);
            }
        }

        const ops: IDiffOp[] = [];
        let oldIndex = 0;
        let newIndex = 0;
        while (oldIndex < oldLength && newIndex < newLength) {
            if (oldLines[oldIndex] === newLines[newIndex]) {
                ops.push({
                    type: EDiffLineType.CONTEXT,
                    text: oldLines[oldIndex],
                });
                oldIndex++;
                newIndex++;
            } else if (lcs[(oldIndex + 1) * width + newIndex] >= lcs[oldIndex * width + newIndex + 1]) {
                ops.push({
                    type: EDiffLineType.DEL,
                    text: oldLines[oldIndex],
                });
                oldIndex++;
            } else {
                ops.push({
                    type: EDiffLineType.ADD,
                    text: newLines[newIndex],
                });
                newIndex++;
            }
        }
        while (oldIndex < oldLength) {
            ops.push({
                type: EDiffLineType.DEL,
                text: oldLines[oldIndex++],
            });
        }
        while (newIndex < newLength) {
            ops.push({
                type: EDiffLineType.ADD,
                text: newLines[newIndex++],
            });
        }
        return ops;
    }

    private numberLines(ops: IDiffOp[]): IDiffLine[] {
        const lines: IDiffLine[] = [];
        let oldNo = 1;
        let newNo = 1;
        for (const op of ops) {
            if (op.type === EDiffLineType.ADD) {
                lines.push({
                    type: op.type,
                    text: op.text,
                    newNo: newNo++,
                });
            } else if (op.type === EDiffLineType.DEL) {
                lines.push({
                    type: op.type,
                    text: op.text,
                    oldNo: oldNo++,
                });
            } else {
                lines.push({
                    type: op.type,
                    text: op.text,
                    oldNo: oldNo++,
                    newNo: newNo++,
                });
            }
        }
        return lines;
    }

    /**
     * Keeps `context` unchanged lines around every change and drops everything else,
     * merging neighbour changes into a single hunk when their context overlaps.
     */
    private buildHunks(lines: IDiffLine[], context: number): IDiffHunk[] {
        const ranges: { start: number, end: number }[] = [];
        for (let index = 0; index < lines.length; index++) {
            if (lines[index].type === EDiffLineType.CONTEXT) continue;
            const start = Math.max(0, index - context);
            const end = Math.min(lines.length - 1, index + context);
            const last = ranges[ranges.length - 1];
            if (last && start <= last.end + 1) last.end = Math.max(last.end, end);
            else {
                ranges.push({
                    start,
                    end,
                });
            }
        }

        return ranges.map(range => {
            const hunkLines = lines.slice(range.start, range.end + 1);
            let oldStart = 0;
            let oldCount = 0;
            let newStart = 0;
            let newCount = 0;
            for (const line of hunkLines) {
                if (line.oldNo) {
                    if (!oldStart) oldStart = line.oldNo;
                    oldCount++;
                }
                if (line.newNo) {
                    if (!newStart) newStart = line.newNo;
                    newCount++;
                }
            }
            return {
                header: `@@ -${oldStart},${oldCount} +${newStart},${newCount} @@`,
                lines: hunkLines,
            };
        });
    }

    /**
     * Git status entries hold plain file content, but a few sync types (config.ts / docs.json properties)
     * carry an object instead, so those are pretty printed before diffing.
     */
    private toText(value: any): string {
        if (value === undefined || value === null) return '';
        const text = typeof value === 'string' ? value : this.safeStringify(value);
        return text.replace(/\r\n/g, '\n');
    }

    private safeStringify(value: any): string {
        try {
            return JSON.stringify(value, null, 4);
        } catch (e) {
            return String(value);
        }
    }

    private splitLines(text: string): string[] {
        if (!text.length) return [];
        const lines = text.split('\n');
        if (lines[lines.length - 1] === '') lines.pop(); // trailing newline is not a line of its own.
        return lines;
    }
}
