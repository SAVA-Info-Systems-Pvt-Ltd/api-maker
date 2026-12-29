// Express, as its guide for functions writes it : asked by the story `functions_packages`.
import express from 'npm:express@4.18.2'

const app = express()
app.use(express.json())
app.get('/express/hello/:name', (request, response) => response.set('x-by', 'express').send(`Hello ${request.params.name}`))
app.post('/express', (request, response) => response.status(201).json({ got: request.body }))
app.listen(3000)
