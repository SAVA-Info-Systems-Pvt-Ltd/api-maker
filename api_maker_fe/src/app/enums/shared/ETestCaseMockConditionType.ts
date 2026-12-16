export enum ETestCaseMockConditionType {
    object = 'object',
    string = 'string',
    number = 'number',
    boolean = 'boolean',
    /** An answer only : the call fails with the errors of `mockReturnValue` (a message, or the JSON of an error or a list of them). */
    error = 'error',
}
