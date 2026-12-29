// Uploads by a form, as anything but supabase-js may write one : without an end, with its parts in another order, with fields twice.
const HEAD = 'Content-Disposition: form-data; name=""; filename="x"\r\nContent-Type: text/plain\r\n'
const field = (name, value, more = '') => `--x\r\nContent-Disposition: form-data; name="${name}"\r\n${more}\r\n${value}\r\n`
const file = (value = 'abc', head = HEAD) => `--x\r\n${head}\r\n${value}\r\n`
const END = '--x--\r\n'

/** What is sent, and the type of the request where it is another one. (A head without an empty line after it is not among them : Storage
 *  never answers that one, its gateway gives up after a minute. The engine refuses it, see `storage_form.rs`.) */
const FORMS = {
  'as it should be': file() + END,
  'without a boundary': [file() + END, 'multipart/form-data'],
  'an empty boundary': [file() + END, 'multipart/form-data; boundary='],
  'an empty boundary in quotes': [file() + END, 'multipart/form-data; boundary=""'],
  'a boundary in quotes': [file() + END, 'multipart/form-data; boundary="x"'],
  'a boundary with a letter of its own': [(file() + END).replaceAll('--x', '--a\\b'), 'multipart/form-data; boundary="a\\\\b"'],
  'a boundary with spaces': [(file() + END).replaceAll('--x', '--a b'), 'multipart/form-data; boundary="a b"'],
  'a boundary after a charset': [file() + END, 'multipart/form-data; charset=utf-8; boundary=x'],
  'a boundary in capitals': [file() + END, 'Multipart/Form-Data; BOUNDARY=x'],
  'two boundaries': [file() + END, 'multipart/form-data; boundary=x; boundary=y'],
  'another boundary': [file() + END, 'multipart/form-data; boundary=y'],
  'nothing at all': '',
  'only an end': END,
  'no form': 'abc',
  'words before it': `hello\r\n${file()}${END}`,
  'words before it on the same line': `hello${file()}${END}`,
  'words after it': `${file()}${END}bye`,
  'a new line before it': `\r\n${file()}${END}`,
  'no new line after the end': file() + '--x--',
  'an end with one dash': file() + '--x-\r\n',
  'without an end': file(),
  'a file without an end': `--x\r\n${HEAD}\r\nabc`,
  'a file without a head': '--x\r\n\r\nabc\r\n--x--',
  'a head without a file': `--x\r\n${HEAD}`,
  'words after the boundary': `--x hello\r\n${HEAD}\r\nabc\r\n${END}`,
  'spaces after the boundary': `--x  \r\n${HEAD}\r\nabc\r\n${END}`,
  'new lines of Unix': (file() + END).replaceAll('\r\n', '\n'),
  'the head with new lines of Unix': `--x\r\n${HEAD.replaceAll('\r\n', '\n')}\r\n\r\nabc\r\n${END}`,
  'only fields': field('cacheControl', '5') + END,
  'only a text': field('a', 'b') + END,
  'an empty file': file('') + END,
  'a file with new lines around it': file('\r\nabc\r\n') + END,
  'a file with half a boundary': file('a\r\n--\r\n-x\r\n--') + END,
  'a file with the boundary in a line': file('a --x b') + END,
  'a file under a name': file('abc', HEAD.replace('name=""', 'name="photo"')) + END,
  'a file without a name of a file, of bytes': file('abc', 'Content-Disposition: form-data; name="photo"\r\nContent-Type: application/octet-stream\r\n') + END,
  'a file without a name of a file, of another type': file('abc', 'Content-Disposition: form-data; name="photo"\r\nContent-Type: image/png\r\n') + END,
  'a file without a name, of another type': file('abc', 'Content-Disposition: form-data; name=""\r\nContent-Type: image/png\r\n') + END,
  'a file without a name at all': file('abc', 'Content-Disposition: form-data\r\nContent-Type: image/png\r\n') + END,
  'a file without a name at all, of bytes': file('abc', 'Content-Disposition: form-data\r\nContent-Type: application/octet-stream\r\n') + END,
  'a file with an empty name of a file': file('abc', 'Content-Disposition: form-data; name="photo"; filename=""\r\nContent-Type: image/png\r\n') + END,
  'a file with a name of RFC 5987': file('abc', "Content-Disposition: form-data; name=\"photo\"; filename*=UTF-8''%e2%82%ac.png\r\nContent-Type: image/png\r\n") + END,
  'a file whose names have no quotes': file('abc', 'Content-Disposition: form-data; name=photo; filename=a.png\r\nContent-Type: image/png\r\n') + END,
  'a file which is an attachment': file('abc', HEAD.replace('form-data', 'attachment')) + END,
  'a file without a disposition': file('abc', 'Content-Type: image/png\r\n') + END,
  'a file without a type': file('abc', 'Content-Disposition: form-data; name=""; filename="x"\r\n') + END,
  'a file with an empty type': file('abc', 'Content-Disposition: form-data; name=""; filename="x"\r\nContent-Type:\r\n') + END,
  'a file with two types': file('abc', `${HEAD}Content-Type: image/png\r\n`) + END,
  'a head in capitals': file('abc', HEAD.toUpperCase().replace('NAME=""', 'NAME=""')) + END,
  'a head in two lines': file('abc', 'Content-Disposition: form-data;\r\n name="";\r\n filename="x"\r\nContent-Type: image/png\r\n') + END,
  'a head without a colon': file('abc', `hello\r\n${HEAD}`) + END,
  'a head without a colon at its end': file('abc', `${HEAD}hello\r\n`) + END,
  'a file whose type is in capitals': file('abc', HEAD.replace('text/plain', 'IMAGE/PNG')) + END,
  'two files': file() + file('def', HEAD.replace('text/plain', 'image/png')) + END,
  'a field before': field('cacheControl', '5') + file() + END,
  'a field after': file() + field('cacheControl', '5') + END,
  'an empty field': field('cacheControl', '') + file() + END,
  'a field twice': field('cacheControl', '5') + field('cacheControl', '6') + file() + END,
  'a field with words': field('cacheControl', 'public, max-age=9') + file() + END,
  'a field with a quote in its name': field('cache%22Control', '5') + file() + END,
  'a field named by an object': field('__proto__', '5') + file() + END,
  'a field named constructor': field('constructor', '5') + file() + END,
  'a field without a name': field('', 'x') + file() + END,
  'a file named cacheControl': file('abc', HEAD.replace('name=""', 'name="cacheControl"')) + END,
  'a file named contentType': file('abc', HEAD.replace('name=""', 'name="contentType"')) + END,
  'a file named metadata': file('abc', HEAD.replace('name=""', 'name="metadata"')) + END,
  'a file named contentEncoding': file('abc', HEAD.replace('name=""', 'name="contentEncoding"')) + END,
  'an encoding': field('contentEncoding', 'gzip') + file() + END,
  'an empty encoding': field('contentEncoding', '') + file() + END,
  'an encoding which is none': field('contentEncoding', 'a b') + file() + END,
  'an encoding twice': field('contentEncoding', 'gzip') + field('contentEncoding', 'gzip') + file() + END,
  'an encoding after the file': file() + field('contentEncoding', 'gzip') + END,
  'an encoding of JSON': field('contentEncoding', '{"a":1}', 'Content-Type: application/json\r\n') + file() + END,
  'metadata': field('metadata', '{"a":"b","n":{"m":[1,null]}}') + file() + END,
  'metadata of JSON': field('metadata', '{"a":"b"}', 'Content-Type: application/json\r\n') + file() + END,
  'metadata of JSON which is none': field('metadata', '{"a"', 'Content-Type: application/json\r\n') + file() + END,
  'metadata of JSON with a letter for its charset': field('metadata', '{"a":"b"}', 'Content-Type: application/json; charset=utf-8\r\n') + file() + END,
  'metadata which are none': field('metadata', '{"a"') + file() + END,
  'metadata which are a list': field('metadata', '[1,2]') + file() + END,
  'metadata which are a text': field('metadata', '"a"') + file() + END,
  'metadata which are a number': field('metadata', '5') + file() + END,
  'metadata which are nothing': field('metadata', 'null') + file() + END,
  'metadata which are empty': field('metadata', '') + file() + END,
  'metadata twice': field('metadata', '{"a":1}') + field('metadata', '{"a":2}') + file() + END,
  'metadata of the older name': field('userMetadata', '{"a":1}') + file() + END,
  'metadata of both names': field('userMetadata', '{"a":1}') + field('metadata', '{"a":2}') + file() + END,
  'metadata of Unicode': field('metadata', '{"a":"é€😀"}') + file() + END,
  'metadata of latin letters': Buffer.concat([Buffer.from('--x\r\nContent-Disposition: form-data; name="metadata"\r\nContent-Type: text/plain; charset=latin1\r\n\r\n'), Buffer.from('{"a":"é"}', 'latin1'), Buffer.from(`\r\n${file()}${END}`)]),
  'too much metadata': field('metadata', JSON.stringify({ a: 'x'.repeat(1024 * 1024) })) + file() + END,
  'as much metadata as it may': field('metadata', JSON.stringify({ a: 'x'.repeat(1024 * 1024 - 8) })) + file() + END,
  'much metadata of JSON': field('metadata', JSON.stringify({ a: 'x'.repeat(1024 * 1024) }), 'Content-Type: application/json\r\n') + file() + END,
  'a type of its own': field('contentType', 'image/png') + file() + END,
  'an empty type of its own': field('contentType', '') + file() + END,
  'a type of its own twice': field('contentType', 'image/png') + field('contentType', 'image/gif') + file() + END,
  'a type of its own of Unicode': field('contentType', '€/x') + file() + END,
  'a type which only ends as a form': [file() + END, 'multipart/form-datax; boundary=x'],
  'a form inside a form': `--x\r\nContent-Disposition: form-data; name="a"\r\nContent-Type: multipart/mixed; boundary=y\r\n\r\n--y\r\n${HEAD}\r\ninner\r\n--y--\r\n${file()}${END}`,
}

export default async function forms(side) {
  const b = `fo${side.run}`, at = `${side.base}/storage/v1`
  await side.ask(null, 'POST', '/storage/v1/bucket', { as: 'service', body: { name: b, public: true } })
  for (const [nr, [what, sent]] of Object.entries(FORMS).entries()) {
    const [body, type] = Array.isArray(sent) ? sent : [sent, 'multipart/form-data; boundary=x'], name = `f${nr}`
    const got = await fetch(`${at}/object/${b}/${name}`, { method: 'POST', headers: { apikey: side.service, 'content-type': type }, body: Buffer.from(body) }), said = await got.text()
    // (A file which is said to be packed and is not can not be read by fetch.)
    const kept = got.status < 300 ? await fetch(`${at}/object/public/${b}/${name}`).then((read) => read.text()).catch(() => 'not readable') : null
    let answer; try { answer = JSON.parse(said) } catch { answer = said }
    const row = await side.sql(`select json_build_object('type', metadata->>'mimetype', 'cache', metadata->>'cacheControl', 'encoding', metadata->>'contentEncoding', 'size', metadata->'size', 'said', left(user_metadata::text, 60), 'length', length(user_metadata::text)) from storage.objects where bucket_id = '${b}' and name = '${name}'`)
    side.note(what, { status: got.status, ...(got.status < 300 ? {} : { said: answer }), ...(kept === null ? {} : { kept }), row: row ? JSON.parse(row) : null })
  }
}
