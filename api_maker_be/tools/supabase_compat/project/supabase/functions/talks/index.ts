// A WebSocket which says back what it hears : asked by the story `functions`.
Deno.serve((request) => {
  if (request.headers.get('upgrade')?.toLowerCase() !== 'websocket') return new Response('a WebSocket is expected', { status: 426 })
  const { socket, response } = Deno.upgradeWebSocket(request, { protocol: request.headers.get('sec-websocket-protocol')?.split(',')[0].trim() })
  socket.onopen = () => socket.send('hello')
  socket.onmessage = ({ data }) => {
    if (data === 'bye') return socket.close(4000, 'as you wish')
    socket.send(typeof data === 'string' ? `heard ${data}` : data)
  }
  return response
})
