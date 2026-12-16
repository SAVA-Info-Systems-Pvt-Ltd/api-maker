/** Stars out of five, with the number for screen readers. */
export default function Rating({ value }: { value: number }) {
    const full = Math.round(value);
    return (
        <span class="rating" title={`${value} out of 5`}>
            {[1, 2, 3, 4, 5].map((star) => (
                <i class={star <= full ? 'bi bi-star-fill' : 'bi bi-star'} aria-hidden="true"></i>
            ))}
            <span class="visually-hidden">{value} out of 5</span>
        </span>
    );
}
