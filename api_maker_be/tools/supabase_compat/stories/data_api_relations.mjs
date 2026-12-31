// The Data API where tables meet : more than one way between two of them and how a request names one, one-to-one, keys of two columns, views,
// a table with itself ; and the operators which take a list of values. Every write is taken back (`tx=rollback`).

const KEEP = ['content-type', 'content-range', 'location', 'preference-applied', 'allow']

/** What is embedded, asked of each table : a way there is, each way it can be named, and names of none. */
const selects = {
  films: [
    'title,actors(name)', 'title,actors!director(name)', 'title,actors!writer(name)', 'title,actors!star(name)', 'title,actors!films_director_fkey(name)', 'title,actors!films_star_fkey(name)', 'title,actors!parts_played(name)', 'title,actors!stand_ins(name)', 'title,actors!nope(name)', 'title,actors!parts_played_film_id_fkey(name)', 'title,actors!inner(name)', 'title,actors!director!inner(name)', 'title,actors!inner!director(name)', 'title,actors!left(name)',
    'title,director(name)', 'title,writer(name),director(name)', 'title,made_by:director(name)', 'title,made_by:actors!director(name)', 'title,films_director_fkey(name)', 'title,x:films_writer_fkey(name)', 'title,star(name)', 'title,title(name)', 'title,director,made_by:director(name)', 'title,director(*)', 'title,d:director(name,films(title))', 'title,d:director(name,films!director(title))',
    'title,posters(url)', 'title,budgets(amount)', 'title,posters(url),budgets(amount)', 'title,posters!inner(url)', 'title,p:posters(url)', 'title,...posters(url)', 'title,...budgets(amount)', 'title,...actors!director(by:name)', 'title,...director(by:name)', 'title,...actors(name)', 'title,...parts_played(called)', 'title,...parts_played(called,actor_id)', 'title,...posters(url,...films(again:title))',
    'title,scenes(nr,place)', 'title,scenes(nr,takes(id,good))', 'title,scenes!inner(nr,takes!inner(id))', 'title,takes(id)', 'title,parts_played(called,actors(name))', 'title,parts_played(count)', 'title,parts_played(n:count())', 'title,parts_played(called.max())', 'title,actors!director(count)', 'title,stand_ins(*)', 'title,film_list(title)', 'title,known_actors!director(name)', 'title,known_actors(name)', 'title,authors(name)',
  ],
  actors: [
    'name,films(title)', 'name,films!director(title)', 'name,films!writer(title)', 'name,films!films_writer_fkey(title)', 'name,films!parts_played(title)', 'name,films!stand_ins(title)', 'name,films_director_fkey(title)', 'name,made:films!director(title),wrote:films!writer(title)', 'name,made:films!director!inner(title)', 'name,parts_played(called,films(title))', 'name,film_list(title)', 'name,film_list!director(title)', 'name,film_list!film_list_director_fkey(title)',
    'name,follows(since)', 'name,follows!follower(since)', 'name,follows!follows_followed_fkey(since)', 'name,actors(name)', 'name,actors!follows(name)', 'name,actors!follower(name)', 'name,actors!follows_follower_fkey(name)', 'name,follows_follower_fkey(name)', 'name,follows!follower(since,actors!followed(name))', 'name,known_actors(name)', 'name,...films!director(title)', 'name,...actors!parts_played(name)',
  ],
  follows: ['since,actors(name)', 'since,follower(name),followed(name)', 'since,actors!follower(name)', 'since,a:actors!follows_follower_fkey(name),b:actors!follows_followed_fkey(name)', 'since,...follower(by:name),...followed(of:name)', 'since,known_actors!follower(name)'],
  posters: ['url,films(title)', 'url,films(title,budgets(amount))', 'url,...films(title)', 'url,film_list(title)', 'url,film_id(title)'], budgets: ['amount,films(title)', 'amount,films(title,posters(url))', 'amount,film_id(title)'],
  takes: ['id,scenes(place)', 'id,scenes(place,films(title))', 'id,scenes!takes_film_id_scene_nr_fkey(place)', 'id,scenes!film_id(place)', 'id,...scenes(place)', 'id,films(title)', 'id,film_id(place)'], scenes: ['nr,takes(id)', 'nr,takes!inner(id)', 'nr,films(title)', 'nr,takes(count)'],
  film_list: ['title,actors(name)', 'title,actors!director(name)', 'title,director(name)', 'title,writer(name)', 'title,actors!film_list_director_fkey(name)', 'title,actors!films_director_fkey(name)', 'title,posters(url)', 'title,budgets(amount)', 'title,scenes(nr)', 'title,actors!parts_played(name)', 'title,known_actors!director(name)', 'title,parts_played(called)'],
  known_actors: ['name,films(title)', 'name,films!director(title)', 'name,film_list!director(title)', 'name,follows!follower(since)', 'name,known_actors!follows(name)'],
  parts_played: ['called,films(title),actors(name)', 'called,films(title,actors!director(name))', 'called,film_id(title)', 'called,stand_ins(*)'],
}

/** Conditions on what is embedded, orders by it, and ranges of it. */
const asks = [
  'films?select=title,made_by:director(name)&made_by=is.null', 'films?select=title,made_by:director(name)&made_by=not.is.null', 'films?select=title,made_by:director(name)&made_by=eq.1', 'films?select=title,made_by:director(name)&made_by=is.true', 'films?select=title,made_by:director(name)&made_by=in.(1,2)', 'films?select=title,posters(url)&posters=is.null', 'films?select=title,posters(url)&posters=not.is.null', 'films?select=title,posters()&posters=not.is.null', 'films?select=title,parts_played()&parts_played=is.null', 'films?select=title,posters(url),budgets(amount)&or=(posters.is.null,budgets.not.is.null)', 'films?select=title,posters(url)&not.and=(posters.is.null,id.gt.1)', 'films?select=title,posters(url)&posters=not.eq.1', 'films?select=title,posters(url)&or=(posters.eq.1,id.eq.1)',
  'films?select=title,made_by:director(name)&made_by.name=eq.Ann', 'films?select=title,made_by:director!inner(name)&made_by.name=eq.Ann', 'films?select=title,director(name)&director.name=eq.Ann', 'films?select=title,director(name)&director=eq.1', 'films?select=title,actors!director!inner(name)&actors.name=eq.Ann', 'films?select=title,actors!director!inner(name)&actors.name=eq.Ann&actors.born=lt.1975', 'films?select=title,a:actors!director(name),b:actors!writer(name)&b.name=eq.Bob', 'films?select=title,posters!inner(url)&posters.url=is.null', 'films?select=title,scenes!inner(nr,takes!inner(id))&scenes.takes.good=is.true', 'films?select=title,actors!parts_played!inner(name)&actors.name=like.D*',
  'films?select=title,director(name)&order=director(name)', 'films?select=title,director(name)&order=director(name).desc.nullsfirst', 'films?select=title,made_by:director(name)&order=made_by(name).desc', 'films?select=title,actors!director(name)&order=actors(name).desc.nullslast', 'films?select=title,posters(url)&order=posters(url).nullslast', 'films?select=title,posters(url)&order=posters(url).asc.nullslast,title.desc', 'films?select=title,parts_played(called)&order=parts_played(called)', 'films?select=title&order=director(name)', 'takes?select=id,scenes(place)&order=scenes(place).nullsfirst,id.desc', 'actors?select=name,parts_played(called)&parts_played.order=called.desc.nullslast', 'films?select=title,actors!parts_played(name)&actors.order=name.desc&actors.limit=1', 'films?select=title,scenes(nr)&scenes.offset=1&scenes.limit=1&scenes.order=nr', 'films?select=title,scenes(nr,takes(id))&scenes.takes.limit=1&scenes.takes.order=id.desc', 'films?select=title,...parts_played(called)&parts_played.order=called.desc',
  'films?select=title,nope(url)&nope=is.null', 'films?select=title&posters=is.null', 'films?select=title&posters.url=eq.x', 'films?select=title,p:posters(url)&posters.url=eq.x', 'films?select=title,p:posters(url)&p.url=eq.x',
]

const OPERATORS = { eq: '1', gt: '1', gte: '2', lt: '3', lte: '2', like: 'A*', ilike: '*b*', match: '^A', imatch: '^b' }

export default async function relations(side) {
  const probe = { 'Accept-Profile': 'probe', 'Content-Profile': 'probe' }, asked = []
  const ask = (step, method, path, headers = {}, body) => asked.push(() => side.ask(step, method, `/rest/v1${path}`, { headers: { ...probe, ...headers }, body, keep: KEEP }))
  for (const [table, all] of Object.entries(selects)) for (const select of all) ask(`${table} ${select}`, 'GET', `/${table}?select=${encodeURIComponent(select)}`)
  for (const one of asks) ask(one, 'GET', `/${one}`)

  // ───────────── writes which give what they touched with what it belongs to
  const back = (more = 'return=representation') => ({ Prefer: `tx=rollback, ${more}` })
  ask('insert with its relations', 'POST', '/films?select=title,director(name),posters(url)', back(), { id: 50, title: 'New', director: 1 }); ask('insert with a relation which is unclear', 'POST', '/films?select=title,actors(name)', back(), { id: 50, title: 'New', director: 1 }); ask('insert of nobody', 'POST', '/films?select=title', back(), { id: 50, title: 'New', director: 99 }); ask('insert into both columns of a key', 'POST', '/takes?select=id,scenes(place)', back(), [{ id: 50, film_id: 1, scene_nr: 2 }, { id: 51, film_id: 1, scene_nr: 9 }]); ask('insert of half a key', 'POST', '/takes?select=id,scenes(place)', back(), { id: 50, film_id: 9 })
  ask('one to one, a second one', 'POST', '/posters', back(), { film_id: 1, url: 'two.png' }); ask('one to one, merged', 'POST', '/posters?select=url,films(title)', back('return=representation, resolution=merge-duplicates'), { film_id: 1, url: 'two.png' }); ask('by the unique column, merged', 'POST', '/budgets?on_conflict=film_id&select=id,amount,films(title)', back('return=representation, resolution=merge-duplicates'), { id: 1, film_id: 1, amount: 5 }); ask('by the unique column, left', 'POST', '/budgets?on_conflict=film_id', back('return=representation, resolution=ignore-duplicates'), [{ id: 8, film_id: 1, amount: 5 }, { id: 9, film_id: 3, amount: 6 }])
  ask('change with a condition of a relation', 'PATCH', '/films?select=title,director!inner(name)&director.name=eq.Ann', back(), { title: 'Changed' }); ask('change with its relations', 'PATCH', '/films?id=eq.1&select=title,director(name)', back(), { director: 2 }); ask('put with its relations', 'PUT', '/films?id=eq.1&select=title,director(name)', back(), { id: 1, title: 'Put', director: 2, writer: null, star: null }); ask('delete with its relations', 'DELETE', '/takes?id=eq.1&select=id,scenes(place,films(title))', back()); ask('delete of what is needed', 'DELETE', '/actors?id=eq.1', back()); ask('change of a view with its relations', 'PATCH', '/film_list?id=eq.1&select=title,director(name)', back(), { title: 'By the view' })

  // ───────────── operators which take a list
  for (const [operator, value] of Object.entries(OPERATORS)) for (const kind of ['any', 'all']) {
    const of = /like|match/.test(operator) ? ['name', `{${value},${value === 'A*' ? '*n' : value}}`] : ['id', `{${value},3}`]
    ask(`${operator}(${kind})`, 'GET', `/authors?select=id&order=id&${of[0]}=${operator}(${kind}).${encodeURIComponent(of[1])}`); ask(`not.${operator}(${kind})`, 'GET', `/authors?select=id&order=id&${of[0]}=not.${operator}(${kind}).${encodeURIComponent(of[1])}`)
  }
  for (const wrong of ['id=neq(any).{1,2}', 'id=in(any).(1,2)', 'id=is(any).{null}', 'tags=cs(any).{poet}', 'name=fts(any).a', 'id=eq(some).{1,2}', 'id=eq(any).1', 'id=eq(any).{1,x}', 'id=eq(any).{}', 'id=isdistinct(any).{1}', 'or=(id.eq(any).{1,2},name.like(all).{A*,*n})', 'id=eq(any).{1,2}&id=gt(all).{0,1}', 'name=like(any).{"A*","*b"}', 'extra->>city=eq(any).{Pune,x}']) ask(`a list : ${wrong}`, 'GET', `/authors?select=id&order=id&${wrong}`)

  // ───────────── a table with another one in it, asked by that one : `is.null` alone may be asked of it
  for (const query of ['books=eq.1', 'books=is.null', 'books=not.is.null', 'books=is.true', 'books=in.(1)', 'books=not.eq.1', 'or=(books.is.null,id.eq.1)', 'or=(books.eq.1,id.eq.1)', 'books=is.NULL', 'books=gt(any).{1}']) ask(`a table asked by the one in it : ${query}`, 'GET', `/authors?select=id,books(id)&order=id&${query}`)

  // ───────────── the root, counts which are guessed, a time zone which is none
  for (const method of ['HEAD', 'OPTIONS']) ask(`${method} of the root`, method, '/'); for (const kind of ['exact', 'planned', 'estimated', 'none']) for (const path of ['/authors?select=id', '/authors?select=id&id=gt.2', '/films?select=id,director!inner(name)', '/parts?select=id&limit=1', '/rpc/many_books?min_pages=1&select=id', '/known_actors?select=name&limit=0']) for (const method of ['GET', 'HEAD']) ask(`count=${kind} ${method} ${path}`, method, path, { Prefer: `count=${kind}` })
  for (const zone of ['Asia/Kolkata', 'x'.repeat(24), 'x'.repeat(25), 'America/Argentina/ComodRivadavia', 'America/Argentina/Buenos_Aires', '', 'a b']) { ask(`the time zone ${zone}`, 'GET', '/rpc/zone', { Prefer: `timezone=${zone}` }); ask(`the time zone ${zone}, strictly`, 'GET', '/rpc/zone', { Prefer: `handling=strict, timezone=${zone}` }) }

  // (A count which is planned is PostgreSQL's guess : the writes of the stories before made the tables longer, and until they are analyzed it
  // guesses more rows than there are.)
  await side.sql('analyze probe.authors, probe.books, probe.films, probe.actors, probe.parts')
  // (Many at once : each is alone in its transaction.)
  for (let at = 0; at < asked.length; at += 16) await Promise.all(asked.slice(at, at + 16).map((one) => one()))
}
