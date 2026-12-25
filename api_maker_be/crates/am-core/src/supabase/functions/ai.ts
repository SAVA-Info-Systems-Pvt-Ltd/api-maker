// The embeddings of `new Supabase.ai.Session('gte-small')` (API Maker), as Supabase's own runtime makes them : the same model
// (Supabase/gte-small, MIT), the same words made of a text, the same mean and length. So the vectors a project kept on Supabase
// and the ones its functions make here are of one kind.
//
// It runs in a worker of the function which asks for it (see `boot.ts`), so the function goes on meanwhile. Deno keeps the
// model (67 MB) and the WebAssembly which runs it (12 MB) with the packages of the functions : they are fetched once. The model
// is the one in half precision : its vectors are the ones of the whole model to four digits, at half its size.

import model from 'https://huggingface.co/Supabase/gte-small/resolve/93b36ff09519291b77d6000d2e86bd8565378086/onnx/model_fp16.onnx' with { type: 'bytes' }
import tokenizer from 'https://huggingface.co/Supabase/gte-small/resolve/93b36ff09519291b77d6000d2e86bd8565378086/tokenizer.json' with { type: 'json' }

// (A worker has an address, `file:///…`, whose origin is « null » : onnxruntime would make its own addresses with it.)
Object.defineProperty(globalThis, 'location', { value: undefined, configurable: true })
const ort = await import('npm:onnxruntime-web@1.22.0/wasm')

const vocabulary = new Map<string, number>(Object.entries((tokenizer as unknown as { model: { vocab: Record<string, number> } }).model.vocab))
/** The numbers the model has for what is no word : a word it does not know, the start and the end of a text. */
const [PAD, UNKNOWN, START, END] = [0, 100, 101, 102]
/** The most of them a text has, and how many Supabase's runtime makes of a shorter one. */
const [MOST, AT_LEAST] = [512, 128]
/** The numbers a text has for one of its words (`dim`). */
const WIDTH = 384
const LONGEST_WORD = 100

const isChinese = (code: number) =>
    (code >= 0x4e00 && code <= 0x9fff) || (code >= 0x3400 && code <= 0x4dbf) || (code >= 0x20000 && code <= 0x2a6df) || (code >= 0x2a700 && code <= 0x2b73f) ||
    (code >= 0x2b740 && code <= 0x2b81f) || (code >= 0x2b920 && code <= 0x2ceaf) || (code >= 0xf900 && code <= 0xfaff) || (code >= 0x2f800 && code <= 0x2fa1f)

/** The words of a text, without their accents, in small letters, each sign a word of its own. */
export function words(text: string): string[] {
    let clean = ''
    for (const letter of text) {
        const code = letter.codePointAt(0)!
        if (/[\t\n\r]/.test(letter) || /\p{White_Space}/u.test(letter)) clean += ' '
        else if (code === 0 || code === 0xfffd || /\p{C}/u.test(letter)) continue
        else clean += isChinese(code) ? ` ${letter} ` : letter
    }
    const plain = clean.normalize('NFD').replace(/\p{Mn}/gu, '').toLowerCase()
    return plain.replace(/[!-/:-@[-`{-~\p{P}]/gu, ' $& ').split(' ').filter(Boolean)
}

/** The numbers the model has for a word : the longest piece it knows, then the longest of the rest. */
function pieces(word: string): number[] {
    const letters = [...word]
    if (letters.length > LONGEST_WORD) return [UNKNOWN]
    const found: number[] = []
    for (let from = 0; from < letters.length;) {
        let to = letters.length
        let known: number | undefined
        for (; to > from; to--) {
            known = vocabulary.get((from ? '##' : '') + letters.slice(from, to).join(''))
            if (known !== undefined) break
        }
        if (known === undefined) return [UNKNOWN]
        found.push(known)
        from = to
    }
    return found
}

/** The numbers of a text, between the ones of its start and its end. */
export function numbers(text: string): number[] {
    const found: number[] = []
    for (const word of words(text)) {
        found.push(...pieces(word))
        if (found.length >= MOST - 2) break
    }
    return [START, ...found.slice(0, MOST - 2), END]
}

/** Each row of `WIDTH` numbers made of the length 1. */
function normalized(rows: Float32Array): Float32Array {
    for (let from = 0; from < rows.length; from += WIDTH) {
        const row = rows.subarray(from, from + WIDTH)
        const length = Math.hypot(...row)
        if (length) for (let at = 0; at < WIDTH; at++) row[at] /= length
    }
    return rows
}

ort.env.wasm.numThreads = 1
const session = await ort.InferenceSession.create(model)

export async function embedding(text: string, meanPool: boolean, normalize: boolean): Promise<number[]> {
    const ids = numbers(text)
    const known = ids.length
    // The mean is the one of the words alone : only who asks for every row is given the empty ones of Supabase's runtime.
    if (!meanPool) while (ids.length < AT_LEAST) ids.push(PAD)
    const tensor = (of: (id: number, at: number) => number) => new ort.Tensor('int64', BigInt64Array.from(ids, (id, at) => BigInt(of(id, at))), [1, ids.length])
    const { last_hidden_state: state } = await session.run({
        input_ids: tensor((id) => id),
        attention_mask: tensor((_, at) => (at < known ? 1 : 0)),
        token_type_ids: tensor(() => 0),
    })
    let rows = Float32Array.from(state.data as Float32Array)
    if (meanPool) {
        const mean = new Float32Array(WIDTH)
        for (let at = 0; at < known * WIDTH; at++) mean[at % WIDTH] += rows[at] / known
        rows = mean
    }
    return Array.from(normalize ? normalized(rows) : rows)
}

/** What a function asks, one after the other. */
interface Asked {
    id: number
    text: string
    meanPool: boolean
    normalize: boolean
}
declare const self: { onmessage?: (event: MessageEvent<Asked>) => void; postMessage?: (answer: unknown) => void; name?: string }
if (typeof self.postMessage === 'function') {
    let before: Promise<unknown> = Promise.resolve()
    self.onmessage = ({ data }) => {
        before = before.then(() => embedding(data.text, data.meanPool, data.normalize)).then(
            (found) => self.postMessage!({ id: data.id, found }),
            (error) => self.postMessage!({ id: data.id, error: String((error as Error)?.message ?? error) }),
        )
    }
    self.postMessage({ ready: true })
}
