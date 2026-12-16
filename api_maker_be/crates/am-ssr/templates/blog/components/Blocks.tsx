import type { Block } from '@/lib/posts';

/** A text with `code` between backticks : the code in `<code>`, everything escaped. */
function Inline({ text }: { text: string }) {
    return (
        <>
            {text.split(/(`[^`]+`)/).map((part) => (part.startsWith('`') && part.endsWith('`') && part.length > 2 ? <code>{part.slice(1, -1)}</code> : part))}
        </>
    );
}

/**
 * The body of a post, from its blocks : each kind of block is an element. Nothing in a post is written as HTML : a
 * post an editor wrote can not slip a script into the page.
 */
export default function Blocks({ blocks }: { blocks: Block[] }) {
    return (
        <>
            {blocks.map((block) => {
                switch (block.type) {
                    case 'h2':
                        return <h2>{block.text}</h2>;
                    case 'h3':
                        return <h3>{block.text}</h3>;
                    case 'code':
                        return (
                            <pre>
                                <code class={block.lang ? `language-${block.lang}` : undefined}>{block.text}</code>
                            </pre>
                        );
                    case 'quote':
                        return (
                            <blockquote>
                                <p>{block.text}</p>
                            </blockquote>
                        );
                    case 'list':
                        return (
                            <ul>
                                {(block.items ?? []).map((item) => (
                                    <li>
                                        <Inline text={item} />
                                    </li>
                                ))}
                            </ul>
                        );
                    case 'callout':
                        return (
                            <aside class="callout">
                                <Inline text={block.text ?? ''} />
                            </aside>
                        );
                    default:
                        return (
                            <p>
                                <Inline text={block.text ?? ''} />
                            </p>
                        );
                }
            })}
        </>
    );
}
