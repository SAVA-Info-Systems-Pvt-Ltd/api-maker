// Mirrors Monaco 0.52.2 TypeScript enums (src/types/monaco/monaco.d.ts).
// Keep these values aligned with the Monaco version loaded in iframe editor.

export enum EMonacoModuleKind {
    None = 0,
    CommonJS = 1,
    AMD = 2,
    UMD = 3,
    System = 4,
    ES2015 = 5,
    ESNext = 99,
}

/** `moduleDetection` of TypeScript (`ModuleDetectionKind`). */
export enum EMonacoModuleDetectionKind {
    Legacy = 1,
    Auto = 2,
    /** Every file of code is a module : two files never share what they declare at their top. */
    Force = 3,
}

export enum EMonacoJsxEmit {
    None = 0,
    Preserve = 1,
    React = 2,
    ReactNative = 3,
    ReactJSX = 4,
    ReactJSXDev = 5,
}

export enum EMonacoNewLineKind {
    CarriageReturnLineFeed = 0,
    LineFeed = 1,
}

export enum EMonacoScriptTarget {
    ES3 = 0,
    ES5 = 1,
    ES2015 = 2,
    ES2016 = 3,
    ES2017 = 4,
    ES2018 = 5,
    ES2019 = 6,
    ES2020 = 7,
    ESNext = 99,
    JSON = 100,
    Latest = 99,
}

export enum EMonacoModuleResolutionKind {
    Classic = 1,
    NodeJs = 2,
}
