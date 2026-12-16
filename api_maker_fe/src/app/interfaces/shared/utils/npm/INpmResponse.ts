export interface INpmResponse {
    _id: string; // it will be same as name
    name: string;
    description: string;

    // links
    npmLink: string;
    homePageLink: string;
    repoLink: string;
    bugsLink: string;
}
