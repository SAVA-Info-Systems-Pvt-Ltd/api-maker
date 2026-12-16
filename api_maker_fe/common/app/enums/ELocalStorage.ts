export enum ELocalStorage {
    USER = 'USER',
    LOCAL_SECRET = 'LOCAL_SECRET', // the passphrase of what the panel keeps encrypted in this storage (GeneralCS.localSecret), made at random once per browser
    THEME = 'THEME',
    BACKEND_SETTINGS = 'BACKEND_SETTINGS',
    MONACO_WORD_WRAP_RESPONSE_EDITOR = 'MONACO_WORD_WRAP_RESPONSE_EDITOR',
    API_TESTING_HISTORY_RECORDING = 'API_TESTING_HISTORY_RECORDING',
    API_TESTING_HISTORY_APPLY_CODE = 'API_TESTING_HISTORY_APPLY_CODE',
    API_TESTING_CUSTOM_AUTHORIZATION = 'API_TESTING_CUSTOM_AUTHORIZATION', // x-custom-authorization value, kept encrypted.
    MONACO_FONT_SIZE = 'MONACO_FONT_SIZE',
    MONACO_FONT = 'MONACO_FONT', // the font file of the Monaco editor iframes ("<version>:<base64>"), kept by MonacoFrameCS so no editor waits for it
    MONACO_PREFETCHED = 'MONACO_PREFETCHED', // the CDN folder of Monaco this browser has already fetched ahead of the first editor (MonacoFrameCS)
    // Written by the editor iframe itself (src/assets/public/monaco-editor/index.js), listed here so the names are known :
    MONACO_TYPES_EPOCH = 'MONACO_TYPES_EPOCH', // mark of this login : the type files kept in IndexedDB ("am-monaco-types") are only used with the mark they were stored under, so the logout (which empties localStorage) drops them
    MONACO_TYPES_LAST = 'MONACO_TYPES_LAST', // the last request of types (no token), which the next editor starts with before its page asks
    CONSOLE_LOG_REFRESH_TIME = 'CONSOLE_LOG_REFRESH_TIME',

    NEW_TITLE = 'NEW_TITLE', // suggest new title to user in ctrl+b

    // remembered tree/table view preference per screen
    VIEW_MODE_CUSTOM_API = 'VIEW_MODE_CUSTOM_API',
    VIEW_MODE_WEB_SOCKET_EVENTS = 'VIEW_MODE_WEB_SOCKET_EVENTS',


    SECURITY_REPORT_AUTO_SCAN_OPEN = 'SECURITY_REPORT_AUTO_SCAN_OPEN', // the "Automatic scans" panel of the API Security Report is open
    TEST_CASES_COVERAGE = 'TEST_CASES_COVERAGE', // the runs of the Test Cases page collect the code coverage
    TEST_CASES_PANEL_TAB = 'TEST_CASES_PANEL_TAB', // the tab of the run panel of the Test Cases page (results or coverage)
    IDE_LAYOUT = 'IDE_LAYOUT', // `IDE_LAYOUT:<account>` : the layout of the IDE of the editors, its tabs, the files opened last (IdeCS)
}
