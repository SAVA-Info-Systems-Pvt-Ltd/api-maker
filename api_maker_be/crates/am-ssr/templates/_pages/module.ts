import { formatCurrency } from 'am-ssr';

/**
 * Code the pages share : `import { priceOf } from '@/lib/__NAME__'`. A module runs once per engine : what it keeps
 * in a variable is shared by the visitors, so keep nothing of a request here.
 */
export function priceOf(cents: number, currency = 'USD'): string {
    return formatCurrency(cents / 100, currency);
}

/** The total of the lines of a cart, in cents. */
export function totalOf(lines: { price: number; quantity: number }[]): number {
    return lines.reduce((total, line) => total + Math.round(line.price * 100) * line.quantity, 0);
}
