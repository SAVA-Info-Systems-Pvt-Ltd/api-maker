import { ITourGuide } from '../tour-types';

export const TEST_CASES: ITourGuide = {
    page: 'Test Cases',
    route: '/api-info/test-cases',
    about: 'Test cases for your custom APIs and utility classes, with mocks and coverage.',
    items: [
        {
            at: '[data-tour="test-case-add"]',
            title: 'New test case',
            say: 'Write a test for a custom API or a utility class.',
        },
        {
            at: '[data-tour="test-case-run"]',
            title: 'Run',
            say: 'Runs the test case you have open.',
        },
    ],
};
