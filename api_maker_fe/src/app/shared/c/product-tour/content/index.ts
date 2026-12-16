import { ITourSection } from '../tour-types';
import { P1 } from './p1-first-api';
import { P2 } from './p2-know-your-panel';
import { P3 } from './p3-model-your-data';
import { P4 } from './p4-generated-apis';
import { P5 } from './p5-your-own-code';
import { P6 } from './p6-on-their-own';
import { P7 } from './p7-lock-it-down';
import { P8 } from './p8-test-and-debug';
import { P9 } from './p9-make-it-fast';
import { P10 } from './p10-data-across-environments';
import { P11 } from './p11-work-as-a-team';
import { P12 } from './p12-ssr-websites';
import { P13 } from './p13-run-in-production';
import { R1 } from './r1-installation';

export { PANEL_PATHS } from './paths';

/** The panel tour : the small circle first, then section by section. */
export const PANEL_SECTIONS: ITourSection[] = [P1, P2, P3, P4, P5, P6, P7, P8, P9, P10, P11, P12, P13, R1];
