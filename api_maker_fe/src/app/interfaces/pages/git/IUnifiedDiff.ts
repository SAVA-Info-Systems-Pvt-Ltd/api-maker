import { EDiffLineType } from '../../../enums/pages/git/EDiffLineType';
import { IGitStatus } from '../../shared/git/IGitStatus';

export interface IDiffLine {
    type: EDiffLineType;
    text: string;
    oldNo?: number; // line number in old content, absent for added lines.
    newNo?: number; // line number in new content, absent for deleted lines.
}

export interface IDiffHunk {
    header: string; // @@ -oldStart,oldCount +newStart,newCount @@
    lines: IDiffLine[];
}

export interface IFileDiff {
    hunks: IDiffHunk[];
    additions: number;
    deletions: number;
    lineCount: number; // total number of rendered lines (all hunks), used to budget auto expansion.
    isEmpty?: boolean; // contents are identical (or only a rename/move happened).
    isTooLarge?: boolean; // file is too big to diff in the browser, use the monaco compare instead.
}

/**
 * One row of the unified diff dialog: a git status entry along with its computed diff.
 */
export interface IUnifiedDiffFile {
    index: number;
    domId: string;
    status: IGitStatus;
    path: string; // display path (starting from src/)
    typeLabel: string; // gitSyncTypeMain
    statusLetter: string; // A | M | D | ?
    diff?: IFileDiff;
    isExpanded: boolean;
}
