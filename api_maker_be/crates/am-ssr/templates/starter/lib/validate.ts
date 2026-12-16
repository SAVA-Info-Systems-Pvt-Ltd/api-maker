/** What a field has to be. */
export interface Rule {
    required?: boolean;
    min?: number;
    max?: number;
    email?: boolean;
    oneOf?: string[];
    pattern?: RegExp;
    message?: string;
}

/** The message of each field which is wrong. */
export type Errors = Record<string, string>;

const EMAIL = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

/**
 * Checks the fields of a form : the message of each field which is wrong, none when all are right. Check on the server
 * what a visitor sent, always : what the browser checks (`required`, `type="email"`) a visitor can skip.
 */
export function check(values: Record<string, unknown>, rules: Record<string, Rule>): Errors {
    const errors: Errors = {};
    for (const [name, rule] of Object.entries(rules)) {
        const value = values[name] == null ? '' : String(values[name]);
        const said = (text: string) => {
            errors[name] = rule.message ?? text;
        };
        if (!value) {
            if (rule.required) said('This field is required.');
            continue;
        }
        if (rule.min != null && value.length < rule.min) said(`At least ${rule.min} characters.`);
        else if (rule.max != null && value.length > rule.max) said(`At most ${rule.max} characters.`);
        else if (rule.email && !EMAIL.test(value)) said('An email address, like ann@example.com.');
        else if (rule.oneOf && !rule.oneOf.includes(value)) said(`One of : ${rule.oneOf.join(', ')}.`);
        else if (rule.pattern && !rule.pattern.test(value)) said('This value has the wrong form.');
    }
    return errors;
}
