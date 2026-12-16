import { EAPICategory } from '../../../../enums/shared/EAPICategory';

export interface ICodeHash {
    hash?: string;
    apiCategory?: EAPICategory;
    apiId?: string;
    /**
     * The file of the repository of the code (`src/custom_apis/Cart/Cart.ts`) : the debug runner names the code by it,
     * so that the breakpoints of the file stop it (notes/debugging.md of the server).
     */
    f?: string;
}
