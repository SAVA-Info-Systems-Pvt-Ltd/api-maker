import { slugify } from 'am-ssr';
import type { Block } from '@/lib/docs';

/** A text with `code` between backticks : the code in `<code>`, everything escaped. */
function Inline({ text }: { text: string }) {
    return <>{text.split(/(`[^`]+`)/).map((part) => (part.length > 2 && part.startsWith('`') && part.endsWith('`') ? <code>{part.slice(1, -1)}</code> : part))}</>;
}

/** A page of the docs from its blocks : a heading gets an id, which the list « On this page » links to. */
export default function Blocks({ blocks }: { blocks: Block[] }) {
    return (
        <>
            {blocks.map((block) => {
                const text = block.text ?? '';
                switch (block.type) {
                    case 'h2':
                    case 'h3': {
                        const id = slugify(text);
                        const Tag = block.type;
                        return (
                            <Tag id={id}>
                                {text} <a class="anchor" href={`#${id}`} aria-label={`Link to ${text}`}>#</a>
                            </Tag>
                        );
                    }
                    case 'code':
                        return (
                            <pre>
                                <code class={block.lang ? `language-${block.lang}` : undefined}>{text}</code>
                            </pre>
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
                    case 'note':
                    case 'warning':
                        return (
                            <aside class={`callout callout-${block.type}`}>
                                <strong>{block.type === 'note' ? 'Note' : 'Warning'}</strong>
                                <p>
                                    <Inline text={text} />
                                </p>
                            </aside>
                        );
                    default:
                        return (
                            <p>
                                <Inline text={text} />
                            </p>
                        );
                }
            })}
        </>
    );
}
