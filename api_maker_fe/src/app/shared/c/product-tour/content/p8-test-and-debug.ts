import { ITourSection } from '../tour-types';
import { TEST_CASES, testing } from './pages';

export const P8: ITourSection = {
    id: 'p8',
    title: 'Test your code',
    sub: 'Find what is wrong before your users do.',
    icon: 'fas fa-bug',
    finish: 'Your code has tests.',
    steps: [
        {
            id: 'api-testing',
            title: 'Keep your requests',
            what: 'Save a request as a state and come back to it. Export it as code in the language of your app.',
            doIt: ['Save a request as a state.', 'Export it as code.'],
            route: testing('SCHEMA_GET_ALL'),
            videos: ['api-testing'],
            docs: ['v4/docs/features/developer-tools'],
        },
        {
            id: 'test-cases',
            title: 'Write a test case',
            what: 'A test case calls your code and checks the answer. It runs in the panel, or with npm run test.',
            doIt: ['Press New.', 'Write a test for a custom API.', 'Press Run.'],
            route: TEST_CASES,
            spots: [{
                at: '[data-tour="test-case-add"]',
                line: 0,
            }, {
                at: '[data-tour="test-case-run"]',
                line: 2,
            }],
            tick: {
                kind: 'fact',
                fact: 'testCase',
            },
            videos: ['test-cases'],
            docs: ['v4/docs/test-cases/test-cases'],
            covers: ['Test Cases'],
        },
        {
            id: 'test-mocks',
            title: 'Mock what you do not own',
            what: 'A mock answers in place of a database or an outside API, so a test runs anywhere and proves one thing.',
            doIt: ['Add a mock to the test case.', 'Run it again.'],
            route: TEST_CASES,
            videos: ['test-cases-in-depth'],
            docs: ['v4/docs/test-cases/test-cases'],
        },
        {
            id: 'coverage',
            title: 'See what your tests miss',
            what: 'Run with coverage and see which lines of your code were reached.',
            doIt: ['Run the test case with coverage.', 'Read the result.'],
            route: TEST_CASES,
            videos: ['code-coverage'],
            docs: ['v4/docs/test-cases/test-cases'],
        },
    ],
};
