export enum EBSONType {
    double = 'double',
    string = 'string',
    object = 'object',
    array = 'array',
    binData = 'binData',
    undefined = 'undefined', // Deprecated
    objectId = 'objectId',
    bool = 'bool',
    date = 'date',
    null = 'null',
    regex = 'regex',
    dbPointer = 'dbPointer', // Deprecated
    javascript = 'javascript',
    symbol = 'symbol', // Deprecated
    javascriptWithScope = 'javascriptWithScope',
    int = 'int',
    timestamp = 'timestamp',
    long = 'long',
    decimal = 'decimal',
    minKey = 'minKey',
    maxKey = 'maxKey',
}
