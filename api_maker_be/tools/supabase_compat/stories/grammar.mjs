// The grammar of the Data API : texts which are written wrong in every way a machine thinks of, the same ones at each run. Right ones
// are changed by one or two characters, put into one parameter of a read, and asked. What counts is what PostgREST says it stopped at
// (`PGRST100`), or that it reads the text : the database's own words are the ones of the story of the Data API.
const right = {
  select: ['id,name', '*', 'n:name', 'name::text', 'id::text,rating::int', 'extra->city', 'extra->>city', 'extra->deep->list->0', 'x:extra->deep->>n', 'extra->"0"', '"name"', '"na\\"me"', 'books(id,title),id', 'b:books(id)', 'books!inner(id)', 'books!books_author_id_fkey!inner(id)', '...books(ids:id)', 'books(id,reviews(nr,stars),shelves(label))', 'count()', 'c:count()::int', 'rating.avg()::int', 'a:rating.sum()', 'extra->deep->n.sum()', 'rating::int.max()::text', 'first name', 'a-b', 'a->b-c', 'authors( id , name )'],
  order: ['id', 'id.asc', 'id.desc.nullslast,name', 'name.nullsfirst', 'extra->>city.desc', 'books(id).desc', '"first name".asc', ' id , name '],
  filter: ['eq.1', 'not.eq.1', 'in.(1,2,3)', 'in.("a,b",c)', 'in.("a\\"b")', 'is.null', 'is.NOT_NULL', 'not.is.unknown', 'like(any).{a,b}', 'eq(all).{1}', 'fts(english).cat', 'plfts.cat', 'isdistinct.2', 'nxr.[1,2)', 'adj.[1,2)', 'imatch.^a', 'gte.2'],
  or: ['(id.eq.1,id.eq.2)', '(id.eq.1,and(id.gt.1,id.lt.3))', '(name.eq."a,b",id.in.(1,2))', '(not.and(id.eq.1,id.eq.2),name.not.is.null)', '(tags.cs.{a,b},extra->>city.eq.x)', '( id.eq.1 , id.eq.2 )', '(name.fts(english).cat,id.eq(any).{1,2})'],
  name: ['id', 'books.id', 'extra->>city', '"first name"', 'books.reviews.nr', 'extra->deep->0', 'a-b'],
  columns: ['id,name', '"first name",id', 'id , name'],
}
const letters = ['.', ',', '(', ')', ':', '"', '-', '>', '!', '*', ' ', '\\', '{', '}', '&', 'x', '1', 'é', '\t', "'", '_', '$', '/', '=']

/** The same numbers at each run, from 0 up to 1. */
function numbers(seed) {
  return () => { seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296 }
}

export default async function grammar(side) {
  const next = numbers(Number(process.env.AM_COMPAT_SEED ?? 11)), pick = (list) => list[Math.floor(next() * list.length)]
  const changed = (text) => {
    const at = Math.floor(next() * (text.length + 1)), way = next()
    if (way < 0.35) return text.slice(0, at) + pick(letters) + text.slice(at)
    if (way < 0.65) return text.slice(0, at) + text.slice(at + 1)
    if (way < 0.85) return text.slice(0, at) + pick(letters) + text.slice(at + 1)
    return text.slice(0, at)
  }
  const texts = new Set()
  for (const [part, all] of Object.entries(right)) for (const text of all) {
    texts.add(`${part} ${text}`)
    for (let i = 0; i < Number(process.env.AM_COMPAT_RANDOM ?? 600) / 30; i++) texts.add(`${part} ${next() < 0.7 ? changed(text) : changed(changed(text))}`)
  }
  const query = { select: (text) => ['select', text], order: (text) => ['order', text], filter: (text) => ['id', text], or: (text) => ['or', text], name: (text) => [text, 'eq.1'], columns: (text) => ['columns', text] }
  const waiting = [...texts]
  await Promise.all(Array.from({ length: 8 }, async () => {
    for (let step; (step = waiting.shift()) !== undefined; ) {
      const part = step.slice(0, step.indexOf(' ')), [name, value] = query[part](step.slice(part.length + 1))
      const of = ['order', 'limit', 'offset', 'and', 'or', 'select', 'columns', 'on_conflict'].includes(name.split('.').at(-1)) && part === 'name'
      if (of) continue
      const said = await side.ask(null, 'GET', `/rest/v1/authors?${encodeURIComponent(name)}=${encodeURIComponent(value)}&limit=0`, { headers: { 'Accept-Profile': 'probe' } })
      side.note(step, said.json?.code === 'PGRST100' ? `${said.json.message} | ${said.json.details}` : said.status < 500 ? 'read' : `${said.status} ${said.text}`)
    }
  }))
}
