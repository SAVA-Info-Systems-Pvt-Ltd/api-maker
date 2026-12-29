// A server of Node, as Express is one : asked by the story `functions`.
import { createServer } from 'node:http'

createServer((request, response) => {
  let body = ''
  request.on('data', (part) => (body += part))
  request.on('end', () => {
    response.writeHead(201, { 'content-type': 'application/json', 'x-node': 'yes' })
    response.end(JSON.stringify({ method: request.method, url: request.url, body }))
  })
}).listen(9999)
