// Declarations of one TypeScript file, as ts-morph's in-memory project emits them (TypescriptUtils.convertTsToTypeDefinitions).
(function () {
    const libDir = '/node_modules/typescript/lib/';
    const fileName = '/MyTypeDefinitionFile.ts';
    const parsed = new Map(); // the lib files, parsed once
    const options = {
        module: ts.ModuleKind.CommonJS,
        target: ts.ScriptTarget.ES2021,
        declaration: true,
        emitDeclarationOnly: true,
        types: [],
        typeRoots: [],
        moduleResolution: ts.ModuleResolutionKind.NodeJs,
        skipLibCheck: true,
        skipDefaultLibCheck: true,
    };
    const libText = name => (name.startsWith(libDir) ? globalThis.__amLibs[name.slice(libDir.length)] : undefined);
    globalThis.__amDts = function (code) {
        let out = '';
        const host = {
            getSourceFile(name, languageVersion) {
                if (name === fileName) return ts.createSourceFile(name, code, languageVersion, false);
                const text = libText(name);
                if (text === undefined) return undefined;
                const key = name + ':' + JSON.stringify(languageVersion);
                if (!parsed.has(key)) parsed.set(key, ts.createSourceFile(name, text, languageVersion, false));
                return parsed.get(key);
            },
            getDefaultLibFileName: opts => libDir + ts.getDefaultLibFileName(opts),
            writeFile: (name, text) => { out = text; },
            getCurrentDirectory: () => '/',
            getDirectories: () => [],
            fileExists: name => name === fileName || libText(name) !== undefined,
            readFile: name => (name === fileName ? code : libText(name)),
            getCanonicalFileName: name => name,
            useCaseSensitiveFileNames: () => true,
            getNewLine: () => '\n',
            directoryExists: () => true,
        };
        const program = ts.createProgram([fileName], options, host);
        program.emit(undefined, (name, text) => { out = text; }, undefined, true);
        return out;
    };
})();
