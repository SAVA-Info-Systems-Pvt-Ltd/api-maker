export interface IPostmanCGLanguageListRes {
    key: string;
    label: string;
    syntax_mode: string;
    variant: string;
    variants: [{ key: string; }];
    options: any;

    // temp fields
    url: string;
    method: string;
    header: any[];
    body: any;
    bodyMode: EPostmanBodyMode; // raw | urlencoded  | formdata | file |
    queryParams: any;
}

export enum EPostmanBodyMode {
    raw = 'raw',
    urlencoded = 'urlencoded',
    formdata = 'formdata',
    file = 'file',
}
